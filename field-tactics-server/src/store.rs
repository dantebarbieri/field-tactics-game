//! The durable game store: one SQLite file (`STATE_DIR/game.db`) holding every
//! room's seeded action log and the replay bundle of every finished game.
//!
//! Every accepted game action is committed here before anyone hears about it,
//! so a restart replays the log and the game carries on where it stopped.
//! Without `STATE_DIR` there is no store and rooms live only in memory.

use std::fmt;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::ledger::{self, LedgerOps};
use field_tactics_core::{AnyGame, AnyReport, GameError, PerPlayer, Player, Variant};
use game_accounts::store::LedgerEntry;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Version of the replay bundle layout served by `/api/replays`.
pub const REPLAY_FORMAT: u32 = 1;

/// The commit this server was built from, when the build passed it in.
pub const ENGINE_BUILD: &str = match option_env!("ENGINE_BUILD") {
    Some(build) => build,
    None => "dev",
};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS game_rooms (
    local_ref    TEXT PRIMARY KEY,
    room_code    TEXT NOT NULL,
    seats        TEXT NOT NULL,
    config       TEXT NOT NULL,
    rules_rev    INTEGER NOT NULL,
    engine_build TEXT NOT NULL,
    status       TEXT NOT NULL,
    updated_at   INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS game_rooms_status ON game_rooms (status);
CREATE TABLE IF NOT EXISTS game_actions (
    local_ref  TEXT NOT NULL,
    idx        INTEGER NOT NULL,
    actor_seat TEXT NOT NULL,
    action     TEXT NOT NULL,
    state_hash TEXT NOT NULL,
    at         INTEGER NOT NULL,
    PRIMARY KEY (local_ref, idx)
);
CREATE TABLE IF NOT EXISTS game_replays (
    local_ref     TEXT PRIMARY KEY,
    replay_format INTEGER NOT NULL,
    rules_rev     INTEGER NOT NULL,
    engine_build  TEXT NOT NULL,
    bundle        BLOB NOT NULL,
    finished_at   INTEGER NOT NULL
);
-- Owned by the game-accounts crate, which creates the same tables when it
-- connects; created here too so ledger items can be staged with an action.
CREATE TABLE IF NOT EXISTS accounts_ledger (
    local_ref    TEXT PRIMARY KEY,
    body         TEXT NOT NULL,
    attempts     BIGINT NOT NULL DEFAULT 0,
    next_attempt BIGINT NOT NULL DEFAULT 0,
    parked       BIGINT NOT NULL DEFAULT 0,
    deliverable  BIGINT NOT NULL DEFAULT 1
);
CREATE TABLE IF NOT EXISTS accounts_history_outbox (
    local_ref    TEXT PRIMARY KEY,
    body         TEXT NOT NULL,
    attempts     BIGINT NOT NULL DEFAULT 0,
    next_attempt BIGINT NOT NULL DEFAULT 0,
    parked       BIGINT NOT NULL DEFAULT 0
);
-- Browser-played games submitted for history (`POST /api/history/local`):
-- the SHA-256 of the submitted body, so a resend is recognized.
CREATE TABLE IF NOT EXISTS local_submissions (
    local_ref   TEXT PRIMARY KEY,
    account_id  TEXT NOT NULL,
    body_sha256 TEXT NOT NULL,
    received_at INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS accounts_cache (cache_key TEXT PRIMARY KEY, body TEXT NOT NULL);
";

#[derive(Debug)]
pub struct StoreError(String);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for StoreError {}

impl StoreError {
    pub fn new(message: impl Into<String>) -> StoreError {
        StoreError(message.into())
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> StoreError {
        StoreError(format!("sqlite: {error}"))
    }
}

impl From<serde_json::Error> for StoreError {
    fn from(error: serde_json::Error) -> StoreError {
        StoreError(format!("json: {error}"))
    }
}

impl From<std::io::Error> for StoreError {
    fn from(error: std::io::Error) -> StoreError {
        StoreError(format!("io: {error}"))
    }
}

pub type StoreResult<T> = Result<T, StoreError>;

/// One accepted game action, as logged. Setup steps are logged too: they draw
/// from the game's seeded RNG, so replaying them in order rebuilds the board.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GameOp {
    Place { kind: String, row: u8, col: u8 },
    Remove { row: u8, col: u8 },
    Clear,
    RandomFill,
    Ready,
    Unready,
    Move { from: [u8; 2], to: [u8; 2] },
    Resign,
    Timeout,
}

impl GameOp {
    /// Plays this action for `player`. Only a move has a report.
    pub fn apply(
        &self,
        game: &mut AnyGame,
        player: Player,
    ) -> Result<Option<AnyReport>, GameError> {
        match self {
            GameOp::Place { kind, row, col } => game.setup_place(player, kind, *row, *col)?,
            GameOp::Remove { row, col } => game.setup_remove(player, *row, *col)?,
            GameOp::Clear => game.setup_clear(player)?,
            GameOp::RandomFill => game.setup_random_fill(player)?,
            GameOp::Ready => game.setup_ready(player)?,
            GameOp::Unready => game.setup_unready(player)?,
            GameOp::Move { from, to } => {
                let report = game.play_cells(player, (from[0], from[1]), (to[0], to[1]))?;
                return Ok(Some(report));
            }
            GameOp::Resign => game.resign(player)?,
            GameOp::Timeout => game.end_by_timeout(player)?,
        }
        Ok(None)
    }
}

/// A seat as stored: the display name and a hash of its bearer token, never
/// the token itself. A seat bound to an account has no token (an empty hash)
/// and is claimed by signing in as that account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredSeat {
    pub name: String,
    pub token_hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account_id: Option<uuid::Uuid>,
    /// Set for a seat the server plays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bot: Option<field_tactics_core::Difficulty>,
    /// The account is a guest (not a saved account).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guest: bool,
}

/// Everything needed to rebuild a game before its first action.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameConfig {
    pub variant: Variant,
    pub rules: Value,
    pub seed: u64,
    pub timer_seconds: Option<u32>,
    /// Which game of the room this is (rematches count up from 1).
    pub game_no: u32,
    /// How the game was matched, when accounts are in use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matching: Option<Matching>,
    /// Beginner hints were on in this room.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hints: bool,
    /// The party link that leads to this room. A join secret like the room
    /// code, so it is left out of replays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub party: Option<uuid::Uuid>,
}

/// How an accounts-backed game was made: by sharing a room code (casual) or
/// through the accounts queue (`request_id`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Matching {
    pub pool: String,
    pub rated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<uuid::Uuid>,
}

/// One row of `game_rooms`: a single game in a room.
#[derive(Debug, Clone, PartialEq)]
pub struct GameRow {
    pub local_ref: String,
    pub room_code: String,
    pub seats: PerPlayer<Option<StoredSeat>>,
    pub config: GameConfig,
    pub rules_rev: u32,
    pub engine_build: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoggedAction {
    pub idx: u32,
    pub actor: Player,
    pub op: GameOp,
    pub state_hash: u64,
}

/// An active game as found at startup. `actions` is an error when a row of
/// the log could not even be read.
#[derive(Debug)]
pub struct ActiveGame {
    pub row: Result<GameRow, String>,
    pub local_ref: String,
    pub room_code: String,
    pub updated_at: i64,
    pub actions: Result<Vec<LoggedAction>, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Active,
    Finished,
    Unrecoverable,
    /// The room expired before its game ended.
    Closed,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Active => "active",
            Status::Finished => "finished",
            Status::Unrecoverable => "unrecoverable",
            Status::Closed => "closed",
        }
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn seat_name(player: Player) -> &'static str {
    match player {
        Player::South => "south",
        Player::North => "north",
    }
}

fn parse_seat(name: &str) -> Option<Player> {
    match name {
        "south" => Some(Player::South),
        "north" => Some(Player::North),
        _ => None,
    }
}

pub fn hash_hex(hash: u64) -> String {
    format!("{hash:016x}")
}

/// A fresh random game reference (128 bits, hex).
pub fn new_local_ref() -> String {
    use rand::Rng;
    let mut bytes = [0u8; 16];
    rand::rng().fill(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The stored form of a reference that arrives from outside: written like one
/// from [`new_local_ref`], or as the hyphenated UUID accounts links it with.
pub fn parse_local_ref(text: &str) -> Option<String> {
    let id = ledger::match_ref(text)?;
    let stored = ledger::local_ref_of(id);
    (text == stored || text == id.hyphenated().to_string()).then_some(stored)
}

/// A finished game as stored.
#[derive(Debug)]
pub struct FinishedGame {
    /// The replay bundle, as JSON.
    pub bundle: Vec<u8>,
    pub seats: PerPlayer<Option<StoredSeat>>,
    /// It was played in a browser and submitted here afterwards.
    pub on_device: bool,
}

impl FinishedGame {
    /// The accounts of the people who played.
    pub fn accounts(&self) -> Vec<uuid::Uuid> {
        [&self.seats.south, &self.seats.north]
            .into_iter()
            .flatten()
            .filter(|s| s.bot.is_none())
            .filter_map(|s| s.account_id)
            .collect()
    }
}

/// A verified browser-played game, ready to store.
pub struct LocalGame<'a> {
    pub row: &'a GameRow,
    pub actions: &'a [LoggedAction],
    pub bundle: &'a [u8],
    pub account: uuid::Uuid,
    pub body_sha256: &'a str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalStored {
    Stored,
    Duplicate,
    Conflict,
}

pub struct Store {
    conn: Mutex<Connection>,
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Store")
    }
}

impl Store {
    /// Opens (creating if needed) `dir/game.db`.
    pub fn open(dir: &Path) -> StoreResult<Store> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join("game.db"))?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Store::init(conn)
    }

    /// A throwaway store, for tests.
    pub fn open_in_memory() -> StoreResult<Store> {
        Store::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> StoreResult<Store> {
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        Ok(Store {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Inserts a game, or updates its seats (a player joined).
    pub fn save_game(&self, row: &GameRow) -> StoreResult<()> {
        self.save_game_with(row, &LedgerOps::default())
    }

    /// [`Store::save_game`], staging `ledger` (an accounts match open) in the
    /// same transaction.
    pub fn save_game_with(&self, row: &GameRow, ledger: &LedgerOps) -> StoreResult<()> {
        let seats = serde_json::to_string(&row.seats)?;
        let config = serde_json::to_string(&row.config)?;
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "INSERT INTO game_rooms
                (local_ref, room_code, seats, config, rules_rev, engine_build, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active', ?7)
             ON CONFLICT (local_ref) DO UPDATE SET seats = excluded.seats, updated_at = excluded.updated_at",
            params![
                row.local_ref,
                row.room_code,
                seats,
                config,
                row.rules_rev,
                row.engine_build,
                now_secs()
            ],
        )?;
        ledger::stage(&tx, &row.local_ref, ledger)?;
        tx.commit()?;
        Ok(())
    }

    /// Appends one action. When it ends the game, `bundle` (the replay as
    /// JSON) is stored and the game marked finished in the same transaction.
    pub fn append(
        &self,
        local_ref: &str,
        action: &LoggedAction,
        bundle: Option<&[u8]>,
    ) -> StoreResult<()> {
        self.append_with(local_ref, action, bundle, &LedgerOps::default())
    }

    /// [`Store::append`], staging `ledger` (seat outcomes and the match
    /// result) in the same transaction as the action.
    pub fn append_with(
        &self,
        local_ref: &str,
        action: &LoggedAction,
        bundle: Option<&[u8]>,
        ledger: &LedgerOps,
    ) -> StoreResult<()> {
        let op = serde_json::to_string(&action.op)?;
        let compressed = bundle.map(compress).transpose()?;
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = now_secs();
        tx.execute(
            "INSERT INTO game_actions (local_ref, idx, actor_seat, action, state_hash, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                local_ref,
                action.idx,
                seat_name(action.actor),
                op,
                hash_hex(action.state_hash),
                now
            ],
        )?;
        if let Some(bundle) = &compressed {
            insert_replay(&tx, local_ref, bundle, now)?;
        } else {
            tx.execute(
                "UPDATE game_rooms SET updated_at = ?2 WHERE local_ref = ?1",
                params![local_ref, now],
            )?;
        }
        ledger::stage(&tx, local_ref, ledger)?;
        tx.commit()?;
        Ok(())
    }

    /// Stores the replay of a game whose last action is already logged, and
    /// marks it finished.
    pub fn finish(&self, local_ref: &str, bundle: &[u8]) -> StoreResult<()> {
        self.finish_with(local_ref, bundle, &LedgerOps::default())
    }

    /// [`Store::finish`], staging `ledger` in the same transaction.
    pub fn finish_with(
        &self,
        local_ref: &str,
        bundle: &[u8],
        ledger: &LedgerOps,
    ) -> StoreResult<()> {
        let compressed = compress(bundle)?;
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        insert_replay(&tx, local_ref, &compressed, now_secs())?;
        ledger::stage(&tx, local_ref, ledger)?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_status(&self, local_ref: &str, status: Status) -> StoreResult<()> {
        self.set_status_with(local_ref, status, &LedgerOps::default())
    }

    /// [`Store::set_status`], staging `ledger` in the same transaction.
    pub fn set_status_with(
        &self,
        local_ref: &str,
        status: Status,
        ledger: &LedgerOps,
    ) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute(
            "UPDATE game_rooms SET status = ?2, updated_at = ?3 WHERE local_ref = ?1",
            params![local_ref, status.as_str(), now_secs()],
        )?;
        ledger::stage(&tx, local_ref, ledger)?;
        tx.commit()?;
        Ok(())
    }

    /// The accounts ledger entry of a game, while it awaits delivery.
    pub fn ledger_entry(&self, local_ref: &str) -> StoreResult<Option<LedgerEntry>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        ledger::entry(&tx, local_ref)
    }

    /// The staged history report of a game, while it awaits delivery.
    pub fn history_report(
        &self,
        local_ref: &str,
    ) -> StoreResult<Option<game_accounts::protocol::HistoryReport>> {
        let Some(id) = ledger::match_ref(local_ref) else {
            return Ok(None);
        };
        let body: Option<String> = self
            .conn()
            .query_row(
                "SELECT body FROM accounts_history_outbox WHERE local_ref = ?1",
                [id.to_string()],
                |r| r.get(0),
            )
            .optional()?;
        Ok(body.map(|b| serde_json::from_str(&b)).transpose()?)
    }

    /// The stored seats of a game.
    pub fn game_seats(
        &self,
        local_ref: &str,
    ) -> StoreResult<Option<PerPlayer<Option<StoredSeat>>>> {
        let seats: Option<String> = self
            .conn()
            .query_row(
                "SELECT seats FROM game_rooms WHERE local_ref = ?1",
                [local_ref],
                |r| r.get(0),
            )
            .optional()?;
        Ok(seats.map(|s| serde_json::from_str(&s)).transpose()?)
    }

    /// The stored status of a game: `active`, `finished`, `unrecoverable`
    /// or `closed`.
    pub fn game_status(&self, local_ref: &str) -> StoreResult<Option<String>> {
        let conn = self.conn();
        Ok(conn
            .query_row(
                "SELECT status FROM game_rooms WHERE local_ref = ?1",
                params![local_ref],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Every game still marked active, newest first, with its log.
    pub fn active_games(&self) -> StoreResult<Vec<ActiveGame>> {
        let conn = self.conn();
        let mut rooms = conn.prepare(
            "SELECT local_ref, room_code, seats, config, rules_rev, engine_build, updated_at
             FROM game_rooms WHERE status = 'active' ORDER BY updated_at DESC, rowid DESC",
        )?;
        let mut actions = conn.prepare(
            "SELECT idx, actor_seat, action, state_hash FROM game_actions
             WHERE local_ref = ?1 ORDER BY idx",
        )?;
        let raw = rooms
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, String>(5)?,
                    r.get::<_, i64>(6)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(raw.len());
        for (local_ref, room_code, seats, config, rules_rev, engine_build, updated_at) in raw {
            let row = (|| -> Result<GameRow, String> {
                Ok(GameRow {
                    local_ref: local_ref.clone(),
                    room_code: room_code.clone(),
                    seats: serde_json::from_str(&seats).map_err(|e| format!("seats: {e}"))?,
                    config: serde_json::from_str(&config).map_err(|e| format!("config: {e}"))?,
                    rules_rev: u32::try_from(rules_rev).map_err(|e| format!("rules_rev: {e}"))?,
                    engine_build,
                })
            })();
            let log = actions
                .query_map([&local_ref], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                    ))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let log = log
                .into_iter()
                .map(|(idx, actor, op, hash)| {
                    Ok(LoggedAction {
                        idx: u32::try_from(idx).map_err(|e| format!("idx: {e}"))?,
                        actor: parse_seat(&actor).ok_or_else(|| format!("seat {actor:?}"))?,
                        op: serde_json::from_str(&op).map_err(|e| format!("action {idx}: {e}"))?,
                        state_hash: u64::from_str_radix(&hash, 16)
                            .map_err(|e| format!("hash {idx}: {e}"))?,
                    })
                })
                .collect::<Result<Vec<_>, String>>();
            out.push(ActiveGame {
                row,
                local_ref,
                room_code,
                updated_at,
                actions: log,
            });
        }
        Ok(out)
    }

    /// A finished game that has a replay, with what decides who may see it.
    pub fn finished_game(&self, local_ref: &str) -> StoreResult<Option<FinishedGame>> {
        let row: Option<(Vec<u8>, String, bool)> = self
            .conn()
            .query_row(
                "SELECT r.bundle, g.seats,
                        EXISTS (SELECT 1 FROM local_submissions l WHERE l.local_ref = g.local_ref)
                 FROM game_replays r JOIN game_rooms g USING (local_ref)
                 WHERE r.local_ref = ?1 AND g.status = 'finished'",
                [local_ref],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        row.map(|(bundle, seats, on_device)| {
            Ok(FinishedGame {
                bundle: zstd::decode_all(&bundle[..])?,
                seats: serde_json::from_str(&seats)?,
                on_device,
            })
        })
        .transpose()
    }

    /// The replay bundle (JSON) of a finished game.
    pub fn replay(&self, local_ref: &str) -> StoreResult<Option<Vec<u8>>> {
        let bundle: Option<Vec<u8>> = self
            .conn()
            .query_row(
                "SELECT r.bundle FROM game_replays r JOIN game_rooms g USING (local_ref)
                 WHERE r.local_ref = ?1 AND g.status = 'finished'",
                [local_ref],
                |r| r.get(0),
            )
            .optional()?;
        bundle.map(|b| Ok(zstd::decode_all(&b[..])?)).transpose()
    }

    /// Whether a browser-played game was already submitted: `None` when it
    /// was not, else whether `body_sha256` matches the stored body.
    pub fn local_submission(
        &self,
        local_ref: &str,
        body_sha256: &str,
    ) -> StoreResult<Option<bool>> {
        let stored: Option<String> = self
            .conn()
            .query_row(
                "SELECT body_sha256 FROM local_submissions WHERE local_ref = ?1",
                [local_ref],
                |r| r.get(0),
            )
            .optional()?;
        Ok(stored.map(|s| s == body_sha256))
    }

    /// Stores a verified browser-played game as a finished game (room,
    /// actions and replay) and stages its history report, all in one
    /// transaction. A resubmission is answered from what is stored.
    pub fn store_local_game(
        &self,
        local: &LocalGame<'_>,
        history: &game_accounts::protocol::HistoryReport,
    ) -> StoreResult<LocalStored> {
        let row = local.row;
        let seats = serde_json::to_string(&row.seats)?;
        let config = serde_json::to_string(&row.config)?;
        let compressed = compress(local.bundle)?;
        let mut conn = self.conn();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let stored: Option<String> = tx
            .query_row(
                "SELECT body_sha256 FROM local_submissions WHERE local_ref = ?1",
                [&row.local_ref],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(stored) = stored {
            return Ok(if stored == local.body_sha256 {
                LocalStored::Duplicate
            } else {
                LocalStored::Conflict
            });
        }
        let now = now_secs();
        tx.execute(
            "INSERT INTO game_rooms
                (local_ref, room_code, seats, config, rules_rev, engine_build, status, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'active', ?7)",
            params![
                row.local_ref,
                row.room_code,
                seats,
                config,
                row.rules_rev,
                row.engine_build,
                now
            ],
        )?;
        for action in local.actions {
            tx.execute(
                "INSERT INTO game_actions (local_ref, idx, actor_seat, action, state_hash, at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    row.local_ref,
                    action.idx,
                    seat_name(action.actor),
                    serde_json::to_string(&action.op)?,
                    hash_hex(action.state_hash),
                    now
                ],
            )?;
        }
        insert_replay(&tx, &row.local_ref, &compressed, now)?;
        tx.execute(
            "INSERT INTO local_submissions (local_ref, account_id, body_sha256, received_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                row.local_ref,
                local.account.to_string(),
                local.body_sha256,
                now
            ],
        )?;
        let id = ledger::match_ref(&row.local_ref)
            .ok_or_else(|| StoreError::new("local_ref is not a match ref"))?;
        ledger::stage_history(&tx, id, history)?;
        tx.commit()?;
        Ok(LocalStored::Stored)
    }

    /// Raw SQL access for tests that need to damage the log on purpose.
    #[doc(hidden)]
    pub fn execute_for_tests(&self, sql: &str) -> StoreResult<usize> {
        Ok(self.conn().execute(sql, [])?)
    }
}

fn compress(bytes: &[u8]) -> StoreResult<Vec<u8>> {
    Ok(zstd::encode_all(bytes, 9)?)
}

fn insert_replay(
    tx: &rusqlite::Transaction<'_>,
    local_ref: &str,
    bundle: &[u8],
    now: i64,
) -> StoreResult<()> {
    tx.execute(
        "INSERT OR REPLACE INTO game_replays
            (local_ref, replay_format, rules_rev, engine_build, bundle, finished_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            local_ref,
            REPLAY_FORMAT,
            field_tactics_core::RULES_REV,
            ENGINE_BUILD,
            bundle,
            now
        ],
    )?;
    tx.execute(
        "UPDATE game_rooms SET status = 'finished', updated_at = ?2 WHERE local_ref = ?1",
        params![local_ref, now],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(local_ref: &str) -> GameRow {
        GameRow {
            local_ref: local_ref.to_string(),
            room_code: "ABCDE".to_string(),
            seats: PerPlayer {
                south: Some(StoredSeat {
                    name: "Ann".into(),
                    token_hash: "aa".into(),
                    account_id: None,
                    bot: None,
                    guest: false,
                }),
                north: None,
            },
            config: GameConfig {
                variant: Variant::Stratego,
                rules: Value::Null,
                seed: u64::MAX,
                timer_seconds: Some(60),
                game_no: 1,
                matching: None,
                hints: false,
                party: None,
            },
            rules_rev: field_tactics_core::RULES_REV,
            engine_build: ENGINE_BUILD.to_string(),
        }
    }

    #[test]
    fn games_round_trip_and_finish_with_their_replay() {
        let store = Store::open_in_memory().unwrap();
        let game = row("r1");
        store.save_game(&game).unwrap();
        let action = LoggedAction {
            idx: 0,
            actor: Player::North,
            op: GameOp::Place {
                kind: "st_scout".into(),
                row: 0,
                col: 3,
            },
            state_hash: 0xdead_beef,
        };
        store.append("r1", &action, None).unwrap();
        let active = store.active_games().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].row.as_ref().unwrap(), &game);
        assert_eq!(active[0].actions.as_ref().unwrap(), &vec![action.clone()]);
        assert_eq!(store.replay("r1").unwrap(), None, "no replay while live");

        let end = LoggedAction {
            idx: 1,
            op: GameOp::Resign,
            ..action
        };
        store.append("r1", &end, Some(b"{\"x\":1}")).unwrap();
        assert!(store.active_games().unwrap().is_empty());
        assert_eq!(store.replay("r1").unwrap().unwrap(), b"{\"x\":1}");
    }

    #[test]
    fn a_duplicate_action_index_is_refused_and_leaves_nothing_behind() {
        let store = Store::open_in_memory().unwrap();
        store.save_game(&row("r1")).unwrap();
        let action = LoggedAction {
            idx: 0,
            actor: Player::South,
            op: GameOp::Ready,
            state_hash: 1,
        };
        store.append("r1", &action, None).unwrap();
        assert!(store.append("r1", &action, Some(b"{}")).is_err());
        assert_eq!(store.replay("r1").unwrap(), None);
        assert_eq!(store.active_games().unwrap().len(), 1);
    }

    #[test]
    fn local_refs_are_hex_and_checked() {
        let r = new_local_ref();
        assert_eq!(parse_local_ref(&r).as_ref(), Some(&r));
        let linked = ledger::match_ref(&r).unwrap().to_string();
        assert_eq!(linked.len(), 36);
        assert_eq!(parse_local_ref(&linked), Some(r));

        let r = "150f23d2d2887f9b8687915a5f0431d5";
        let linked = "150f23d2-d288-7f9b-8687-915a5f0431d5";
        assert_eq!(parse_local_ref(linked).as_deref(), Some(r));
        for wrong in [
            "",
            "../etc/passwd",
            &r.to_uppercase(),
            &linked.to_uppercase(),
            &r[1..],
            &linked[1..],
            &format!("{{{linked}}}"),
            &format!("urn:uuid:{linked}"),
            &format!("{linked} "),
            "150f23d2d288-7f9b-8687-915a5f0431d5",
            "150f23d-2d288-7f9b-8687-915a5f0431d5",
            "g50f23d2-d288-7f9b-8687-915a5f0431d5",
        ] {
            assert_eq!(parse_local_ref(wrong), None, "{wrong}");
        }
    }
}
