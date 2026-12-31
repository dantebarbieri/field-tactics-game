//! One room: two seats, spectators, one game, its timers and everyone's
//! connections.
//!
//! A room lives behind a `std::sync::Mutex` and never awaits while the lock
//! is held. Frames go out through bounded per-connection queues with
//! `try_send`; a connection whose queue is full or closed is dropped from the
//! room (its player may reconnect with the same token).
//!
//! Hidden information: this file is the only place that reads the `AnyGame`
//! for outgoing data, and it does so through `view_for` (the core's redacted
//! view) and `record_if_over`. Nothing here may use the revealed view. Both
//! variants go through the same two functions, so one redaction path covers
//! both. The replay bundle, which does show every piece, is built only from
//! `record_if_over`, so only once the game has ended.
//!
//! Durability: with a store, every accepted game action is applied to a copy
//! of the game, committed to the store, and only then kept and broadcast.

use std::sync::Arc;
use std::time::Instant;

use field_tactics_core::{
    AnyBot, AnyGame, AnyRecord, AnyReport, AnyRules, AnyView, Difficulty, GameError, PerPlayer,
    Phase, Player,
};
use rand::Rng;
use serde_json::Value;
use tokio::sync::mpsc;

use crate::config::Config;
use crate::ledger::LedgerOps;
use crate::protocol::{
    AbandonInfo, ClientMessage, Deadline, RawCell, Role, RoomKey, RoomPhase, RoomSummary,
    ServerMessage, SetupAction, error_frame,
};
use crate::store::{
    GameConfig, GameOp, GameRow, LoggedAction, Matching, Status, Store, StoredSeat,
};
use crate::{bots, ledger, replay, store, util};
use field_tactics_core::{EndReason, GameResult, Variant};
use game_accounts::protocol::{
    AbandonReason, HISTORY_SCHEMA, HistoryBot, HistoryEnd, HistoryReport, HistorySeat,
    HistorySeatKind, MatchResult, MatchSource, OpenMatch, Opened, OutcomeKind, Placement,
    ReplayRef, Seat, SeatEnd, SeatOutcome, SeatResult, Terminal, TimeControl,
};
use uuid::Uuid;

/// What a room asks a socket task to do.
#[derive(Debug)]
pub enum Outgoing {
    Text(Arc<str>),
    Close { code: u16, reason: &'static str },
}

pub type Outbox = mpsc::Sender<Outgoing>;

#[derive(Debug, Clone)]
pub struct Conn {
    pub id: u64,
    pub tx: Outbox,
}

/// Who is on the other end of a connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Seat(Player),
    Spectator(u64),
}

impl Who {
    fn viewer(self) -> Option<Player> {
        match self {
            Who::Seat(player) => Some(player),
            Who::Spectator(_) => None,
        }
    }

    fn role(self) -> Role {
        match self {
            Who::Seat(player) => Role::from(player),
            Who::Spectator(_) => Role::Spectator,
        }
    }
}

/// A refused action: sent back to the sender as an `error` frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomError {
    pub code: String,
    pub message: String,
    /// Set when the server is quiesced: the action was not looked at, and the
    /// sender gets a `paused` frame asking it to resend after this long.
    pub retry_after_ms: Option<u64>,
}

impl RoomError {
    pub fn new(code: &str, message: impl Into<String>) -> RoomError {
        RoomError {
            code: code.to_string(),
            message: message.into(),
            retry_after_ms: None,
        }
    }

    pub fn paused(retry_after_ms: u64) -> RoomError {
        RoomError {
            retry_after_ms: Some(retry_after_ms),
            ..RoomError::new("paused", "the server is updating; resend shortly")
        }
    }

    fn bad_input(message: impl Into<String>) -> RoomError {
        RoomError::new("bad_input", message)
    }
}

impl From<GameError> for RoomError {
    fn from(error: GameError) -> RoomError {
        let code = match &error {
            // Bad data from the client, not a rules decision.
            GameError::OffBoard | GameError::UnknownPiece => "bad_input".to_string(),
            _ => match serde_json::to_value(&error) {
                Ok(Value::String(code)) => code,
                _ => "invalid_layout".to_string(),
            },
        };
        RoomError {
            code,
            message: error.to_string(),
            retry_after_ms: None,
        }
    }
}

/// Why REST could not seat someone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    RoomFull,
    SpectatorsFull,
    Gone,
    /// The server is quiesced for an update; nothing new is written.
    Paused,
}

/// The longest a quiesced client is told to wait before resending.
const MAX_RETRY_AFTER_MS: u64 = 2000;
/// The shortest, so a client never spins.
const MIN_RETRY_AFTER_MS: u64 = 250;

/// The room is quiesced: no action is committed and no timer runs.
#[derive(Debug, Clone, Copy)]
struct Pause {
    since: Instant,
    until: Instant,
}

#[derive(Debug)]
struct Member {
    id: u64,
    /// SHA-256 of the bearer token; the token itself is never kept.
    /// Empty for a seat bound to an account, which no bearer token can claim.
    token_hash: String,
    name: String,
    conn: Option<Conn>,
    absent_since: Instant,
    /// The account that holds this seat, when accounts are in use.
    account: Option<Uuid>,
    /// Who signed in on the current connection, so a revoked session or a
    /// suspended account can be disconnected.
    auth: Option<game_accounts::Player>,
    /// Set for a seat the server plays itself. A bot is always present: it
    /// never runs an abandon clock and needs no connection.
    bot: Option<Difficulty>,
    /// The account is a guest, not a saved (full) account.
    guest: bool,
}

/// A bot to seat: its difficulty and, when accounts know it, its account
/// and name.
#[derive(Debug, Clone)]
pub struct BotSeat {
    pub difficulty: Difficulty,
    pub account: Option<(Uuid, String)>,
}

/// One seat of a queue room.
#[derive(Debug, Clone)]
pub enum QueueSeat {
    Human(Uuid),
    Bot(BotSeat),
}

/// A bot's move being worked out away from the room lock.
pub struct BotJob {
    seat: Player,
    game_no: u32,
    ply: u32,
    bot: AnyBot,
    view: AnyView,
}

impl std::fmt::Debug for BotJob {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BotJob")
            .field("seat", &self.seat)
            .field("game_no", &self.game_no)
            .field("ply", &self.ply)
            .finish_non_exhaustive()
    }
}

/// A bot's decided move, to hand back to the room.
pub struct BotMove {
    seat: Player,
    game_no: u32,
    ply: u32,
    bot: AnyBot,
    cells: Option<((u8, u8), (u8, u8))>,
}

impl BotJob {
    /// Decides the move. This is the slow part; it needs no lock.
    pub fn run(mut self) -> BotMove {
        let cells = self.bot.choose_cells(&self.view);
        BotMove {
            seat: self.seat,
            game_no: self.game_no,
            ply: self.ply,
            bot: self.bot,
            cells,
        }
    }
}

/// Whether forfeits (turn timer, abandonment) may be applied right now.
/// Accounts withholds them while it cannot vouch for the players' clocks.
pub type PenaltyGate = Arc<dyn Fn() -> bool + Send + Sync>;

/// A room the accounts queue made, before and after its match opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum QueueState {
    /// Waiting for both reserved players to connect.
    Waiting,
    /// Both connected; accounts is being asked to open the match.
    Opening,
    /// Accounts opened the match; play may begin.
    Open,
}

#[derive(Debug, Clone, Copy)]
struct Queue {
    request_id: Uuid,
    /// Both players must have connected, and the match opened, by then.
    join_deadline: Instant,
    state: QueueState,
}

/// What a room made by the queue needs sent to accounts once both players
/// are in: the match to open, and the time by which it must be open.
pub struct QueueOpen {
    pub open: OpenMatch,
    pub deadline: Instant,
}

/// The accounts variant name of a variant.
pub fn variant_name(variant: Variant) -> &'static str {
    match variant {
        Variant::FieldTactics => "fieldtactics",
        Variant::Stratego => "stratego",
    }
}

/// The casual (unrated) pool of a variant: private rooms and rematches.
pub fn casual_pool(variant: Variant) -> String {
    format!("{}:casual", variant_name(variant))
}

/// The rated pool of a variant: `stratego:1v1`, `fieldtactics:1v1`.
pub fn rated_pool(variant: Variant) -> String {
    format!("{}:1v1", variant_name(variant))
}

/// A seat's history result, place and end. `None` is an abandoned game. A
/// mutual annihilation is a draw that counts as a loss for both: both are
/// `Loss`, sharing first place. A resignation or a timeout (turn timer or
/// abandonment) is the loser's `Forfeit` and the winner's `OpponentForfeit`.
pub fn history_outcome(
    result: Option<field_tactics_core::GameResult>,
    player: Player,
) -> (SeatResult, Option<u16>, SeatEnd) {
    let Some(r) = result else {
        return (SeatResult::None, None, SeatEnd::Abandoned);
    };
    let (res, place) = match r.winner {
        Some(w) if w == player => (SeatResult::Win, 1),
        Some(_) => (SeatResult::Loss, 2),
        None if r.reason == EndReason::MutualAnnihilation => (SeatResult::Loss, 1),
        None => (SeatResult::Draw, 1),
    };
    let forfeit = matches!(r.reason, EndReason::Resigned | EndReason::Timeout);
    let end = match (forfeit, res) {
        (true, SeatResult::Loss) => SeatEnd::Forfeit,
        (true, _) => SeatEnd::OpponentForfeit,
        _ => SeatEnd::Completed,
    };
    (res, Some(place), end)
}

/// One seat as a history report sees it.
#[derive(Debug, Clone)]
pub struct HistorySeatInput {
    /// The seat's account; for a bot, the bot's account.
    pub account: Option<Uuid>,
    pub name: String,
    pub bot: Option<Difficulty>,
    pub guest: bool,
}

/// Everything a history report is built from, so games played on the
/// server and games played in a browser are reported the same way.
pub struct HistoryInput<'a> {
    pub seats: PerPlayer<HistorySeatInput>,
    pub variant: Variant,
    pub rules: AnyRules,
    /// `None` is an abandoned game.
    pub result: Option<field_tactics_core::GameResult>,
    pub plies: u32,
    pub started_at: i64,
    pub ended_at: i64,
    pub rated: bool,
    pub pool: String,
    pub source: &'a str,
    pub turn_secs: u32,
    /// The `mode` facet (`local` for a browser-played game).
    pub mode: Option<&'a str>,
    /// The replay bundle, when one was written.
    pub bundle: Option<&'a [u8]>,
}

/// The history report of a game.
pub fn build_history_report(input: HistoryInput<'_>) -> HistoryReport {
    let end = if input.result.is_some() {
        HistoryEnd::Completed
    } else {
        HistoryEnd::Abandoned
    };
    let at = input.ended_at;
    let plies = input.plies;
    let variant = variant_name(input.variant);
    let reason = input
        .result
        .map(|r| serde_json::to_value(r.reason).unwrap_or(Value::Null))
        .unwrap_or(Value::Null);
    let mut seats = Vec::with_capacity(2);
    for player in Player::BOTH {
        let member = &input.seats[player];
        let (kind, account_id, bot) = match member.bot {
            Some(difficulty) => (
                HistorySeatKind::Bot,
                member.account,
                Some(HistoryBot {
                    strategy: bots::strategy_id(input.variant, difficulty),
                    version: Some(bots::STRATEGY_VERSION.to_string()),
                    difficulty: Some(bots::difficulty_name(difficulty).to_string()),
                }),
            ),
            None => match member.account {
                Some(id) if member.guest => (HistorySeatKind::Guest, Some(id), None),
                Some(id) => (HistorySeatKind::Full, Some(id), None),
                None => (HistorySeatKind::Anonymous, None, None),
            },
        };
        let (result_of, place, seat_end) = history_outcome(input.result, player);
        seats.push(HistorySeat {
            seat: seat_number(player),
            account_id,
            kind,
            display_name: member.bot.is_none().then(|| member.name.clone()),
            bot,
            result: result_of,
            place,
            end: seat_end,
            score: None,
            scores: [("plies".to_string(), f64::from(plies))].into(),
            side: Some(format!("{player:?}")),
            facets: Default::default(),
        });
    }
    let turn_secs = input.turn_secs;
    let mut facets = serde_json::Map::new();
    facets.insert("variant".into(), variant.into());
    if !reason.is_null() {
        facets.insert("end_reason".into(), reason.clone());
    }
    facets.insert("turn_secs".into(), turn_secs.into());
    facets.insert("source".into(), input.source.into());
    if let Some(mode) = input.mode {
        facets.insert("mode".into(), mode.into());
    }
    let replay = input.bundle.map_or_else(ReplayRef::unavailable, |bytes| {
        ReplayRef::for_bundle(&game_accounts::store::ReplayBundle {
            replay_format: store::REPLAY_FORMAT,
            rules_rev: field_tactics_core::RULES_REV,
            engine_build: store::ENGINE_BUILD.to_string(),
            bundle: String::from_utf8_lossy(bytes).into_owned(),
            finished_at: at,
        })
    });
    HistoryReport {
        schema: HISTORY_SCHEMA,
        started_at: Some(input.started_at),
        ended_at: at,
        duration_secs: u64::try_from(at.saturating_sub(input.started_at)).unwrap_or(0),
        moves: u64::from(plies),
        end,
        rated: input.rated,
        pool: input.pool,
        variant: variant.to_string(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        engine_build: store::ENGINE_BUILD.to_string(),
        score_order: None,
        seats,
        metadata: serde_json::json!({
            "variant": variant,
            "end_reason": reason,
            "rules": input.rules,
            "turn_secs": turn_secs,
            "plies": plies,
        }),
        facets,
        replay,
    }
}

fn seat_number(player: Player) -> u16 {
    match player {
        Player::South => 0,
        Player::North => 1,
    }
}

fn unix_now() -> i64 {
    game_accounts::client::unix_now()
}

/// The redacted view a participant may see. The only way an `AnyView` is built.
fn view_for(game: &AnyGame, who: Who) -> AnyView {
    game.view(who.viewer())
}

/// The replayable record (both layouts), but only once the game is over.
fn record_if_over(game: &AnyGame) -> Option<AnyRecord> {
    if game.phase() == Phase::Over {
        game.record()
    } else {
        None
    }
}

fn new_game(rules: AnyRules, seed: u64) -> AnyGame {
    match rules {
        AnyRules::Ds(rules) => AnyGame::new_ds(rules, seed),
        AnyRules::Stratego(rules) => AnyGame::new_stratego(rules, seed),
    }
}

fn deliver(member: &mut Member, frame: &Arc<str>, now: Instant) {
    let Some(conn) = &member.conn else { return };
    if conn.tx.try_send(Outgoing::Text(frame.clone())).is_err() {
        member.conn = None;
        member.absent_since = now;
    }
}

fn members<'a>(
    seats: &'a mut PerPlayer<Option<Member>>,
    spectators: &'a mut [Member],
) -> impl Iterator<Item = (Who, &'a mut Member)> + 'a {
    let PerPlayer { south, north } = seats;
    south
        .iter_mut()
        .map(|m| (Who::Seat(Player::South), m))
        .chain(north.iter_mut().map(|m| (Who::Seat(Player::North), m)))
        .chain(spectators.iter_mut().map(|m| (Who::Spectator(m.id), m)))
}

/// A board coordinate as the core takes it. Anything that does not fit a byte
/// becomes 255, which is off every board, so the core answers `OffBoard`.
fn coord(value: i64) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}

fn optional_cell(row: Option<i64>, col: Option<i64>) -> Result<(u8, u8), RoomError> {
    match (row, col) {
        (Some(row), Some(col)) => Ok((coord(row), coord(col))),
        _ => Err(RoomError::bad_input("this action needs row and col")),
    }
}

fn raw_cell(raw: RawCell) -> (u8, u8) {
    (coord(raw.row), coord(raw.col))
}

fn setup_op(
    action: SetupAction,
    kind: Option<String>,
    row: Option<i64>,
    col: Option<i64>,
) -> Result<GameOp, RoomError> {
    Ok(match action {
        SetupAction::Place => {
            let kind = kind.ok_or_else(|| RoomError::bad_input("place needs a kind"))?;
            let (row, col) = optional_cell(row, col)?;
            GameOp::Place { kind, row, col }
        }
        SetupAction::Remove => {
            let (row, col) = optional_cell(row, col)?;
            GameOp::Remove { row, col }
        }
        SetupAction::Clear => GameOp::Clear,
        SetupAction::RandomFill => GameOp::RandomFill,
        SetupAction::Ready => GameOp::Ready,
        SetupAction::Unready => GameOp::Unready,
    })
}

/// Where this room's games are logged, when the server has a store.
struct Persist {
    store: Arc<Store>,
    local_ref: String,
    next_idx: u32,
}

/// Why a stored game could not be brought back.
#[derive(Debug)]
pub struct RestoreError(pub String);

/// What restoring a stored game produced.
pub enum Restored {
    /// The game is live again.
    Room(Box<Room>),
    /// The log already ends the game; its replay is now stored.
    Finished,
}

pub struct Room {
    code: String,
    cfg: Arc<Config>,
    game: AnyGame,
    seed: u64,
    persist: Option<Persist>,
    timer_seconds: Option<u32>,
    seats: PerPlayer<Option<Member>>,
    spectators: Vec<Member>,
    next_member_id: u64,
    rematch: PerPlayer<bool>,
    games: u32,
    turn_deadline: Option<(Player, Instant)>,
    abandon: Option<(Player, Instant)>,
    created: Instant,
    ever_connected: bool,
    last_activity: Instant,
    empty_since: Option<Instant>,
    last_key: Option<RoomKey>,
    closed: bool,
    paused: Option<Pause>,
    /// Set when accounts are in use.
    penalties: Option<PenaltyGate>,
    /// How the current game was matched (accounts only).
    matching: Option<Matching>,
    /// The current game's match is staged with accounts, so its result is
    /// reported.
    reported: bool,
    queue: Option<Queue>,
    /// Why a `Timeout` op is being played: the turn timer or abandonment.
    forfeit_kind: OutcomeKind,
    /// When the current game began (Unix seconds), for the reported duration.
    game_started: i64,
    /// Each bot seat's bot, kept between its turns. Rebuilt from the record
    /// when missing (after a restart), which gives the same bot.
    bot_brains: PerPlayer<Option<AnyBot>>,
    /// A bot whose move is being worked out.
    bot_thinking: Option<Player>,
    /// Beginner hints are on (fixed when the room is made).
    hints: bool,
    /// The party link that leads here, if the room was made for one.
    party: Option<Uuid>,
    /// A human seat has taken an action in the current game.
    human_acted: bool,
}

impl Room {
    pub fn new(
        code: String,
        cfg: Arc<Config>,
        rules: AnyRules,
        timer_seconds: Option<u32>,
        now: Instant,
        store: Option<Arc<Store>>,
    ) -> Room {
        let seed = rand::rng().random::<u64>();
        let mut room = Room {
            code,
            cfg,
            game: new_game(rules, seed),
            seed,
            persist: store.map(|store| Persist {
                store,
                local_ref: store::new_local_ref(),
                next_idx: 0,
            }),
            timer_seconds,
            seats: PerPlayer {
                south: None,
                north: None,
            },
            spectators: Vec::new(),
            next_member_id: 1,
            rematch: PerPlayer::default(),
            games: 1,
            turn_deadline: None,
            abandon: None,
            created: now,
            ever_connected: false,
            last_activity: now,
            empty_since: Some(now),
            last_key: None,
            closed: false,
            paused: None,
            penalties: None,
            matching: None,
            reported: false,
            queue: None,
            forfeit_kind: OutcomeKind::Timeout,
            game_started: unix_now(),
            bot_brains: PerPlayer {
                south: None,
                north: None,
            },
            bot_thinking: None,
            hints: false,
            party: None,
            human_acted: false,
        };
        room.last_key = Some(room.summary(now).key());
        room
    }

    /// Turns on accounts for this room: seats can be bound to accounts, the
    /// result of a game between two accounts is reported, and forfeits wait
    /// for `penalties`. A new room's games are casual unless the queue made it.
    pub fn enable_accounts(&mut self, penalties: PenaltyGate) {
        self.penalties = Some(penalties);
        let fresh = self.game.phase() == Phase::Setup
            && Player::BOTH.iter().all(|p| self.seats[*p].is_none());
        if self.matching.is_none() && fresh && self.persist.is_some() {
            self.matching = Some(Matching {
                pool: casual_pool(self.game.variant()),
                rated: false,
                request_id: None,
            });
        }
    }

    /// Turns on beginner hints. Only for private rooms, which are never rated.
    pub fn enable_hints(&mut self) {
        self.hints = true;
        self.last_key = None;
    }

    /// Ties the room to a party link. Called before anyone is seated, so it is
    /// stored with the room.
    pub fn set_party(&mut self, party: Uuid) {
        self.party = Some(party);
    }

    /// The party link that leads here.
    pub fn party(&self) -> Option<Uuid> {
        self.party
    }

    pub fn accounts_enabled(&self) -> bool {
        self.penalties.is_some()
    }

    /// How the current game is reported, if it is.
    pub fn matching(&self) -> Option<&Matching> {
        self.matching.as_ref()
    }

    /// The queue request that made this room.
    pub fn queue_request(&self) -> Option<Uuid> {
        self.queue.map(|q| q.request_id)
    }

    /// Whether the current game's result is reported to accounts.
    pub fn is_reported(&self) -> bool {
        self.reported
    }

    /// The seat `account` holds here, if any.
    pub fn seat_of(&self, account: Uuid) -> Option<Player> {
        Player::BOTH.into_iter().find(|p| {
            self.seats[*p]
                .as_ref()
                .is_some_and(|m| m.account == Some(account))
        })
    }

    /// Lines a restored room up with its accounts ledger entry. `false`
    /// means the game cannot go on (its match was called off, or a queue
    /// match never opened) and the room has been closed.
    pub fn reconcile_ledger(
        &mut self,
        entry: Option<&game_accounts::store::LedgerEntry>,
        now: Instant,
    ) -> bool {
        let Some(matching) = &self.matching else {
            return true;
        };
        let over = self.game.phase() == Phase::Over;
        let voided = entry.is_some_and(|e| e.terminal.is_some()) && !over;
        let unopened = matching.request_id.is_some() && entry.is_none_or(|e| e.opened.is_none());
        if !over && (voided || unopened) {
            self.void("match_void", "This match was called off");
            return false;
        }
        self.reported = entry.is_some();
        if let Some(request_id) = matching.request_id {
            self.queue = Some(Queue {
                request_id,
                join_deadline: now,
                state: QueueState::Open,
            });
        }
        true
    }

    /// Closes the room for good and marks its game closed in the store.
    fn void(&mut self, code: &str, message: &str) {
        let ops = LedgerOps {
            history: self.history_report(None),
            ..LedgerOps::default()
        };
        if let Some(persist) = &self.persist
            && self.game.phase() != Phase::Over
            && let Err(error) =
                persist
                    .store
                    .set_status_with(&persist.local_ref, Status::Closed, &ops)
        {
            tracing::error!(room = %self.code, %error, "could not close the stored game");
        }
        self.close_all(Some((code, message)), 4410, "match void");
    }

    /// A room the accounts queue asked for: both seats reserved, for the
    /// given accounts or bots. Play waits until every human has connected
    /// and accounts has opened the match.
    pub fn reserve_queue(
        &mut self,
        request_id: Uuid,
        matching: Matching,
        seats: [QueueSeat; 2],
        join_deadline: Instant,
        now: Instant,
    ) {
        self.matching = Some(matching);
        self.queue = Some(Queue {
            request_id,
            join_deadline,
            state: QueueState::Waiting,
        });
        for (player, seat) in Player::BOTH.into_iter().zip(seats) {
            let member = match seat {
                QueueSeat::Human(account) => self.account_member(account, "Player", false, now),
                QueueSeat::Bot(bot) => self.bot_member(&bot, now),
            };
            self.seats[player] = Some(member);
        }
        self.save_game();
        self.last_key = Some(self.summary(now).key());
    }

    /// The queue room's match, ready to open once both players are in.
    pub fn take_queue_open(&mut self, now: Instant) -> Option<QueueOpen> {
        let queue = self.queue?;
        if queue.state != QueueState::Waiting || now >= queue.join_deadline || self.closed {
            return None;
        }
        let everyone = Player::BOTH.iter().all(|p| {
            self.seats[*p]
                .as_ref()
                .is_some_and(|m| m.auth.is_some() || m.bot.is_some())
        });
        if !everyone {
            return None;
        }
        let open = self.open_match()?;
        if let Some(queue) = &mut self.queue {
            queue.state = QueueState::Opening;
        }
        // Keeps the names the players signed in with.
        self.save_game();
        Some(QueueOpen {
            open,
            deadline: queue.join_deadline,
        })
    }

    /// Accounts answered the queue room's open: play begins, or the room
    /// closes.
    pub fn queue_opened(&mut self, result: Result<Opened, String>, now: Instant) {
        let Some(queue) = &mut self.queue else { return };
        if self.closed || queue.state != QueueState::Opening {
            return;
        }
        match result {
            Ok(_) => {
                queue.state = QueueState::Open;
                self.reported = true;
                self.game_started = unix_now();
                self.last_activity = now;
                tracing::info!(room = %self.code, "queue match opened");
                self.finish_op(now, None);
                self.broadcast_state(now, None, false);
            }
            Err(error) => {
                tracing::warn!(room = %self.code, %error, "queue match could not open");
                self.void("match_failed", "Match couldn't start");
            }
        }
    }

    /// The accounts queue called the room off. Only a match that has not
    /// opened is canceled.
    pub fn cancel_queue(&mut self) -> bool {
        match self.queue {
            Some(queue) if queue.state != QueueState::Open => {
                self.void("match_cancelled", "This match was canceled");
                true
            }
            _ => false,
        }
    }

    fn awaiting_open(&self) -> bool {
        self.queue.is_some_and(|q| q.state != QueueState::Open)
    }

    /// Disconnects every signed-in connection `closes` picks (a revoked
    /// session, a suspended account), with close code 4401.
    pub fn close_signed_in(
        &mut self,
        closes: impl Fn(&game_accounts::Player) -> bool,
        now: Instant,
    ) -> usize {
        let clock = self.clock(now);
        let mut closed = 0;
        for player in Player::BOTH {
            let Some(member) = self.seats[player].as_mut() else {
                continue;
            };
            if !member.auth.as_ref().is_some_and(&closes) {
                continue;
            }
            member.auth = None;
            if let Some(conn) = member.conn.take() {
                let _ = conn.tx.try_send(Outgoing::Close {
                    code: game_accounts::auth::REVOKED_CLOSE_CODE,
                    reason: "signed out",
                });
                member.absent_since = clock;
                closed += 1;
            }
        }
        if closed > 0 {
            self.finish_op(now, None);
        }
        closed
    }

    /// The accounts open for the current game, when both seats hold accounts.
    fn open_match(&self) -> Option<OpenMatch> {
        let matching = self.matching.as_ref()?;
        let persist = self.persist.as_ref()?;
        let local_ref = ledger::match_ref(&persist.local_ref)?;
        let mut seats = Vec::with_capacity(2);
        let mut bots = false;
        for player in Player::BOTH {
            let member = self.seats[player].as_ref()?;
            bots |= member.bot.is_some();
            seats.push(Seat {
                seat: seat_number(player),
                account_id: member.account?,
                bot: member.bot.is_some(),
            });
        }
        Some(OpenMatch {
            local_ref,
            pool: matching.pool.clone(),
            rules_version: field_tactics_core::RULES_REV.to_string(),
            source: if matching.request_id.is_some() {
                MatchSource::Queue
            } else {
                MatchSource::Room
            },
            request_id: matching.request_id,
            room_code: self.code.clone(),
            seats,
            time_control: TimeControl::Realtime {
                turn_secs: self.timer_seconds.unwrap_or(0),
            },
            // A game with a bot seat is always casual: bots have ratings for
            // comparison only, so a human never gains or loses points to one.
            // So is every party game, whoever sits in it.
            rated: matching.rated && !bots && self.party.is_none(),
            variant: variant_name(self.game.variant()).to_string(),
            config: serde_json::json!({
                "rules": self.game.rules(),
                "timer_seconds": self.timer_seconds,
            }),
        })
    }

    /// The seat outcomes and result to report with the action that ended
    /// the current game.
    fn ending_ops(&self) -> LedgerOps {
        let Some(result) = self.game.result() else {
            return LedgerOps::default();
        };
        let at = unix_now();
        let (outcomes, placements) = standings(&result, &self.forfeit_kind, at);
        LedgerOps {
            open: None,
            outcomes,
            terminal: Some(Terminal::Result(MatchResult {
                placements,
                ended_at: at,
                duration_secs: u64::try_from(at.saturating_sub(self.game_started)).unwrap_or(0),
                moves: u64::from(self.game.ply()),
                extra: serde_json::json!({ "reason": result.reason }),
            })),
            history: None,
        }
    }

    /// The history report of the current game: once it is over (`bundle` is
    /// its replay, if one was written) or, when it is not, as abandoned.
    /// `None` unless the game started and a seat holds a full account.
    fn history_report(&self, bundle: Option<&[u8]>) -> Option<HistoryReport> {
        let persist = self.persist.as_ref()?;
        ledger::match_ref(&persist.local_ref)?;
        let full = |m: &Member| m.account.is_some() && m.bot.is_none() && !m.guest;
        if !Player::BOTH
            .iter()
            .any(|p| self.seats[*p].as_ref().is_some_and(full))
        {
            return None;
        }
        let over = self.game.phase() == Phase::Over;
        if !over && !(self.game.phase() == Phase::Play || self.human_acted) {
            return None;
        }
        let result = if over { self.game.result() } else { None };
        if over && result.is_none() {
            return None;
        }
        let mut seats = PerPlayer::<Option<HistorySeatInput>>::default();
        for player in Player::BOTH {
            let member = self.seats[player].as_ref()?;
            seats[player] = Some(HistorySeatInput {
                account: member.account,
                name: member.name.clone(),
                bot: member.bot,
                guest: member.guest,
            });
        }
        let rated = self.reported && self.open_match().is_some_and(|o| o.rated);
        let pool = self
            .matching
            .as_ref()
            .map_or_else(|| casual_pool(self.game.variant()), |m| m.pool.clone());
        let source = if self
            .matching
            .as_ref()
            .is_some_and(|m| m.request_id.is_some())
        {
            "queue"
        } else {
            "room"
        };
        let at = unix_now();
        Some(build_history_report(HistoryInput {
            seats: PerPlayer {
                south: seats.south?,
                north: seats.north?,
            },
            variant: self.game.variant(),
            rules: self.game.rules(),
            result,
            plies: self.game.ply(),
            started_at: self.game_started,
            ended_at: at,
            rated,
            pool,
            source,
            turn_secs: self.timer_seconds.unwrap_or(0),
            mode: None,
            bundle,
        }))
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn is_closed(&self) -> bool {
        self.closed
    }

    /// The store reference of the current game, when it is logged.
    pub fn local_ref(&self) -> Option<&str> {
        self.persist.as_ref().map(|p| p.local_ref.as_str())
    }

    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }

    /// Brings the room in line with the server's quiesce. `Some(until)`
    /// pauses it (or moves the end of the pause); `None` resumes it and
    /// credits the paused time back to every timer, as if it never passed.
    pub fn sync_pause(&mut self, until: Option<Instant>, now: Instant) {
        match (self.paused, until) {
            (None, None) => {}
            (Some(pause), Some(until)) => self.paused = Some(Pause { until, ..pause }),
            (None, Some(until)) => {
                self.paused = Some(Pause { since: now, until });
                tracing::info!(room = %self.code, "paused");
                self.broadcast_paused(now);
            }
            (Some(pause), None) => self.resume(pause.since, now),
        }
    }

    /// The time timers are measured against: while paused it stands still at
    /// the start of the pause, so a timer started meanwhile loses nothing.
    fn clock(&self, now: Instant) -> Instant {
        self.paused.map_or(now, |pause| pause.since)
    }

    fn retry_after_ms(&self, now: Instant) -> u64 {
        let left = self
            .paused
            .map_or(0, |pause| millis_until(pause.until, now));
        left.clamp(MIN_RETRY_AFTER_MS, MAX_RETRY_AFTER_MS)
    }

    fn paused_frame(&self, now: Instant) -> Arc<str> {
        ServerMessage::Paused {
            retry_after_ms: self.retry_after_ms(now),
            action: None,
        }
        .to_json()
        .into()
    }

    fn broadcast_paused(&mut self, now: Instant) {
        let frame = self.paused_frame(now);
        for (_, member) in members(&mut self.seats, &mut self.spectators) {
            deliver(member, &frame, now);
        }
    }

    fn resume(&mut self, since: Instant, now: Instant) {
        let paused = now.saturating_duration_since(since);
        self.paused = None;
        if let Some((_, at)) = &mut self.turn_deadline {
            *at += paused;
        }
        if let Some((_, at)) = &mut self.abandon {
            *at += paused;
        }
        self.created += paused;
        self.last_activity += paused;
        if let Some(at) = &mut self.empty_since {
            *at += paused;
        }
        for (_, member) in members(&mut self.seats, &mut self.spectators) {
            member.absent_since += paused;
        }
        if self.closed {
            return;
        }
        tracing::info!(room = %self.code, paused_ms = paused.as_millis(), "resumed");
        // Fresh clocks for everyone: the room frame carries the abandon
        // clock, the view frame the turn clock.
        self.last_key = None;
        self.finish_op(now, None);
        self.broadcast_state(now, None, false);
    }

    #[doc(hidden)]
    pub fn state_hash(&self) -> u64 {
        self.game.state_hash()
    }

    fn game_config(&self) -> GameConfig {
        GameConfig {
            variant: self.game.variant(),
            rules: serde_json::to_value(self.game.rules()).unwrap_or(Value::Null),
            seed: self.seed,
            timer_seconds: self.timer_seconds,
            game_no: self.games,
            matching: self.matching.clone(),
            hints: self.hints,
            party: self.party,
        }
    }

    /// Writes the current game's row (seats and config) to the store. Once
    /// both seats of a casual game hold accounts, its match is staged with
    /// accounts in the same write; if that fails the game is played
    /// unreported.
    fn save_game(&mut self) {
        let Some(persist) = &self.persist else { return };
        let seat = |m: &Option<Member>| {
            m.as_ref().map(|m| StoredSeat {
                name: m.name.clone(),
                token_hash: m.token_hash.clone(),
                account_id: m.account,
                bot: m.bot,
                guest: m.guest,
            })
        };
        let row = GameRow {
            local_ref: persist.local_ref.clone(),
            room_code: self.code.clone(),
            seats: PerPlayer {
                south: seat(&self.seats.south),
                north: seat(&self.seats.north),
            },
            config: self.game_config(),
            rules_rev: field_tactics_core::RULES_REV,
            engine_build: store::ENGINE_BUILD.to_string(),
        };
        let open = if self.reported || self.queue.is_some() {
            None
        } else {
            self.open_match()
        };
        if let Some(open) = open {
            let ops = LedgerOps {
                open: Some(open),
                ..LedgerOps::default()
            };
            match persist.store.save_game_with(&row, &ops) {
                Ok(()) => {
                    self.reported = true;
                    return;
                }
                Err(error) => {
                    tracing::error!(room = %self.code, %error, "could not stage the match; it is unreported");
                }
            }
        }
        if let Err(error) = persist.store.save_game(&row) {
            tracing::error!(room = %self.code, %error, "could not save the room");
        }
    }

    /// Rebuilds a stored game by replaying its log. Every seat comes back
    /// disconnected, and every timer starts afresh from `now`.
    pub fn restore(
        row: GameRow,
        actions: &[LoggedAction],
        cfg: Arc<Config>,
        store: Arc<Store>,
        now: Instant,
    ) -> Result<Restored, RestoreError> {
        let fail = |why: String| Err(RestoreError(why));
        if row.rules_rev != field_tactics_core::RULES_REV {
            return fail(format!(
                "rules_rev {} but this engine is {}",
                row.rules_rev,
                field_tactics_core::RULES_REV
            ));
        }
        let rules = crate::state::parse_rules(row.config.variant, Some(row.config.rules.clone()))
            .map_err(|e| RestoreError(format!("rules: {}", e.message)))?;
        let mut game = new_game(rules, row.config.seed);
        for (i, action) in actions.iter().enumerate() {
            if usize::try_from(action.idx).ok() != Some(i) {
                return fail(format!("action {i} is numbered {}", action.idx));
            }
            if let Err(error) = action.op.apply(&mut game, action.actor) {
                return fail(format!("action {i} was refused on replay: {error}"));
            }
            let hash = game.state_hash();
            if hash != action.state_hash {
                return fail(format!(
                    "state after action {i} is {} but {} was logged",
                    store::hash_hex(hash),
                    store::hash_hex(action.state_hash)
                ));
            }
        }
        let mut room = Room::new(
            row.room_code.clone(),
            cfg,
            rules,
            row.config.timer_seconds,
            now,
            Some(store.clone()),
        );
        room.game = game;
        room.seed = row.config.seed;
        room.games = row.config.game_no;
        room.matching = row.config.matching.clone();
        room.hints = row.config.hints;
        room.party = row.config.party;
        room.persist = Some(Persist {
            store,
            local_ref: row.local_ref.clone(),
            next_idx: u32::try_from(actions.len()).unwrap_or(u32::MAX),
        });
        for player in Player::BOTH {
            room.seats[player] = row.seats[player].as_ref().map(|seat| {
                let id = room.next_id();
                Member {
                    id,
                    token_hash: seat.token_hash.clone(),
                    name: seat.name.clone(),
                    conn: None,
                    absent_since: now,
                    account: seat.account_id,
                    auth: None,
                    bot: seat.bot,
                    guest: seat.guest,
                }
            });
        }
        room.human_acted = actions.iter().any(|a| {
            a.op != GameOp::Timeout
                && room.seats[a.actor]
                    .as_ref()
                    .is_some_and(|m| m.bot.is_none())
        });
        // Nobody can be connected yet; the room waits the usual empty-room
        // time for them before it closes.
        room.ever_connected = true;
        if room.game.phase() == Phase::Over {
            room.write_replay_now();
            return Ok(Restored::Finished);
        }
        if room.game.phase() == Phase::Play {
            room.turn_deadline = room
                .timer_seconds
                .map(|secs| (room.game.turn(), now + room.cfg.timer_unit * secs));
        }
        room.last_key = Some(room.summary(now).key());
        Ok(Restored::Room(Box::new(room)))
    }

    /// The replay bundle of the current game, when it is over.
    fn replay_bundle(&self) -> Option<Vec<u8>> {
        let record = record_if_over(&self.game)?;
        let names = PerPlayer {
            south: self.seats.south.as_ref().map(|m| m.name.clone()),
            north: self.seats.north.as_ref().map(|m| m.name.clone()),
        };
        match replay::bundle(
            &record,
            &names,
            &GameConfig {
                party: None,
                ..self.game_config()
            },
            &self.code,
            self.game.result(),
        ) {
            Ok(bundle) => Some(bundle),
            Err(error) => {
                tracing::error!(room = %self.code, %error, "could not build the replay");
                None
            }
        }
    }

    /// Stores the replay of a game that ended without a new action to log it
    /// with (it was already over when restored).
    fn write_replay_now(&self) {
        let Some(persist) = &self.persist else { return };
        let bundle = self.replay_bundle();
        let ops = LedgerOps {
            history: self.history_report(bundle.as_deref()),
            ..LedgerOps::default()
        };
        let result = match bundle {
            Some(bundle) => persist.store.finish_with(&persist.local_ref, &bundle, &ops),
            None => persist
                .store
                .set_status_with(&persist.local_ref, Status::Finished, &ops),
        };
        if let Err(error) = result {
            tracing::error!(room = %self.code, %error, "could not store the replay");
        }
    }

    /// Plays one game action for `seat`. With a store it is tried on a copy
    /// first and kept only once the log has it.
    fn play_op(
        &mut self,
        seat: Player,
        op: GameOp,
        now: Instant,
    ) -> Result<Option<AnyReport>, RoomError> {
        let before = self.game.phase();
        if self.persist.is_none() {
            let report = op.apply(&mut self.game, seat)?;
            self.last_activity = now;
            return Ok(report);
        }
        let mut next = self.game.clone();
        let report = op.apply(&mut next, seat)?;
        let previous = std::mem::replace(&mut self.game, next);
        let ended = before != Phase::Over && self.game.phase() == Phase::Over;
        let bundle = if ended { self.replay_bundle() } else { None };
        let human =
            op != GameOp::Timeout && self.seats[seat].as_ref().is_some_and(|m| m.bot.is_none());
        let was_acted = self.human_acted;
        self.human_acted |= human;
        let mut ops = if ended && self.reported {
            self.ending_ops()
        } else {
            LedgerOps::default()
        };
        if ended {
            ops.history = self.history_report(bundle.as_deref());
        }
        let persist = self.persist.as_mut().expect("checked above");
        let logged = LoggedAction {
            idx: persist.next_idx,
            actor: seat,
            op,
            state_hash: self.game.state_hash(),
        };
        let mut saved =
            persist
                .store
                .append_with(&persist.local_ref, &logged, bundle.as_deref(), &ops);
        if let Err(error) = &saved
            && !ops.is_empty()
        {
            // The game must not get stuck on accounts bookkeeping.
            tracing::error!(room = %self.code, %error, "could not stage the result; it is unreported");
            saved = persist.store.append_with(
                &persist.local_ref,
                &logged,
                bundle.as_deref(),
                &ops.history_only(),
            );
        }
        if let Err(error) = saved {
            tracing::error!(room = %self.code, %error, "could not log an action");
            self.game = previous;
            self.human_acted = was_acted;
            return Err(RoomError::new(
                "storage_failed",
                "the server could not save that action; try again",
            ));
        }
        persist.next_idx += 1;
        self.last_activity = now;
        Ok(report)
    }

    fn phase(&self) -> RoomPhase {
        if self.seats.south.is_none() || self.seats.north.is_none() || self.awaiting_open() {
            return RoomPhase::Waiting;
        }
        match self.game.phase() {
            Phase::Setup => RoomPhase::Setup,
            Phase::Play => RoomPhase::Play,
            Phase::Over => RoomPhase::Over,
        }
    }

    pub fn summary(&self, now: Instant) -> RoomSummary {
        let name = |seat: &Option<Member>| seat.as_ref().map(|m| m.name.clone());
        let live = |seat: &Option<Member>| {
            seat.as_ref()
                .is_some_and(|m| m.conn.is_some() || m.bot.is_some())
        };
        RoomSummary {
            code: self.code.clone(),
            phase: self.phase(),
            names: PerPlayer {
                south: name(&self.seats.south),
                north: name(&self.seats.north),
            },
            connected: PerPlayer {
                south: live(&self.seats.south),
                north: live(&self.seats.north),
            },
            spectators: self.spectators.iter().filter(|m| m.conn.is_some()).count(),
            variant: self.game.variant(),
            rules: self.game.rules(),
            timer_seconds: self.timer_seconds,
            rematch: self.rematch,
            games: self.games,
            abandon: self.abandon.map(|(player, at)| AbandonInfo {
                player,
                remaining_ms: millis_until(at, now),
            }),
            hints: self.hints,
            bots: PerPlayer {
                south: self.bot_of(Player::South),
                north: self.bot_of(Player::North),
            },
        }
    }

    fn deadline(&self, now: Instant) -> Option<Deadline> {
        if self.game.phase() != Phase::Play {
            return None;
        }
        self.turn_deadline.map(|(player, at)| Deadline {
            player,
            remaining_ms: millis_until(at, now),
        })
    }

    fn next_id(&mut self) -> u64 {
        let id = self.next_member_id;
        self.next_member_id += 1;
        id
    }

    /// A new participant and the bearer token that identifies them.
    fn new_member(&mut self, name: &str, fallback: &str, now: Instant) -> (Member, String) {
        let token = util::generate_token();
        let member = Member {
            id: self.next_id(),
            token_hash: util::hash_token(&token),
            name: util::sanitize_name(name, self.cfg.max_name_chars, fallback),
            conn: None,
            absent_since: now,
            account: None,
            auth: None,
            bot: None,
            guest: false,
        };
        (member, token)
    }

    /// A seat the server plays. Like an account seat it has no bearer
    /// token, so no connection can claim it.
    fn bot_member(&mut self, bot: &BotSeat, now: Instant) -> Member {
        let name = bot
            .account
            .as_ref()
            .map_or_else(|| bots::default_name(bot.difficulty), |(_, n)| n.clone());
        Member {
            id: self.next_id(),
            token_hash: String::new(),
            name: util::sanitize_name(&name, self.cfg.max_name_chars, "Bot"),
            conn: None,
            absent_since: now,
            account: bot.account.as_ref().map(|(id, _)| *id),
            auth: None,
            bot: Some(bot.difficulty),
            guest: false,
        }
    }

    /// Seats a bot. Used right after `new`, before the creator is seated.
    pub fn seat_bot(&mut self, seat: Player, bot: &BotSeat, now: Instant) {
        let member = self.bot_member(bot, now);
        self.seats[seat] = Some(member);
    }

    fn bot_of(&self, seat: Player) -> Option<Difficulty> {
        self.seats[seat].as_ref().and_then(|m| m.bot)
    }

    /// A seat held by an account. It has no bearer token: the player signs
    /// in on the socket instead.
    fn account_member(&mut self, account: Uuid, name: &str, guest: bool, now: Instant) -> Member {
        Member {
            id: self.next_id(),
            token_hash: String::new(),
            name: util::sanitize_name(name, self.cfg.max_name_chars, "Player"),
            conn: None,
            absent_since: now,
            account: Some(account),
            auth: None,
            bot: None,
            guest,
        }
    }

    /// Seats the signed-in creator. Used once, right after `new`.
    pub fn seat_creator_account(
        &mut self,
        seat: Player,
        account: Uuid,
        name: &str,
        guest: bool,
        now: Instant,
    ) {
        let member = self.account_member(account, name, guest, now);
        self.seats[seat] = Some(member);
        self.save_game();
        self.finish_op(now, None);
    }

    /// Seats a signed-in player in the free seat, or hands back the seat
    /// they already hold.
    pub fn join_account(
        &mut self,
        account: Uuid,
        name: &str,
        guest: bool,
        now: Instant,
    ) -> Result<Player, Refusal> {
        if self.closed {
            return Err(Refusal::Gone);
        }
        if let Some(seat) = self.seat_of(account) {
            return Ok(seat);
        }
        if self.paused.is_some() {
            return Err(Refusal::Paused);
        }
        if self.queue.is_some() {
            return Err(Refusal::RoomFull);
        }
        let seat = if self.seats.south.is_none() {
            Player::South
        } else if self.seats.north.is_none() {
            Player::North
        } else {
            return Err(Refusal::RoomFull);
        };
        let member = self.account_member(account, name, guest, now);
        self.seats[seat] = Some(member);
        self.save_game();
        self.last_activity = now;
        self.finish_op(now, None);
        Ok(seat)
    }

    /// Seats the creator. Used once, right after `new`.
    pub fn seat_creator(&mut self, seat: Player, name: &str, now: Instant) -> String {
        let (member, token) = self.new_member(name, "Player", now);
        self.seats[seat] = Some(member);
        self.save_game();
        self.finish_op(now, None);
        token
    }

    /// Seats the second player in the seat the creator did not take.
    pub fn join(&mut self, name: &str, now: Instant) -> Result<(Player, String), Refusal> {
        if self.closed {
            return Err(Refusal::Gone);
        }
        if self.paused.is_some() {
            return Err(Refusal::Paused);
        }
        if self.queue.is_some() {
            return Err(Refusal::RoomFull);
        }
        let seat = if self.seats.south.is_none() {
            Player::South
        } else if self.seats.north.is_none() {
            Player::North
        } else {
            return Err(Refusal::RoomFull);
        };
        let (member, token) = self.new_member(name, "Player", now);
        self.seats[seat] = Some(member);
        self.save_game();
        self.last_activity = now;
        self.finish_op(now, None);
        Ok((seat, token))
    }

    pub fn spectate(&mut self, name: &str, now: Instant) -> Result<String, Refusal> {
        if self.closed {
            return Err(Refusal::Gone);
        }
        if self.spectators.len() >= self.cfg.max_spectators {
            return Err(Refusal::SpectatorsFull);
        }
        let (member, token) = self.new_member(name, "Spectator", now);
        self.spectators.push(member);
        Ok(token)
    }

    fn find(&self, token: &str) -> Option<Who> {
        let token = util::hash_token(token);
        let token = token.as_str();
        let seat = Player::BOTH.into_iter().find(|p| {
            self.seats[*p]
                .as_ref()
                .is_some_and(|m| util::tokens_match(&m.token_hash, token))
        });
        if let Some(player) = seat {
            return Some(Who::Seat(player));
        }
        self.spectators
            .iter()
            .find(|m| util::tokens_match(&m.token_hash, token))
            .map(|m| Who::Spectator(m.id))
    }

    fn member_mut(&mut self, who: Who) -> Option<&mut Member> {
        match who {
            Who::Seat(player) => self.seats[player].as_mut(),
            Who::Spectator(id) => self.spectators.iter_mut().find(|m| m.id == id),
        }
    }

    /// Binds a new connection to the participant that owns `token`, replacing
    /// an older connection of the same participant. Sends `welcome` to it.
    pub fn attach(&mut self, token: &str, conn: Conn, now: Instant) -> Option<Who> {
        if self.closed {
            return None;
        }
        let who = self.find(token)?;
        self.attach_who(who, conn, now);
        Some(who)
    }

    /// Binds a new connection to the seat held by the signed-in `player`.
    /// In a queue room the seat takes the player's account name.
    pub fn attach_account(
        &mut self,
        player: &game_accounts::Player,
        conn: Conn,
        now: Instant,
    ) -> Option<Who> {
        if self.closed {
            return None;
        }
        let seat = self.seat_of(player.id)?;
        let waiting = self.awaiting_open();
        let max = self.cfg.max_name_chars;
        if let Some(member) = self.seats[seat].as_mut() {
            member.auth = Some(player.clone());
            member.guest = player.guest;
            if waiting {
                member.name = util::sanitize_name(&player.name, max, "Player");
            }
        }
        let who = Who::Seat(seat);
        self.attach_who(who, conn, now);
        Some(who)
    }

    fn attach_who(&mut self, who: Who, conn: Conn, now: Instant) {
        if self.paused.is_none() {
            self.process_deadlines(now);
        }
        let conn_id = conn.id;
        if let Some(member) = self.member_mut(who) {
            if let Some(old) = member.conn.take() {
                let _ = old.tx.try_send(Outgoing::Close {
                    code: 4409,
                    reason: "replaced by a newer connection",
                });
            }
            member.conn = Some(conn);
        }
        self.ever_connected = true;
        self.last_activity = self.clock(now);
        self.send_welcome(who, now);
        if self.paused.is_some() {
            let frame = self.paused_frame(now);
            if let Some(member) = self.member_mut(who) {
                deliver(member, &frame, now);
            }
        }
        self.finish_op(now, Some(conn_id));
    }

    /// The socket behind `conn_id` is gone. Stale ids (already replaced) are ignored.
    pub fn detach(&mut self, who: Who, conn_id: u64, now: Instant) {
        let clock = self.clock(now);
        let Some(member) = self.member_mut(who) else {
            return;
        };
        if member.conn.as_ref().map(|c| c.id) != Some(conn_id) {
            return;
        }
        member.conn = None;
        member.absent_since = clock;
        self.finish_op(now, None);
    }

    /// A message from a connected participant. `Err` is for the sender only.
    pub fn handle(&mut self, who: Who, msg: ClientMessage, now: Instant) -> Result<(), RoomError> {
        if self.closed {
            return Err(RoomError::new("room_expired", "this room has closed"));
        }
        if self.paused.is_some() {
            return Err(RoomError::paused(self.retry_after_ms(now)));
        }
        self.process_deadlines(now);
        let result = self.apply(who, msg, now);
        self.finish_op(now, None);
        result
    }

    fn apply(&mut self, who: Who, msg: ClientMessage, now: Instant) -> Result<(), RoomError> {
        let seat = match who {
            Who::Seat(player) => player,
            Who::Spectator(_) => {
                return match msg {
                    ClientMessage::Ping => Ok(()),
                    _ => Err(RoomError::new(
                        "not_a_player",
                        "spectators cannot take part in the game",
                    )),
                };
            }
        };
        let before = self.game.phase();
        if self.awaiting_open() && !matches!(msg, ClientMessage::Ping) {
            return Err(RoomError::new(
                "match_starting",
                "the match is still starting; try again in a moment",
            ));
        }
        let op = match msg {
            ClientMessage::Ping => return Ok(()),
            ClientMessage::Rematch { vote } => {
                return self.rematch_vote(seat, vote.unwrap_or(true), now);
            }
            ClientMessage::Setup {
                action,
                kind,
                row,
                col,
            } => setup_op(action, kind, row, col)?,
            ClientMessage::Move { from, to } => {
                let (from, to) = (raw_cell(from), raw_cell(to));
                GameOp::Move {
                    from: [from.0, from.1],
                    to: [to.0, to.1],
                }
            }
            ClientMessage::Resign => GameOp::Resign,
        };
        let report = self.play_op(seat, op, now)?;
        self.after_action(before, now, report);
        Ok(())
    }

    fn rematch_vote(&mut self, seat: Player, vote: bool, now: Instant) -> Result<(), RoomError> {
        if self.game.phase() != Phase::Over {
            return Err(GameError::WrongPhase.into());
        }
        self.rematch[seat] = vote;
        self.last_activity = now;
        if self.rematch.south && self.rematch.north {
            self.seed = rand::rng().random::<u64>();
            self.game = self.game.rematch(self.seed);
            self.games += 1;
            if let Some(persist) = &mut self.persist {
                persist.local_ref = store::new_local_ref();
                persist.next_idx = 0;
            }
            // A rematch is a fresh, casual match.
            if let Some(matching) = &mut self.matching {
                matching.pool = casual_pool(self.game.variant());
                matching.rated = false;
                matching.request_id = None;
            }
            self.queue = None;
            self.reported = false;
            self.forfeit_kind = OutcomeKind::Timeout;
            self.game_started = unix_now();
            self.human_acted = false;
            self.save_game();
            self.rematch = PerPlayer::default();
            self.turn_deadline = None;
            self.abandon = None;
            self.bot_brains = PerPlayer {
                south: None,
                north: None,
            };
            self.bot_thinking = None;
            tracing::info!(room = %self.code, game = self.games, "rematch started");
            self.broadcast_state(now, None, false);
        }
        Ok(())
    }

    /// Runs after every accepted game action: timers and the state frames.
    fn after_action(&mut self, before: Phase, now: Instant, report: Option<AnyReport>) {
        let after = self.game.phase();
        match after {
            Phase::Play => {
                self.turn_deadline = self
                    .timer_seconds
                    .map(|secs| (self.game.turn(), now + self.cfg.timer_unit * secs));
            }
            Phase::Over => {
                self.turn_deadline = None;
                self.abandon = None;
            }
            Phase::Setup => {}
        }
        let ended = after == Phase::Over && before != Phase::Over;
        if ended {
            for seat in Player::BOTH {
                if self.bot_of(seat).is_some() {
                    self.rematch[seat] = true;
                }
            }
            tracing::info!(
                room = %self.code,
                game = self.games,
                plies = self.game.ply(),
                result = ?self.game.result(),
                "game over"
            );
        }
        self.broadcast_state(now, report, ended);
    }

    /// Ends the game when the turn timer or the abandon timer has run out.
    fn process_deadlines(&mut self, now: Instant) {
        if self.game.phase() != Phase::Play {
            return;
        }
        let loser = match (self.turn_deadline, self.abandon) {
            (Some((player, at)), _) if now >= at => Some((player, "turn timer ran out", false)),
            (_, Some((player, at))) if now >= at => Some((player, "seat abandoned", true)),
            _ => None,
        };
        let Some((player, why, abandoned)) = loser else {
            return;
        };
        if self.reported && self.penalties.as_ref().is_some_and(|allowed| !allowed()) {
            // Accounts cannot vouch for the clocks right now: give the
            // player the full period again rather than a forfeit.
            if abandoned {
                self.abandon = Some((player, now + self.cfg.abandon_after));
            } else if let Some(secs) = self.timer_seconds {
                self.turn_deadline = Some((player, now + self.cfg.timer_unit * secs));
            }
            tracing::info!(room = %self.code, loser = ?player, why, "forfeit withheld");
            self.broadcast_state(now, None, false);
            return;
        }
        self.forfeit_kind = if abandoned {
            OutcomeKind::Disconnect
        } else {
            OutcomeKind::Timeout
        };
        let before = self.game.phase();
        if self.play_op(player, GameOp::Timeout, now).is_ok() {
            tracing::info!(room = %self.code, loser = ?player, why, "forfeit");
            self.after_action(before, now, None);
        }
    }

    /// Janitor entry point. Returns true when the room should be removed.
    pub fn tick(&mut self, now: Instant) -> bool {
        if self.closed {
            return true;
        }
        // Quiesced: every timer stands still and nothing expires.
        if self.paused.is_some() {
            return false;
        }
        self.process_deadlines(now);
        let grace = self.cfg.spectator_grace;
        self.spectators
            .retain(|m| m.conn.is_some() || now.saturating_duration_since(m.absent_since) < grace);
        self.finish_op(now, None);

        if let Some(queue) = self.queue
            && queue.state == QueueState::Waiting
            && now >= queue.join_deadline
        {
            tracing::info!(room = %self.code, "queue match not joined in time");
            self.void("match_void", "Your opponent didn't arrive in time");
            return true;
        }
        let age = |since: Instant| now.saturating_duration_since(since);
        // Someone who opened a party link and put the phone away gets the whole
        // empty-room time to come back.
        let unclaimed = self.party.is_none()
            && !self.ever_connected
            && age(self.created) >= self.cfg.room_unclaimed;
        let idle = age(self.last_activity) >= self.cfg.room_idle;
        let empty = self
            .empty_since
            .is_some_and(|t| age(t) >= self.cfg.room_empty);
        if unclaimed || idle || empty {
            tracing::info!(room = %self.code, unclaimed, idle, empty, "room expired");
            let mut ops = if self.reported && self.game.phase() != Phase::Over {
                LedgerOps {
                    terminal: Some(Terminal::Abandon {
                        reason: AbandonReason::NoContest,
                    }),
                    ..LedgerOps::default()
                }
            } else {
                LedgerOps::default()
            };
            if self.game.phase() != Phase::Over {
                ops.history = self.history_report(None);
            }
            if self.game.phase() != Phase::Over
                && let Some(persist) = &self.persist
                && let Err(error) =
                    persist
                        .store
                        .set_status_with(&persist.local_ref, Status::Closed, &ops)
            {
                tracing::error!(room = %self.code, %error, "could not close the stored game");
            }
            self.close_all(
                Some(("room_expired", "this room has closed")),
                4404,
                "room expired",
            );
            return true;
        }
        false
    }

    /// Closes every connection (optionally after an `error` frame) and marks
    /// the room as closed.
    pub fn close_all(&mut self, error: Option<(&str, &str)>, code: u16, reason: &'static str) {
        self.closed = true;
        let frame: Option<Arc<str>> = error.map(|(c, m)| error_frame(c, m).into());
        for (_, member) in members(&mut self.seats, &mut self.spectators) {
            if let Some(conn) = member.conn.take() {
                if let Some(frame) = &frame {
                    let _ = conn.tx.try_send(Outgoing::Text(frame.clone()));
                }
                let _ = conn.tx.try_send(Outgoing::Close { code, reason });
            }
        }
    }

    /// Whether a bot may act now: the room is live, full, opened and not
    /// paused for an update.
    fn bots_can_act(&self) -> bool {
        !self.closed
            && self.paused.is_none()
            && !self.awaiting_open()
            && self.seats.south.is_some()
            && self.seats.north.is_some()
    }

    /// Sets up every bot seat that is not ready yet: a random layout, then
    /// ready. Quick, so it runs inline.
    fn bot_setup(&mut self, now: Instant) {
        if !self.bots_can_act() || self.game.phase() != Phase::Setup {
            return;
        }
        for seat in Player::BOTH {
            if self.bot_of(seat).is_none() || self.game.phase() != Phase::Setup {
                continue;
            }
            // Refused once the bot is ready.
            if self.play_op(seat, GameOp::RandomFill, now).is_err() {
                continue;
            }
            let before = self.game.phase();
            match self.play_op(seat, GameOp::Ready, now) {
                Ok(report) => self.after_action(before, now, report),
                Err(error) => {
                    tracing::error!(room = %self.code, ?seat, error = %error.message, "bot could not ready");
                }
            }
        }
    }

    /// The bot move due now, to be worked out away from the room lock and
    /// handed back to `bot_done`. `None` when no bot is to move or one is
    /// already thinking.
    pub fn bot_job(&mut self) -> Option<BotJob> {
        if !self.bots_can_act() || self.game.phase() != Phase::Play || self.bot_thinking.is_some() {
            return None;
        }
        let seat = self.game.turn();
        let difficulty = self.bot_of(seat)?;
        let bot = match self.bot_brains[seat].take() {
            Some(bot) => bot,
            None => {
                let record = self.game.record()?;
                let actions = record.action_count();
                match AnyBot::resume(
                    difficulty,
                    seat,
                    bots::bot_seed(self.seed, seat),
                    &record,
                    actions,
                ) {
                    Ok(bot) => bot,
                    Err(error) => {
                        tracing::error!(room = %self.code, ?seat, %error, "bot could not resume");
                        return None;
                    }
                }
            }
        };
        self.bot_thinking = Some(seat);
        Some(BotJob {
            seat,
            game_no: self.games,
            ply: self.game.ply(),
            bot,
            view: self.game.view(Some(seat)),
        })
    }

    /// Plays a bot's worked-out move, if the game is still where it was
    /// when the bot started thinking.
    pub fn bot_done(&mut self, done: BotMove, now: Instant) {
        if self.bot_thinking == Some(done.seat) {
            self.bot_thinking = None;
        }
        let current = !self.closed
            && self.paused.is_none()
            && self.games == done.game_no
            && self.game.phase() == Phase::Play
            && self.game.ply() == done.ply
            && self.game.turn() == done.seat
            && self.bot_of(done.seat).is_some();
        if !current {
            return;
        }
        let Some((from, to)) = done.cells else {
            tracing::error!(room = %self.code, seat = ?done.seat, "bot found no move");
            return;
        };
        self.process_deadlines(now);
        if self.game.phase() != Phase::Play || self.game.ply() != done.ply {
            return;
        }
        let before = self.game.phase();
        let op = GameOp::Move {
            from: [from.0, from.1],
            to: [to.0, to.1],
        };
        match self.play_op(done.seat, op, now) {
            Ok(report) => {
                self.bot_brains[done.seat] = Some(done.bot);
                self.after_action(before, now, report);
            }
            Err(error) => {
                tracing::error!(room = %self.code, seat = ?done.seat, error = %error.message, "bot move refused");
            }
        }
        self.finish_op(now, None);
    }

    fn connection_count(&self) -> usize {
        let seats = Player::BOTH
            .iter()
            .filter(|p| self.seats[**p].as_ref().is_some_and(|m| m.conn.is_some()))
            .count();
        seats + self.spectators.iter().filter(|m| m.conn.is_some()).count()
    }

    /// Recomputes who, if anyone, is running out the abandon clock.
    fn refresh_abandon(&mut self, now: Instant) {
        let present =
            |seat: &Option<Member>| seat.as_ref().map(|m| m.conn.is_some() || m.bot.is_some());
        let target = if self.game.phase() == Phase::Play {
            match (present(&self.seats.south), present(&self.seats.north)) {
                (Some(false), Some(true)) => Some(Player::South),
                (Some(true), Some(false)) => Some(Player::North),
                _ => None,
            }
        } else {
            None
        };
        self.abandon = match (self.abandon, target) {
            (Some((current, at)), Some(wanted)) if current == wanted => Some((current, at)),
            (_, Some(wanted)) => Some((wanted, self.clock(now) + self.cfg.abandon_after)),
            (_, None) => None,
        };
    }

    /// Housekeeping after any state change: abandon clock, emptiness, and a
    /// `room` frame when the public facts changed.
    fn finish_op(&mut self, now: Instant, skip_conn: Option<u64>) {
        self.bot_setup(now);
        let mut skip = skip_conn;
        // Sending can drop a slow connection, which changes the facts again.
        for _ in 0..4 {
            self.refresh_abandon(now);
            if self.connection_count() > 0 {
                self.empty_since = None;
            } else if self.empty_since.is_none() {
                self.empty_since = Some(self.clock(now));
            }
            let summary = self.summary(now);
            let key = summary.key();
            if self.last_key.as_ref() == Some(&key) {
                break;
            }
            self.last_key = Some(key);
            let frame: Arc<str> = ServerMessage::Room { room: &summary }.to_json().into();
            for (_, member) in members(&mut self.seats, &mut self.spectators) {
                let skipped =
                    skip.is_some_and(|id| member.conn.as_ref().is_some_and(|c| c.id == id));
                if skipped {
                    continue;
                }
                deliver(member, &frame, now);
            }
            skip = None;
        }
    }

    fn send_welcome(&mut self, who: Who, now: Instant) {
        let local_ref = self
            .local_ref()
            .filter(|_| self.replay_readers()(who))
            .map(str::to_string);
        let summary = self.summary(now);
        let view = view_for(&self.game, who);
        let record = record_if_over(&self.game);
        let history = self
            .game
            .record()
            .and_then(|record| record.move_reports().ok())
            .unwrap_or_default();
        let frame: Arc<str> = ServerMessage::Welcome {
            role: who.role(),
            room: &summary,
            view: &view,
            history: &history,
            deadline: self.deadline(now),
            local_ref: record.as_ref().and(local_ref.as_deref()),
            record: record.as_ref(),
        }
        .to_json()
        .into();
        if let Some(member) = self.member_mut(who) {
            deliver(member, &frame, now);
        }
    }

    /// Who the server will show this game's replay to, by the rule of
    /// `AppState::replay`: once a human seat holds an account, only the seats
    /// that do. Nobody else is given its id, which would lead them nowhere.
    fn replay_readers(&self) -> impl Fn(Who) -> bool + use<> {
        let holds = |p: Player| {
            self.seats[p]
                .as_ref()
                .is_some_and(|m| m.account.is_some() && m.bot.is_none())
        };
        let (south, north) = (holds(Player::South), holds(Player::North));
        move |who| match who {
            _ if !south && !north => true,
            Who::Seat(Player::South) => south,
            Who::Seat(Player::North) => north,
            Who::Spectator(_) => false,
        }
    }

    /// One `view` frame per connection, each built from that connection's own
    /// redacted view, then `game_over` when the game just ended.
    fn broadcast_state(&mut self, now: Instant, report: Option<AnyReport>, ended: bool) {
        let deadline = self.deadline(now);
        let game_no = self.games;
        let record = if ended {
            record_if_over(&self.game)
        } else {
            None
        };
        let result = self.game.result();
        let local_ref = self.persist.as_ref().map(|p| p.local_ref.clone());
        let may_read = self.replay_readers();
        let game = &self.game;
        for (who, member) in members(&mut self.seats, &mut self.spectators) {
            if member.conn.is_none() {
                continue;
            }
            let view = view_for(game, who);
            let frame: Arc<str> = ServerMessage::View {
                game: game_no,
                view: &view,
                report: report.as_ref(),
                deadline,
            }
            .to_json()
            .into();
            deliver(member, &frame, now);
            if let (Some(record), Some(result)) = (&record, &result) {
                let over: Arc<str> = ServerMessage::GameOver {
                    game: game_no,
                    view: &view,
                    record,
                    result,
                    local_ref: local_ref.as_deref().filter(|_| may_read(who)),
                }
                .to_json()
                .into();
                deliver(member, &over, now);
            }
        }
    }
}

fn millis_until(at: Instant, now: Instant) -> u64 {
    u64::try_from(at.saturating_duration_since(now).as_millis()).unwrap_or(u64::MAX)
}

/// How a finished game is reported: a seat outcome for a player who resigned
/// or forfeited, and both placements. Accounts refuses a "finished" outcome in
/// two-player pools, and a refused outcome holds back the result behind it.
fn standings(
    result: &GameResult,
    forfeit: &OutcomeKind,
    at: i64,
) -> (Vec<SeatOutcome>, Vec<Placement>) {
    let loser = result.winner.map(Player::opponent);
    let kind = match result.reason {
        EndReason::Resigned => Some(OutcomeKind::Resign),
        EndReason::Timeout => Some(forfeit.clone()),
        EndReason::HeadquartersEntered
        | EndReason::NoPieces
        | EndReason::NoMoves
        | EndReason::IdleLimit
        | EndReason::MutualAnnihilation
        | EndReason::FlagCaptured => None,
    };
    let outcomes = loser
        .zip(kind)
        .map(|(player, kind)| SeatOutcome {
            seat: seat_number(player),
            kind,
            place: None,
            at,
        })
        .into_iter()
        .collect();
    let placements = Player::BOTH
        .map(|player| Placement {
            seat: seat_number(player),
            place: if loser == Some(player) { 2 } else { 1 },
        })
        .into();
    (outcomes, placements)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::Duration;

    type Rx = mpsc::Receiver<Outgoing>;

    fn ds() -> AnyRules {
        AnyRules::Ds(field_tactics_core::RuleSet::default())
    }

    fn stratego() -> AnyRules {
        AnyRules::Stratego(field_tactics_core::stratego::RuleSet::default())
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn connection(id: u64, capacity: usize) -> (Conn, Rx) {
        let (tx, rx) = mpsc::channel(capacity);
        (Conn { id, tx }, rx)
    }

    /// Everything queued so far, as JSON; closes become `{"type":"@close","code":..}`.
    fn drain(rx: &mut Rx) -> Vec<Value> {
        let mut frames = Vec::new();
        while let Ok(out) = rx.try_recv() {
            frames.push(match out {
                Outgoing::Text(text) => serde_json::from_str(&text).expect("frames are JSON"),
                Outgoing::Close { code, .. } => json!({ "type": "@close", "code": code }),
            });
        }
        frames
    }

    fn types(frames: &[Value]) -> Vec<&str> {
        frames
            .iter()
            .map(|f| f["type"].as_str().unwrap_or("?"))
            .collect()
    }

    fn setup(action: SetupAction) -> ClientMessage {
        ClientMessage::Setup {
            action,
            kind: None,
            row: None,
            col: None,
        }
    }

    struct Fixture {
        room: Room,
        south_token: String,
        south_rx: Rx,
        north_rx: Rx,
        t0: Instant,
    }

    /// Two players seated and connected, both still in setup.
    fn fixture_with(cfg: Config, timer: Option<u32>) -> Fixture {
        fixture_for(ds(), cfg, timer)
    }

    fn fixture_for(rules: AnyRules, cfg: Config, timer: Option<u32>) -> Fixture {
        let t0 = Instant::now();
        let mut room = Room::new("ABCDE".to_string(), Arc::new(cfg), rules, timer, t0, None);
        let south_token = room.seat_creator(Player::South, "Sam", t0);
        let (seat, north_token) = room.join("Nora", t0).expect("second seat is free");
        assert_eq!(seat, Player::North);
        let (south_conn, south_rx) = connection(1, 64);
        let (north_conn, north_rx) = connection(2, 64);
        assert_eq!(
            room.attach(&south_token, south_conn, t0),
            Some(Who::Seat(Player::South))
        );
        assert_eq!(
            room.attach(&north_token, north_conn, t0),
            Some(Who::Seat(Player::North))
        );
        Fixture {
            room,
            south_token,
            south_rx,
            north_rx,
            t0,
        }
    }

    fn fixture(timer: Option<u32>) -> Fixture {
        fixture_with(Config::default(), timer)
    }

    impl Fixture {
        fn start_play(&mut self) {
            for seat in Player::BOTH {
                let who = Who::Seat(seat);
                self.room
                    .handle(who, setup(SetupAction::RandomFill), self.t0)
                    .unwrap();
                self.room
                    .handle(who, setup(SetupAction::Ready), self.t0)
                    .unwrap();
            }
            assert_eq!(self.room.phase(), RoomPhase::Play);
            drain(&mut self.south_rx);
            drain(&mut self.north_rx);
        }

        fn resign(&mut self, seat: Player) {
            self.room
                .handle(Who::Seat(seat), ClientMessage::Resign, self.t0)
                .unwrap();
        }
    }

    #[test]
    fn a_reconnect_gets_the_move_history_and_the_hint_setting() {
        let mut f = fixture(None);
        f.room.enable_hints();
        f.start_play();
        for _ in 0..2 {
            let turn = f.room.game.turn();
            let (from, to) = f.room.game.view(Some(turn)).legal_cells()[0];
            let cell = |(row, col): (u8, u8)| RawCell {
                row: row.into(),
                col: col.into(),
            };
            f.room
                .handle(
                    Who::Seat(turn),
                    ClientMessage::Move {
                        from: cell(from),
                        to: cell(to),
                    },
                    f.t0,
                )
                .unwrap();
        }
        let (conn, mut rx) = connection(3, 64);
        f.room.attach(&f.south_token, conn, f.t0).unwrap();
        let frames = drain(&mut rx);
        let welcome = &frames[0];
        assert_eq!(welcome["type"], "welcome");
        assert_eq!(welcome["room"]["hints"], true);
        let history = welcome["history"].as_array().unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[1], welcome["view"]["last_move"]);
        assert!(!welcome["history"].to_string().contains("kind"));
        assert!(f.room.game_config().hints);
    }

    #[test]
    fn welcome_comes_first_and_the_other_side_hears_about_it() {
        let t0 = Instant::now();
        let mut room = Room::new(
            "ABCDE".to_string(),
            Arc::new(Config::default()),
            ds(),
            None,
            t0,
            None,
        );
        let south_token = room.seat_creator(Player::South, "Sam", t0);
        let (south_conn, mut south_rx) = connection(1, 64);
        room.attach(&south_token, south_conn, t0).unwrap();
        let frames = drain(&mut south_rx);
        assert_eq!(types(&frames), ["welcome"]);
        assert_eq!(frames[0]["role"], "south");
        assert_eq!(frames[0]["room"]["phase"], "waiting");

        let (_, north_token) = room.join("Nora", t0).unwrap();
        let (north_conn, mut north_rx) = connection(2, 64);
        room.attach(&north_token, north_conn, t0).unwrap();
        assert_eq!(types(&drain(&mut north_rx)), ["welcome"]);
        let frames = drain(&mut south_rx);
        let last = frames.last().unwrap();
        assert_eq!(last["type"], "room");
        assert_eq!(last["room"]["connected"]["north"], true);
    }

    #[test]
    fn unchanged_facts_send_no_room_frame() {
        let mut f = fixture(None);
        drain(&mut f.south_rx);
        drain(&mut f.north_rx);
        for step in 1..5 {
            assert!(!f.room.tick(f.t0 + secs(step)));
        }
        assert!(drain(&mut f.south_rx).is_empty());
        assert!(drain(&mut f.north_rx).is_empty());
    }

    #[test]
    fn game_over_follows_the_final_view() {
        let mut f = fixture(None);
        f.start_play();
        f.resign(Player::South);
        let south = drain(&mut f.south_rx);
        assert_eq!(types(&south), ["view", "game_over", "room"]);
        assert_eq!(south[1]["result"]["winner"], "north");
        assert!(south[1]["record"]["layouts"].is_object());
    }

    #[test]
    fn mid_game_view_hides_the_opponent() {
        let mut f = fixture(None);
        for seat in Player::BOTH {
            let who = Who::Seat(seat);
            f.room
                .handle(who, setup(SetupAction::RandomFill), f.t0)
                .unwrap();
        }
        f.room
            .handle(Who::Seat(Player::South), setup(SetupAction::Ready), f.t0)
            .unwrap();
        let north = drain(&mut f.north_rx);
        let view = north.iter().rfind(|f| f["type"] == "view").unwrap();
        // North sees that South is ready, but nothing of South's layout.
        assert_eq!(view["view"]["setup"]["ready"]["south"], true);
        let text = view.to_string();
        assert!(!text.contains("\"record\""));
        for piece in view["view"]["pieces"].as_array().unwrap() {
            if piece["owner"] == "south" {
                assert!(piece["kind"].is_null(), "{piece}");
            }
        }
    }

    #[test]
    fn turn_timer_forfeits_the_player_on_turn() {
        let mut f = fixture(Some(30));
        f.start_play();
        let loser = f.room.game.turn();
        assert!(!f.room.tick(f.t0 + secs(29)));
        assert_eq!(f.room.game.phase(), Phase::Play);
        f.room.tick(f.t0 + secs(31));
        assert_eq!(f.room.game.phase(), Phase::Over);
        let result = f.room.game.result().unwrap();
        assert_eq!(result.winner, Some(loser.opponent()));
        assert_eq!(serde_json::to_value(result.reason).unwrap(), "timeout");
        let frames = drain(&mut f.north_rx);
        assert!(types(&frames).contains(&"game_over"));
    }

    #[test]
    fn late_move_loses_to_the_expired_timer() {
        let mut f = fixture(Some(30));
        f.start_play();
        let mover = f.room.game.turn();
        let mv = ClientMessage::Move {
            from: RawCell { row: 0, col: 0 },
            to: RawCell { row: 1, col: 0 },
        };
        let error = f.room.handle(Who::Seat(mover), mv, f.t0 + secs(45));
        assert_eq!(error.unwrap_err().code, "wrong_phase");
        assert_eq!(f.room.game.phase(), Phase::Over);
    }

    #[test]
    fn timer_restarts_every_turn_and_is_reported() {
        let mut f = fixture(Some(30));
        f.start_play();
        let mover = f.room.game.turn();
        let legal = f.room.game.view(Some(mover)).legal_cells();
        let ((from_row, from_col), (to_row, to_col)) =
            *legal.first().expect("a fresh game has moves");
        let message = ClientMessage::Move {
            from: RawCell {
                row: i64::from(from_row),
                col: i64::from(from_col),
            },
            to: RawCell {
                row: i64::from(to_row),
                col: i64::from(to_col),
            },
        };
        let at = f.t0 + secs(20);
        f.room.handle(Who::Seat(mover), message, at).unwrap();
        let frames = drain(&mut f.north_rx);
        let view = frames.iter().find(|f| f["type"] == "view").unwrap();
        assert_eq!(view["deadline"]["player"], json!(mover.opponent()));
        assert_eq!(view["deadline"]["remaining_ms"], 30_000);
        // The old deadline (t0 + 30s) no longer applies.
        f.room.tick(f.t0 + secs(35));
        assert_eq!(f.room.game.phase(), Phase::Play);
        f.room.tick(at + secs(31));
        assert_eq!(f.room.game.phase(), Phase::Over);
    }

    #[test]
    fn an_absent_player_forfeits_after_the_abandon_window() {
        let mut f = fixture(None);
        f.start_play();
        f.room.detach(Who::Seat(Player::South), 1, f.t0 + secs(10));
        let room_frames = drain(&mut f.north_rx);
        assert_eq!(
            room_frames.last().unwrap()["room"]["abandon"]["player"],
            "south"
        );
        f.room.tick(f.t0 + secs(10 + 299));
        assert_eq!(f.room.game.phase(), Phase::Play);
        f.room.tick(f.t0 + secs(10 + 301));
        let result = f.room.game.result().unwrap();
        assert_eq!(result.winner, Some(Player::North));
    }

    #[test]
    fn a_pause_stops_the_turn_and_abandon_clocks_and_credits_them_back() {
        let mut f = fixture(Some(30));
        f.start_play();
        f.room.detach(Who::Seat(Player::South), 1, f.t0 + secs(5));
        drain(&mut f.north_rx);
        f.room.sync_pause(Some(f.t0 + secs(400)), f.t0 + secs(10));
        assert!(types(&drain(&mut f.north_rx)).contains(&"paused"));

        // Both clocks would have run out many times over.
        f.room.tick(f.t0 + secs(390));
        assert_eq!(f.room.game.phase(), Phase::Play);
        let error = f
            .room
            .handle(
                Who::Seat(Player::North),
                ClientMessage::Resign,
                f.t0 + secs(390),
            )
            .unwrap_err();
        assert_eq!(error.code, "paused");
        assert!(error.retry_after_ms.is_some());
        assert_eq!(f.room.game.phase(), Phase::Play);
        let joined = f.room.join("Late", f.t0 + secs(390));
        assert!(matches!(joined, Err(Refusal::Paused)));

        // 380 s of pause is credited: the turn timer had 20 s left.
        f.room.sync_pause(None, f.t0 + secs(390));
        let frames = drain(&mut f.north_rx);
        let view = frames.iter().find(|f| f["type"] == "view").unwrap();
        assert_eq!(view["deadline"]["remaining_ms"], 20_000);
        f.room.tick(f.t0 + secs(409));
        assert_eq!(f.room.game.phase(), Phase::Play);
        f.room.tick(f.t0 + secs(411));
        assert_eq!(f.room.game.phase(), Phase::Over);
    }

    #[test]
    fn coming_back_in_time_cancels_the_abandon_clock() {
        let mut f = fixture(None);
        f.start_play();
        f.room.detach(Who::Seat(Player::South), 1, f.t0 + secs(10));
        let (conn, _rx) = connection(9, 64);
        f.room
            .attach(&f.south_token, conn, f.t0 + secs(100))
            .unwrap();
        f.room.tick(f.t0 + secs(1000));
        assert_eq!(f.room.game.phase(), Phase::Play);
        assert!(f.room.summary(f.t0 + secs(1000)).abandon.is_none());
    }

    #[test]
    fn nobody_forfeits_when_both_are_gone() {
        let mut f = fixture(None);
        f.start_play();
        f.room.detach(Who::Seat(Player::South), 1, f.t0 + secs(5));
        f.room.detach(Who::Seat(Player::North), 2, f.t0 + secs(6));
        f.room.tick(f.t0 + secs(500));
        assert_eq!(f.room.game.phase(), Phase::Play);
        assert!(f.room.summary(f.t0 + secs(500)).abandon.is_none());
    }

    #[test]
    fn a_new_connection_replaces_the_old_one() {
        let mut f = fixture(None);
        drain(&mut f.south_rx);
        let (conn, mut new_rx) = connection(7, 64);
        f.room.attach(&f.south_token, conn, f.t0).unwrap();
        assert_eq!(
            drain(&mut f.south_rx),
            [json!({"type": "@close", "code": 4409})]
        );
        assert_eq!(types(&drain(&mut new_rx)), ["welcome"]);
        // The old socket noticing it is gone must not unseat the new one.
        f.room.detach(Who::Seat(Player::South), 1, f.t0);
        assert!(f.room.summary(f.t0).connected.south);
        f.room.detach(Who::Seat(Player::South), 7, f.t0);
        assert!(!f.room.summary(f.t0).connected.south);
    }

    #[test]
    fn a_slow_consumer_is_dropped_but_keeps_its_seat() {
        let t0 = Instant::now();
        let mut room = Room::new(
            "ABCDE".to_string(),
            Arc::new(Config::default()),
            ds(),
            None,
            t0,
            None,
        );
        let south_token = room.seat_creator(Player::South, "Sam", t0);
        let (conn, mut rx) = connection(1, 1);
        room.attach(&south_token, conn, t0).unwrap();
        let (_, north_token) = room.join("Nora", t0).unwrap();
        let (north_conn, _north_rx) = connection(2, 64);
        // The welcome filled South's queue, so this `room` frame cannot be delivered.
        room.attach(&north_token, north_conn, t0).unwrap();
        assert!(!room.summary(t0).connected.south);
        assert_eq!(types(&drain(&mut rx)), ["welcome"]);
        assert!(matches!(
            rx.try_recv(),
            Err(mpsc::error::TryRecvError::Disconnected)
        ));
        let (again, _rx) = connection(3, 64);
        assert!(room.attach(&south_token, again, t0).is_some());
    }

    #[test]
    fn spectators_cannot_act_and_are_forgotten_after_the_grace_period() {
        let mut f = fixture(None);
        let token = f.room.spectate("  Watcher\u{7}  ", f.t0).unwrap();
        let (conn, mut rx) = connection(5, 64);
        let who = f.room.attach(&token, conn, f.t0).unwrap();
        assert!(matches!(who, Who::Spectator(_)));
        let frames = drain(&mut rx);
        assert_eq!(frames[0]["role"], "spectator");
        assert!(frames[0]["view"]["setup"]["yours"].is_null());
        assert_eq!(f.room.summary(f.t0).spectators, 1);

        let error = f.room.handle(who, setup(SetupAction::Ready), f.t0);
        assert_eq!(error.unwrap_err().code, "not_a_player");
        let error = f.room.handle(who, ClientMessage::Resign, f.t0);
        assert_eq!(error.unwrap_err().code, "not_a_player");
        let error = f
            .room
            .handle(who, ClientMessage::Rematch { vote: None }, f.t0);
        assert_eq!(error.unwrap_err().code, "not_a_player");

        f.room.detach(who, 5, f.t0 + secs(1));
        assert_eq!(f.room.summary(f.t0).spectators, 0);
        f.room.tick(f.t0 + secs(60));
        let (back, _rx) = connection(6, 64);
        assert!(f.room.attach(&token, back, f.t0 + secs(61)).is_some());
        f.room.detach(who, 6, f.t0 + secs(62));
        f.room.tick(f.t0 + secs(62 + 121));
        let (late, _rx) = connection(8, 64);
        assert!(f.room.attach(&token, late, f.t0 + secs(300)).is_none());
    }

    #[test]
    fn spectator_cap_is_enforced() {
        let cfg = Config {
            max_spectators: 2,
            ..Config::default()
        };
        let mut f = fixture_with(cfg, None);
        assert!(f.room.spectate("a", f.t0).is_ok());
        assert!(f.room.spectate("b", f.t0).is_ok());
        assert_eq!(f.room.spectate("c", f.t0), Err(Refusal::SpectatorsFull));
    }

    #[test]
    fn a_third_player_is_refused() {
        let mut f = fixture(None);
        assert_eq!(f.room.join("Late", f.t0), Err(Refusal::RoomFull));
    }

    #[test]
    fn rematch_needs_both_players_and_starts_a_fresh_game() {
        let mut f = fixture(None);
        f.start_play();
        let early = f.room.handle(
            Who::Seat(Player::South),
            ClientMessage::Rematch { vote: Some(true) },
            f.t0,
        );
        assert_eq!(early.unwrap_err().code, "wrong_phase");

        f.resign(Player::South);
        drain(&mut f.south_rx);
        drain(&mut f.north_rx);
        f.room
            .handle(
                Who::Seat(Player::North),
                ClientMessage::Rematch { vote: None },
                f.t0,
            )
            .unwrap();
        let summary = f.room.summary(f.t0);
        assert!(summary.rematch.north && !summary.rematch.south);
        assert_eq!(f.room.game.phase(), Phase::Over);
        let seen = drain(&mut f.south_rx);
        assert_eq!(types(&seen), ["room"]);

        f.room
            .handle(
                Who::Seat(Player::South),
                ClientMessage::Rematch { vote: Some(true) },
                f.t0,
            )
            .unwrap();
        assert_eq!(f.room.game.phase(), Phase::Setup);
        assert_eq!(f.room.games, 2);
        let summary = f.room.summary(f.t0);
        assert!(!summary.rematch.north && !summary.rematch.south);
        let frames = drain(&mut f.north_rx);
        let view = frames.iter().find(|f| f["type"] == "view").unwrap();
        assert_eq!(view["game"], 2);
        assert_eq!(view["view"]["phase"], "setup");
    }

    #[test]
    fn a_vote_can_be_withdrawn() {
        let mut f = fixture(None);
        f.start_play();
        f.resign(Player::North);
        let who = Who::Seat(Player::South);
        f.room
            .handle(who, ClientMessage::Rematch { vote: Some(true) }, f.t0)
            .unwrap();
        f.room
            .handle(who, ClientMessage::Rematch { vote: Some(false) }, f.t0)
            .unwrap();
        assert!(!f.room.summary(f.t0).rematch.south);
    }

    #[test]
    fn rooms_expire_when_unclaimed_idle_or_empty() {
        let t0 = Instant::now();
        let cfg = Arc::new(Config::default());
        let new_room = || Room::new("ABCDE".into(), cfg.clone(), ds(), None, t0, None);

        // Never connected to.
        let mut room = new_room();
        room.seat_creator(Player::South, "Sam", t0);
        assert!(!room.tick(t0 + secs(100)));
        assert!(room.tick(t0 + secs(121)));

        // Connected, then silent for too long (still connected: idle).
        let mut room = new_room();
        let token = room.seat_creator(Player::South, "Sam", t0);
        let (conn, mut rx) = connection(1, 64);
        room.attach(&token, conn, t0).unwrap();
        assert!(!room.tick(t0 + secs(1700)));
        assert!(room.tick(t0 + secs(1801)));
        let frames = drain(&mut rx);
        assert!(frames.iter().any(|f| f["code"] == "room_expired"));
        assert_eq!(frames.last().unwrap()["code"], 4404);

        // Everyone left.
        let mut room = new_room();
        let token = room.seat_creator(Player::South, "Sam", t0);
        let (conn, _rx) = connection(1, 64);
        room.attach(&token, conn, t0).unwrap();
        room.detach(Who::Seat(Player::South), 1, t0 + secs(10));
        assert!(!room.tick(t0 + secs(500)));
        assert!(room.tick(t0 + secs(611)));
        assert!(room.is_closed());
        assert_eq!(room.join("x", t0), Err(Refusal::Gone));
    }

    #[test]
    fn closing_the_room_closes_every_socket() {
        let mut f = fixture(None);
        drain(&mut f.south_rx);
        drain(&mut f.north_rx);
        f.room.close_all(None, 1001, "server shutting down");
        assert_eq!(
            drain(&mut f.south_rx),
            [json!({"type": "@close", "code": 1001})]
        );
        assert_eq!(
            drain(&mut f.north_rx),
            [json!({"type": "@close", "code": 1001})]
        );
        let error = f
            .room
            .handle(Who::Seat(Player::South), ClientMessage::Ping, f.t0);
        assert_eq!(error.unwrap_err().code, "room_expired");
    }

    #[test]
    fn bad_input_is_reported_not_trusted() {
        let mut f = fixture(None);
        let who = Who::Seat(Player::South);
        let off_board = ClientMessage::Setup {
            action: SetupAction::Remove,
            kind: None,
            row: Some(-1),
            col: Some(99),
        };
        assert_eq!(
            f.room.handle(who, off_board, f.t0).unwrap_err().code,
            "bad_input"
        );
        let missing = ClientMessage::Setup {
            action: SetupAction::Place,
            kind: None,
            row: Some(4),
            col: Some(0),
        };
        assert_eq!(
            f.room.handle(who, missing, f.t0).unwrap_err().code,
            "bad_input"
        );
        let early_move = ClientMessage::Move {
            from: RawCell { row: 4, col: 0 },
            to: RawCell { row: 3, col: 0 },
        };
        assert_eq!(
            f.room.handle(who, early_move, f.t0).unwrap_err().code,
            "wrong_phase"
        );
    }

    fn place(kind: &str, row: i64, col: i64) -> ClientMessage {
        ClientMessage::Setup {
            action: SetupAction::Place,
            kind: Some(kind.to_string()),
            row: Some(row),
            col: Some(col),
        }
    }

    #[test]
    fn a_piece_name_from_the_other_game_is_bad_input() {
        let who = Who::Seat(Player::South);
        let mut ds_room = fixture(None);
        for kind in ["st_scout", "dragon", ""] {
            let error = ds_room.room.handle(who, place(kind, 5, 0), ds_room.t0);
            assert_eq!(error.unwrap_err().code, "bad_input", "{kind}");
        }
        let mut st_room = fixture_for(stratego(), Config::default(), None);
        for kind in ["flag", "mine", "dragon"] {
            let error = st_room.room.handle(who, place(kind, 6, 0), st_room.t0);
            assert_eq!(error.unwrap_err().code, "bad_input", "{kind}");
        }
        // Off the 10x10 board (and a number that is not even a byte).
        for (row, col) in [(10, 0), (6, 10), (-1, 0), (6, 100_000)] {
            let error = st_room
                .room
                .handle(who, place("st_scout", row, col), st_room.t0);
            assert_eq!(error.unwrap_err().code, "bad_input", "{row},{col}");
        }
        // A real piece on a real cell is fine.
        st_room
            .room
            .handle(who, place("st_scout", 6, 0), st_room.t0)
            .unwrap();
    }

    #[test]
    fn a_stratego_room_reports_its_variant_and_keeps_it_across_a_rematch() {
        let mut f = fixture_for(stratego(), Config::default(), None);
        let summary = f.room.summary(f.t0);
        assert_eq!(summary.variant, field_tactics_core::Variant::Stratego);
        let json = serde_json::to_value(&summary).unwrap();
        assert_eq!(json["variant"], "stratego");
        assert!(json["rules"]["idle_plies_draw"].is_null());

        f.start_play();
        f.resign(Player::South);
        drain(&mut f.south_rx);
        drain(&mut f.north_rx);
        for seat in Player::BOTH {
            f.room
                .handle(
                    Who::Seat(seat),
                    ClientMessage::Rematch { vote: Some(true) },
                    f.t0,
                )
                .unwrap();
        }
        let frames = drain(&mut f.south_rx);
        let view = frames.iter().find(|f| f["type"] == "view").unwrap();
        assert_eq!(view["game"], 2);
        assert_eq!(view["view"]["variant"], "stratego");
        assert_eq!(view["view"]["phase"], "setup");
        assert_eq!(
            f.room.summary(f.t0).variant,
            field_tactics_core::Variant::Stratego
        );
    }

    /// A room with a bot in both seats: not something players can make, but
    /// it drives the bot loop with nobody else involved.
    fn bot_room(rules: AnyRules, seed: u64, t0: Instant) -> Room {
        let mut room = Room::new(
            "BOTTY".to_string(),
            Arc::new(Config::default()),
            rules,
            None,
            t0,
            None,
        );
        room.seed = seed;
        room.game = new_game(rules, seed);
        for seat in Player::BOTH {
            let bot = BotSeat {
                difficulty: Difficulty::Sergeant,
                account: None,
            };
            room.seat_bot(seat, &bot, t0);
        }
        // Bots set up as soon as an operation finishes.
        room.tick(t0);
        assert_eq!(room.game.phase(), Phase::Play);
        room
    }

    /// Plays the game out, or `limit` moves of it. With `rebuild`
    /// every move comes from a bot rebuilt from the game record, as after a
    /// restart.
    fn bot_moves(room: &mut Room, rebuild: bool, limit: usize, t0: Instant) -> Vec<[u8; 4]> {
        let mut moves = Vec::new();
        while room.game.phase() == Phase::Play && moves.len() < limit {
            if rebuild {
                room.bot_brains = PerPlayer {
                    south: None,
                    north: None,
                };
            }
            let job = room.bot_job().expect("a bot is on turn");
            assert!(room.bot_job().is_none(), "one bot thinks at a time");
            let done = job.run();
            let ((a, b), (c, d)) = done.cells.expect("the bot found a move");
            moves.push([a, b, c, d]);
            room.bot_done(done, t0);
        }
        moves
    }

    #[test]
    fn bots_play_whole_games_and_a_rebuilt_bot_plays_the_same_moves() {
        for rules in [ds(), stratego()] {
            let t0 = Instant::now();
            let mut room = bot_room(rules, 42, t0);
            let moves = bot_moves(&mut room, false, 20_000, t0);
            // The game ended and both bots voted for a rematch.
            assert_eq!(
                room.game.phase(),
                Phase::Over,
                "{rules:?} after {} moves",
                moves.len()
            );
            assert!(room.rematch.south && room.rematch.north);

            let mut rebuilt = bot_room(rules, 42, t0);
            let prefix = bot_moves(&mut rebuilt, true, 60, t0);
            assert_eq!(prefix[..], moves[..prefix.len()], "{rules:?}");
        }
    }

    #[test]
    fn history_outcomes_cover_wins_draws_and_forfeits() {
        use field_tactics_core::GameResult;
        let r = |winner, reason| Some(GameResult { winner, reason });
        let flag = r(Some(Player::South), EndReason::FlagCaptured);
        assert_eq!(
            history_outcome(flag, Player::South),
            (SeatResult::Win, Some(1), SeatEnd::Completed)
        );
        assert_eq!(
            history_outcome(flag, Player::North),
            (SeatResult::Loss, Some(2), SeatEnd::Completed)
        );
        let resign = r(Some(Player::North), EndReason::Resigned);
        assert_eq!(history_outcome(resign, Player::South).2, SeatEnd::Forfeit);
        assert_eq!(
            history_outcome(resign, Player::North),
            (SeatResult::Win, Some(1), SeatEnd::OpponentForfeit)
        );
        let timeout = r(Some(Player::South), EndReason::Timeout);
        assert_eq!(history_outcome(timeout, Player::North).2, SeatEnd::Forfeit);
        let draw = r(None, EndReason::IdleLimit);
        for p in Player::BOTH {
            assert_eq!(
                history_outcome(draw, p),
                (SeatResult::Draw, Some(1), SeatEnd::Completed)
            );
        }
        let both = r(None, EndReason::MutualAnnihilation);
        for p in Player::BOTH {
            assert_eq!(
                history_outcome(both, p),
                (SeatResult::Loss, Some(1), SeatEnd::Completed)
            );
            assert_eq!(
                history_outcome(None, p),
                (SeatResult::None, None, SeatEnd::Abandoned)
            );
        }
    }

    #[test]
    fn a_stale_bot_move_is_dropped() {
        let t0 = Instant::now();
        let mut room = bot_room(ds(), 7, t0);
        let job = room.bot_job().unwrap();
        let ply = room.game.ply();
        room.sync_pause(Some(t0 + secs(60)), t0);
        room.bot_done(job.run(), t0);
        assert_eq!(room.game.ply(), ply, "no move while paused");
        room.sync_pause(None, t0);
        // The dropped move freed the bot to think again.
        let job = room.bot_job().unwrap();
        room.bot_done(job.run(), t0);
        assert_eq!(room.game.ply(), ply + 1);
    }

    #[test]
    fn only_resignations_and_forfeits_are_seat_outcomes() {
        use EndReason::*;
        let (south, north) = (Some(Player::South), Some(Player::North));
        for (reason, winners, kind) in [
            (HeadquartersEntered, vec![south, north], None),
            (NoPieces, vec![south, north], None),
            (NoMoves, vec![south, north, None], None),
            (FlagCaptured, vec![south, north], None),
            (IdleLimit, vec![None], None),
            (MutualAnnihilation, vec![None], None),
            (Resigned, vec![south, north], Some(OutcomeKind::Resign)),
            (Timeout, vec![south, north], Some(OutcomeKind::Disconnect)),
        ] {
            for winner in winners {
                let (outcomes, placements) =
                    standings(&GameResult { winner, reason }, &OutcomeKind::Disconnect, 7);
                let place = |player| {
                    let seat = seat_number(player);
                    placements.iter().find(|p| p.seat == seat).unwrap().place
                };
                assert_eq!(placements.len(), 2);
                for player in Player::BOTH {
                    let lost = winner == Some(player.opponent());
                    assert_eq!(place(player), if lost { 2 } else { 1 }, "{reason:?}");
                }
                let expected = kind.clone().map(|kind| SeatOutcome {
                    seat: seat_number(winner.unwrap().opponent()),
                    kind,
                    place: None,
                    at: 7,
                });
                assert_eq!(outcomes, Vec::from_iter(expected), "{reason:?}");
            }
        }
    }
}
