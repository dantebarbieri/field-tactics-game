//! Browser-played games: a game against the computer runs entirely in the
//! browser, which submits it here once it has ended (`POST
//! /api/history/local`). The game is replayed with this server's engine,
//! checking every action, then stored like a finished server game and
//! reported to accounts as history.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};

use axum::Json;
use axum::body::Bytes;
use axum::extract::State;
use axum::extract::rejection::BytesRejection;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use field_tactics_core::{AnyGame, AnyRecord, Difficulty, PerPlayer, Phase, Player, Variant};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::http::ApiError;
use crate::room::{HistoryInput, HistorySeatInput, build_history_report, casual_pool};
use crate::state::AppState;
use crate::store::{
    self, GameConfig, GameOp, GameRow, LocalGame, LocalStored, LoggedAction, Matching, StoredSeat,
};
use crate::{bots, replay};

/// The largest submission accepted.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
/// Submissions allowed per account per hour.
pub const RATE_PER_HOUR: usize = 120;
/// The schema of a submission.
pub const SCHEMA: u32 = 1;
/// The namespace of `local_ref` (UUIDv5).
pub const NAMESPACE: Uuid = Uuid::from_u128(0x9d3b5c1e_2f4a_4b8e_9a61_6c0d7e2f4a10);
/// The accounts game id the reference is derived from.
pub const GAME_ID: &str = "stratego";
/// The longest a game may have lasted for its claimed start to be believed.
const MAX_AGE_SECS: i64 = 7 * 24 * 3600;
/// The room code shown in the replay of a browser-played game.
const ROOM_CODE: &str = "LOCAL";

/// A browser-played game as submitted.
#[derive(Debug, Deserialize)]
pub struct Submission {
    pub schema: u32,
    pub client_game_id: String,
    pub rules_rev: u32,
    #[serde(default)]
    pub engine_build: String,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub ended_at: Option<String>,
    pub human_seat: u16,
    pub record: Value,
}

/// This game's `record`: the engine's game record and the computer's
/// difficulty.
#[derive(Debug, Deserialize)]
struct LocalRecord {
    difficulty: String,
    game: Value,
}

/// The reference of a submitted game.
pub fn local_ref(account: Uuid, client_game_id: &str) -> Uuid {
    Uuid::new_v5(
        &NAMESPACE,
        format!("{GAME_ID}:{account}:{client_game_id}").as_bytes(),
    )
}

/// Per-account submission counts over the last hour.
#[derive(Debug, Default)]
pub struct RateLimit {
    seen: Mutex<HashMap<Uuid, VecDeque<i64>>>,
}

impl RateLimit {
    /// Counts one submission at `now`; false once the account is over the
    /// hourly limit.
    pub fn allow(&self, account: Uuid, now: i64) -> bool {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|_, times| times.back().is_some_and(|t| now - t < 3600));
        let times = seen.entry(account).or_default();
        while times.front().is_some_and(|t| now - t >= 3600) {
            times.pop_front();
        }
        if times.len() >= RATE_PER_HOUR {
            return false;
        }
        times.push_back(now);
        true
    }
}

/// Why a submission was refused after authentication.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejection {
    InvalidRecord(String),
    UnsupportedRules,
}

/// A game that passed verification.
pub struct Verified {
    pub variant: Variant,
    pub difficulty: Difficulty,
    pub human: Player,
    pub record: AnyRecord,
    pub game: AnyGame,
    pub actions: Vec<LoggedAction>,
}

fn invalid(why: impl Into<String>) -> Rejection {
    Rejection::InvalidRecord(why.into())
}

fn parse_record(value: Value) -> Result<AnyRecord, Rejection> {
    let variant = match value.get("variant") {
        None | Some(Value::Null) => Variant::FieldTactics,
        Some(Value::String(name)) => {
            serde_json::from_value(Value::String(name.clone())).map_err(|_| invalid("variant"))?
        }
        Some(_) => return Err(invalid("variant")),
    };
    let rules = value.get("rules").cloned();
    crate::state::parse_rules(variant, rules).map_err(|e| invalid(e.message))?;
    let bad = |e: serde_json::Error| invalid(format!("record: {e}"));
    Ok(match variant {
        Variant::FieldTactics => AnyRecord::Ds(serde_json::from_value(value).map_err(bad)?),
        Variant::Stratego => AnyRecord::Stratego(serde_json::from_value(value).map_err(bad)?),
    })
}

fn cell(value: &Value) -> Result<[u8; 2], Rejection> {
    let part = |key: &str| {
        value[key]
            .as_u64()
            .and_then(|n| u8::try_from(n).ok())
            .ok_or_else(|| invalid("move cell"))
    };
    Ok([part("row")?, part("col")?])
}

/// Replays a submission with this server's engine. Every action must be
/// legal, the game must have ended, and the only resignation allowed is the
/// human's. The computer's moves are checked for legality only.
pub fn verify(submission: &Submission) -> Result<Verified, Rejection> {
    if submission.schema != SCHEMA {
        return Err(invalid("schema"));
    }
    if submission.rules_rev != field_tactics_core::RULES_REV {
        return Err(Rejection::UnsupportedRules);
    }
    let human = match submission.human_seat {
        0 => Player::South,
        1 => Player::North,
        _ => return Err(invalid("human_seat")),
    };
    let local: LocalRecord =
        serde_json::from_value(submission.record.clone()).map_err(|e| invalid(e.to_string()))?;
    let difficulty =
        bots::parse_difficulty(&local.difficulty).ok_or_else(|| invalid("difficulty"))?;
    let record = parse_record(local.game)?;
    let variant = record.variant();
    let mut game = AnyGame::from_record_until(&record, 0).map_err(|e| invalid(e.to_string()))?;
    let record_json = serde_json::to_value(&record).map_err(|e| invalid(e.to_string()))?;
    let actions_json = record_json["actions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut actions = Vec::with_capacity(actions_json.len());
    for (idx, action) in actions_json.iter().enumerate() {
        if game.phase() != Phase::Play {
            return Err(invalid(format!("action {idx} after the game ended")));
        }
        let actor = match action["player"].as_str() {
            Some("south") => Player::South,
            Some("north") => Player::North,
            _ => return Err(invalid(format!("action {idx}: player"))),
        };
        let op = match action["type"].as_str() {
            Some("move") => GameOp::Move {
                from: cell(&action["mv"]["from"])?,
                to: cell(&action["mv"]["to"])?,
            },
            Some("resign") if actor == human => GameOp::Resign,
            _ => return Err(invalid(format!("action {idx} is not allowed"))),
        };
        op.apply(&mut game, actor)
            .map_err(|e| invalid(format!("action {idx}: {e}")))?;
        actions.push(LoggedAction {
            idx: u32::try_from(idx).map_err(|_| invalid("too many actions"))?,
            actor,
            op,
            state_hash: game.state_hash(),
        });
    }
    if game.phase() != Phase::Over || game.result().is_none() {
        return Err(invalid("the game has not ended"));
    }
    Ok(Verified {
        variant,
        difficulty,
        human,
        record,
        game,
        actions,
    })
}

fn parse_time(text: Option<&str>) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(text?)
        .ok()
        .map(|t| t.timestamp())
}

/// The trusted start and end of a game: the end is never after `received`,
/// and the start is believed only when before the end and within a week.
pub fn clamp_times(started_at: Option<&str>, ended_at: Option<&str>, received: i64) -> (i64, i64) {
    let ended = parse_time(ended_at).map_or(received, |t| t.min(received));
    let started = parse_time(started_at)
        .filter(|s| *s < ended && ended - s <= MAX_AGE_SECS)
        .unwrap_or(ended);
    (started, ended)
}

/// The outcome of a submission.
#[derive(Debug)]
pub enum Outcome {
    Stored(String),
    Duplicate(String),
    Conflict,
    Rejected(Rejection),
}

/// Verifies and stores a submission from `player` (a full account).
pub fn submit(
    state: &AppState,
    player: &game_accounts::Player,
    submission: &Submission,
    body_sha256: &str,
    received: i64,
) -> Result<Outcome, store::StoreError> {
    let store = state
        .store()
        .ok_or_else(|| store::StoreError::new("no store"))?;
    let id = local_ref(player.id, &submission.client_game_id);
    let reference = id.simple().to_string();
    match store.local_submission(&reference, body_sha256)? {
        Some(true) => return Ok(Outcome::Duplicate(reference)),
        Some(false) => return Ok(Outcome::Conflict),
        None => {}
    }
    let verified = match verify(submission) {
        Ok(verified) => verified,
        Err(rejection) => return Ok(Outcome::Rejected(rejection)),
    };
    let bot_seat = verified.human.opponent();
    let strategy = bots::strategy_id(verified.variant, verified.difficulty);
    let bot_account = state.accounts().and_then(|a| a.bot_account(&strategy));
    let bot_name = bot_account.as_ref().map_or_else(
        || bots::default_name(verified.difficulty),
        |(_, n)| n.clone(),
    );
    let human_seat = StoredSeat {
        name: player.name.clone(),
        token_hash: String::new(),
        account_id: Some(player.id),
        bot: None,
        guest: false,
    };
    let bot_stored = StoredSeat {
        name: bot_name.clone(),
        token_hash: String::new(),
        account_id: bot_account.as_ref().map(|(id, _)| *id),
        bot: Some(verified.difficulty),
        guest: false,
    };
    let mut seats = PerPlayer::<Option<StoredSeat>>::default();
    seats[verified.human] = Some(human_seat);
    seats[bot_seat] = Some(bot_stored);
    let pool = casual_pool(verified.variant);
    let config = GameConfig {
        variant: verified.variant,
        rules: serde_json::to_value(verified.game.rules()).unwrap_or(Value::Null),
        seed: 0,
        timer_seconds: None,
        game_no: 1,
        matching: Some(Matching {
            pool: pool.clone(),
            rated: false,
            request_id: None,
        }),
        hints: false,
        party: None,
    };
    let row = GameRow {
        local_ref: reference.clone(),
        room_code: ROOM_CODE.to_string(),
        seats: seats.clone(),
        config,
        rules_rev: field_tactics_core::RULES_REV,
        engine_build: store::ENGINE_BUILD.to_string(),
    };
    let names = PerPlayer {
        south: seats.south.as_ref().map(|s| s.name.clone()),
        north: seats.north.as_ref().map(|s| s.name.clone()),
    };
    let result = verified.game.result();
    let bundle = replay::bundle(&verified.record, &names, &row.config, ROOM_CODE, result)
        .map_err(store::StoreError::new)?;
    let (started_at, ended_at) = clamp_times(
        submission.started_at.as_deref(),
        submission.ended_at.as_deref(),
        received,
    );
    let seat_input = |seat: &StoredSeat| HistorySeatInput {
        account: seat.account_id,
        name: seat.name.clone(),
        bot: seat.bot,
        guest: false,
    };
    let (Some(south), Some(north)) = (&seats.south, &seats.north) else {
        return Err(store::StoreError::new("seats"));
    };
    let report = build_history_report(HistoryInput {
        seats: PerPlayer {
            south: seat_input(south),
            north: seat_input(north),
        },
        variant: verified.variant,
        rules: verified.game.rules(),
        result,
        plies: verified.game.ply(),
        started_at,
        ended_at,
        rated: false,
        pool,
        source: "local",
        turn_secs: 0,
        mode: Some("local"),
        bundle: Some(&bundle),
    });
    let stored = store.store_local_game(
        &LocalGame {
            row: &row,
            actions: &verified.actions,
            bundle: &bundle,
            account: player.id,
            body_sha256,
        },
        &report,
    )?;
    Ok(match stored {
        LocalStored::Stored => Outcome::Stored(reference),
        LocalStored::Duplicate => Outcome::Duplicate(reference),
        LocalStored::Conflict => Outcome::Conflict,
    })
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn found(status: &str, reference: &str) -> Response {
    Json(json!({
        "status": status,
        "local_ref": reference,
        "replay_url": format!("/replay/{reference}"),
    }))
    .into_response()
}

fn error(status: StatusCode, code: &'static str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": code, "code": code, "message": message })),
    )
        .into_response()
}

/// `POST /api/history/local`.
pub async fn handler(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, ApiError> {
    let Some(accounts) = state.accounts() else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "sign-in is not enabled on this server",
        ));
    };
    let player = accounts.player(&headers)?;
    if player.guest {
        return Ok(Json(json!({ "status": "ignored" })).into_response());
    }
    let received = game_accounts::client::unix_now();
    if !state.local_rate_limit().allow(player.id, received) {
        return Ok(error(
            StatusCode::TOO_MANY_REQUESTS,
            "rate_limited",
            "too many games submitted; try again later",
        ));
    }
    let bytes = body.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "the request body is too large",
            )
        } else {
            ApiError::bad_request("bad_request", "the request body could not be read")
        }
    })?;
    let submission: Submission = match serde_json::from_slice(&bytes) {
        Ok(submission) => submission,
        Err(e) => {
            return Ok(error(
                StatusCode::UNPROCESSABLE_ENTITY,
                "invalid_record",
                &format!("invalid submission: {e}"),
            ));
        }
    };
    if submission.client_game_id.is_empty() || submission.client_game_id.len() > 64 {
        return Ok(error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "invalid_record",
            "client_game_id",
        ));
    }
    let hash = sha256_hex(&bytes);
    let worker = state.clone();
    let outcome =
        tokio::task::spawn_blocking(move || submit(&worker, &player, &submission, &hash, received))
            .await;
    Ok(match outcome {
        Ok(Ok(Outcome::Stored(reference))) => found("stored", &reference),
        Ok(Ok(Outcome::Duplicate(reference))) => found("duplicate", &reference),
        Ok(Ok(Outcome::Conflict)) => error(
            StatusCode::CONFLICT,
            "conflict",
            "a different game was already submitted with this id",
        ),
        Ok(Ok(Outcome::Rejected(Rejection::UnsupportedRules))) => error(
            StatusCode::UNPROCESSABLE_ENTITY,
            "unsupported_rules",
            "this server cannot replay these rules",
        ),
        Ok(Ok(Outcome::Rejected(Rejection::InvalidRecord(why)))) => {
            error(StatusCode::UNPROCESSABLE_ENTITY, "invalid_record", &why)
        }
        Ok(Err(e)) => {
            tracing::error!(error = %e, "could not store a local game");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_failed",
                "the game could not be stored",
            )
        }
        Err(e) => {
            tracing::error!(error = %e, "storing a local game panicked");
            error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "storage_failed",
                "the game could not be stored",
            )
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_clamped() {
        let now = 1_800_000_000;
        let iso = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap().to_rfc3339();
        assert_eq!(
            clamp_times(Some(&iso(now - 600)), Some(&iso(now - 60)), now),
            (now - 600, now - 60)
        );
        assert_eq!(clamp_times(None, Some(&iso(now + 600)), now), (now, now));
        assert_eq!(
            clamp_times(Some(&iso(now - 8 * 24 * 3600)), Some(&iso(now)), now),
            (now, now)
        );
        assert_eq!(clamp_times(Some("nonsense"), None, now), (now, now));
    }

    #[test]
    fn the_rate_limit_is_per_account_per_hour() {
        let limit = RateLimit::default();
        let a = Uuid::from_u128(1);
        for _ in 0..RATE_PER_HOUR {
            assert!(limit.allow(a, 100));
        }
        assert!(!limit.allow(a, 200));
        assert!(limit.allow(Uuid::from_u128(2), 200));
        assert!(limit.allow(a, 100 + 3600));
    }

    #[test]
    fn local_refs_are_uuid_v5_of_game_account_and_client_id() {
        let account = Uuid::from_u128(7);
        let id = local_ref(account, "abc");
        assert_eq!(id.get_version_num(), 5);
        assert_eq!(
            id,
            Uuid::new_v5(&NAMESPACE, format!("stratego:{account}:abc").as_bytes())
        );
    }
}
