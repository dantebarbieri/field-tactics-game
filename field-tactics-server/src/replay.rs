//! Replay bundles: a finished game written out so any later viewer can show
//! it step by step without running the engine that played it.

use field_tactics_core::{AnyRecord, GameResult, PerPlayer, Player, RULES_REV};
use serde::Serialize;
use serde_json::Value;

use crate::store::{ENGINE_BUILD, GameConfig, REPLAY_FORMAT};

#[derive(Serialize)]
struct Seat<'a> {
    seat: Player,
    display_name: &'a str,
    symbol: &'static str,
}

#[derive(Serialize)]
struct Header<'a> {
    seats: Vec<Seat<'a>>,
    config: &'a GameConfig,
    room_code: &'a str,
    outcome: Option<GameResult>,
}

#[derive(Serialize)]
struct Step<'a> {
    idx: usize,
    actor_seat: Option<Player>,
    action: Option<&'a Value>,
    label: &'a str,
    view_after: field_tactics_core::AnyView,
}

#[derive(Serialize)]
struct Bundle<'a> {
    replay_format: u32,
    game: &'static str,
    variant: field_tactics_core::Variant,
    rules_rev: u32,
    engine_build: &'static str,
    seed: String,
    header: Header<'a>,
    record: &'a AnyRecord,
    steps: Vec<Step<'a>>,
}

/// The bundle for a finished game, as JSON bytes. `record` must come from a
/// game that is over: every step carries the fully revealed board.
pub fn bundle(
    record: &AnyRecord,
    names: &PerPlayer<Option<String>>,
    config: &GameConfig,
    room_code: &str,
    outcome: Option<GameResult>,
) -> Result<Vec<u8>, String> {
    let frames = record.replay_frames().map_err(|e| e.to_string())?;
    let labels = record.action_labels();
    let record_json = serde_json::to_value(record).map_err(|e| e.to_string())?;
    let actions: Vec<Value> = record_json["actions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if actions.len() + 1 != frames.len() || labels.len() != actions.len() {
        return Err("record and replay disagree".to_string());
    }
    let actor = |action: &Value| match action["player"].as_str() {
        Some("south") => Some(Player::South),
        Some("north") => Some(Player::North),
        _ => None,
    };
    let steps = frames
        .into_iter()
        .enumerate()
        .map(|(idx, view_after)| {
            let action = idx.checked_sub(1).map(|i| &actions[i]);
            Step {
                idx,
                actor_seat: action.and_then(actor),
                action,
                label: idx.checked_sub(1).map_or("Start", |i| labels[i].as_str()),
                view_after,
            }
        })
        .collect();
    let seat = |player: Player, symbol| Seat {
        seat: player,
        display_name: names[player].as_deref().unwrap_or("Player"),
        symbol,
    };
    let bundle = Bundle {
        replay_format: REPLAY_FORMAT,
        game: "stratego",
        variant: record.variant(),
        rules_rev: RULES_REV,
        engine_build: ENGINE_BUILD,
        // As a string: JavaScript numbers cannot hold every u64.
        seed: config.seed.to_string(),
        header: Header {
            seats: vec![seat(Player::South, "S"), seat(Player::North, "N")],
            config,
            room_code,
            outcome,
        },
        record,
        steps,
    };
    serde_json::to_vec(&bundle).map_err(|e| e.to_string())
}
