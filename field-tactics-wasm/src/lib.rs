//! wasm-bindgen surface of the Field Tactics rules core. Everything crosses
//! the boundary as JSON strings; a failed call throws an `Error` whose message
//! is `{"code": "...", "message": "..."}`.

use wasm_bindgen::prelude::*;

pub mod session;

use session::{BotSession, Session};

fn js(error: String) -> JsError {
    JsError::new(&error)
}

/// Build metadata from the rules core as a JSON string.
#[wasm_bindgen]
pub fn build_info() -> String {
    serde_json::to_string(&field_tactics_core::build_info()).expect("build info serializes")
}

/// The default rules of a mode (`"field_tactics"` or `"stratego"`) as JSON, so
/// the UI can show and edit them.
#[wasm_bindgen]
pub fn default_rules(variant: &str) -> Result<String, JsError> {
    session::default_rules(variant).map_err(js)
}

/// A mode's combat table (`kinds`, one row per piece that can attack, and the
/// starting roster) as JSON.
#[wasm_bindgen]
pub fn combat_chart(variant: &str) -> Result<String, JsError> {
    session::combat_chart(variant).map_err(js)
}

/// Field Tactics bot-versus-bot statistics as JSON. Slow for many games; run it
/// in a worker. Classic Stratego has its own bot and is not simulated here.
#[wasm_bindgen]
pub fn simulate(
    rules_json: &str,
    a: &str,
    b: &str,
    games: u32,
    seed: f64,
) -> Result<String, JsError> {
    session::simulate(rules_json, a, b, games, seed as u64).map_err(js)
}

/// The view of a game record after `actions` actions, with every piece shown.
/// The record names its own mode; one without a `variant` is Field Tactics.
#[wasm_bindgen]
pub fn replay_view(record_json: &str, actions: u32) -> Result<String, JsError> {
    session::replay_view(record_json, actions as usize).map_err(js)
}

/// Like `replay_view`, but as `viewer` saw it: `"south"`, `"north"`,
/// `"spectator"` or `"all"`.
#[wasm_bindgen]
pub fn replay_view_as(record_json: &str, actions: u32, viewer: &str) -> Result<String, JsError> {
    session::replay_view_as(record_json, actions as usize, viewer).map_err(js)
}

/// One short label per action of a record, as a JSON array of strings.
#[wasm_bindgen]
pub fn replay_labels(record_json: &str) -> Result<String, JsError> {
    session::replay_labels(record_json).map_err(js)
}

#[wasm_bindgen]
pub fn review_game(record_json: &str) -> Result<String, JsError> {
    session::review_game(record_json).map_err(js)
}

/// The public report of every move in a record, as a JSON array.
#[wasm_bindgen]
pub fn replay_history(record_json: &str) -> Result<String, JsError> {
    session::replay_history(record_json).map_err(js)
}

/// The types each hidden piece of a view could still be, from that view and
/// the move history: a JSON array of `{id, owner, kinds}`.
#[wasm_bindgen]
pub fn piece_hints(view_json: &str, history_json: &str) -> Result<String, JsError> {
    session::piece_hints(view_json, history_json).map_err(js)
}

/// One game: setup, play and the record. `player` is `"south"` or `"north"`.
#[wasm_bindgen]
pub struct WasmGame {
    inner: Session,
}

#[wasm_bindgen]
impl WasmGame {
    /// `variant` is `"field_tactics"` or `"stratego"`; empty rules mean the defaults.
    #[wasm_bindgen(constructor)]
    pub fn new(variant: &str, rules_json: &str, seed: f64) -> Result<WasmGame, JsError> {
        Ok(WasmGame {
            inner: Session::new(variant, rules_json, seed as u64).map_err(js)?,
        })
    }

    #[wasm_bindgen(js_name = fromRecord)]
    pub fn from_record(record_json: &str) -> Result<WasmGame, JsError> {
        Ok(WasmGame {
            inner: Session::from_record(record_json, None).map_err(js)?,
        })
    }

    /// What `viewer` (`"south"`, `"north"`, `"spectator"` or `"all"`) may see.
    pub fn view(&self, viewer: &str) -> Result<String, JsError> {
        self.inner.view(viewer).map_err(js)
    }

    #[wasm_bindgen(js_name = setupPlace)]
    pub fn setup_place(
        &mut self,
        player: &str,
        kind: &str,
        row: u8,
        col: u8,
    ) -> Result<(), JsError> {
        self.inner.setup_place(player, kind, row, col).map_err(js)
    }

    #[wasm_bindgen(js_name = setupRemove)]
    pub fn setup_remove(&mut self, player: &str, row: u8, col: u8) -> Result<(), JsError> {
        self.inner.setup_remove(player, row, col).map_err(js)
    }

    #[wasm_bindgen(js_name = setupClear)]
    pub fn setup_clear(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.setup_clear(player).map_err(js)
    }

    #[wasm_bindgen(js_name = setupRandomFill)]
    pub fn setup_random_fill(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.setup_random_fill(player).map_err(js)
    }

    #[wasm_bindgen(js_name = setupReady)]
    pub fn setup_ready(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.setup_ready(player).map_err(js)
    }

    #[wasm_bindgen(js_name = setupUnready)]
    pub fn setup_unready(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.setup_unready(player).map_err(js)
    }

    /// Plays `{"from": {"row", "col"}, "to": {"row", "col"}}`; returns the move report.
    pub fn play(&mut self, player: &str, move_json: &str) -> Result<String, JsError> {
        self.inner.play(player, move_json).map_err(js)
    }

    pub fn resign(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.resign(player).map_err(js)
    }

    /// The named player ran out of time and loses.
    pub fn timeout(&mut self, player: &str) -> Result<(), JsError> {
        self.inner.timeout(player).map_err(js)
    }

    /// The replayable record as JSON, or `undefined` before the game starts.
    pub fn record(&self) -> Result<Option<String>, JsError> {
        self.inner.record().map_err(js)
    }
}

/// A computer opponent. It is handed only its own `PlayerView`. Keep one
/// instance for a whole game: the Stratego bot remembers what it has seen.
#[wasm_bindgen]
pub struct WasmBot {
    inner: BotSession,
}

#[wasm_bindgen]
impl WasmBot {
    /// `variant` is `"field_tactics"` or `"stratego"`; `difficulty` is
    /// `"recruit"`, `"sergeant"`, `"commander"` or `"general"`.
    #[wasm_bindgen(constructor)]
    pub fn new(
        variant: &str,
        difficulty: &str,
        player: &str,
        seed: f64,
    ) -> Result<WasmBot, JsError> {
        Ok(WasmBot {
            inner: BotSession::new(variant, difficulty, player, seed as u64).map_err(js)?,
        })
    }

    /// The move as JSON for its own view, or `undefined` when it is not its turn.
    #[wasm_bindgen(js_name = chooseMove)]
    pub fn choose_move(&mut self, view_json: &str) -> Result<Option<String>, JsError> {
        self.inner.choose_move(view_json).map_err(js)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_info_is_json() {
        let value: serde_json::Value = serde_json::from_str(&build_info()).unwrap();
        assert_eq!(value["rules_status"], "confirmed");
    }

    #[test]
    fn default_rules_round_trip() {
        let json = session::default_rules("field_tactics").unwrap();
        let rules: field_tactics_core::RuleSet = serde_json::from_str(&json).unwrap();
        assert_eq!(rules, field_tactics_core::RuleSet::default());
    }
}
