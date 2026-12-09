//! The game session the browser drives, written as plain Rust returning JSON
//! strings so it can be tested natively. `lib.rs` wraps it for wasm-bindgen.
//!
//! Errors are JSON too: `{"code": "...", "message": "..."}`.

use field_tactics_core::{
    Bot, Difficulty, Game, GameError, GameRecord, Move, Outcome, PieceKind, Player, PlayerView,
    Pos, RuleSet, combat,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct ApiError<'a> {
    code: &'a str,
    message: String,
}

/// A JSON-encoded `ApiError`.
pub type ApiResult<T> = Result<T, String>;

fn fail(code: &str, message: impl Into<String>) -> String {
    serde_json::to_string(&ApiError {
        code,
        message: message.into(),
    })
    .expect("an error serializes")
}

fn game_error(error: GameError) -> String {
    let code = match serde_json::to_value(&error) {
        Ok(serde_json::Value::String(code)) => code,
        _ => "invalid_layout".to_string(),
    };
    fail(&code, error.to_string())
}

fn json<T: Serialize>(value: &T) -> ApiResult<String> {
    serde_json::to_string(value).map_err(|e| fail("serialize", e.to_string()))
}

fn parse<T: serde::de::DeserializeOwned>(what: &str, text: &str) -> ApiResult<T> {
    serde_json::from_str(text).map_err(|e| fail("bad_input", format!("{what}: {e}")))
}

fn parse_player(text: &str) -> ApiResult<Player> {
    parse("player", &format!("\"{text}\""))
}

fn parse_pos(row: u8, col: u8) -> ApiResult<Pos> {
    Pos::new(row, col).ok_or_else(|| fail("bad_input", format!("({row}, {col}) is off the board")))
}

/// `"south"`, `"north"` for players, `"spectator"` for the hidden-information
/// spectator view, `"all"` for the replay view with every type shown.
fn view_of(game: &Game, viewer: &str) -> ApiResult<PlayerView> {
    match viewer {
        "spectator" => Ok(game.view(None)),
        "all" => Ok(game.view_revealed()),
        player => Ok(game.view(Some(parse_player(player)?))),
    }
}

/// Parses rules, with any missing field taking its default. Empty means default.
pub fn parse_rules(rules_json: &str) -> ApiResult<RuleSet> {
    if rules_json.trim().is_empty() {
        return Ok(RuleSet::default());
    }
    parse("rules", rules_json)
}

pub struct Session {
    game: Game,
}

impl Session {
    pub fn new(rules_json: &str, seed: u64) -> ApiResult<Session> {
        Ok(Session {
            game: Game::new(parse_rules(rules_json)?, seed),
        })
    }

    /// A finished or in-progress game rebuilt from its record, at a given
    /// number of actions (`None` for all of them).
    pub fn from_record(record_json: &str, actions: Option<usize>) -> ApiResult<Session> {
        let record: GameRecord = parse("record", record_json)?;
        let count = actions.unwrap_or(record.actions.len());
        let game = Game::from_record_until(&record, count).map_err(game_error)?;
        Ok(Session { game })
    }

    pub fn view(&self, viewer: &str) -> ApiResult<String> {
        json(&view_of(&self.game, viewer)?)
    }

    pub fn setup_place(&mut self, player: &str, kind: &str, row: u8, col: u8) -> ApiResult<()> {
        let player = parse_player(player)?;
        let kind: PieceKind = parse("piece type", &format!("\"{kind}\""))?;
        self.game
            .setup_place(player, kind, parse_pos(row, col)?)
            .map_err(game_error)
    }

    pub fn setup_remove(&mut self, player: &str, row: u8, col: u8) -> ApiResult<()> {
        let player = parse_player(player)?;
        self.game
            .setup_remove(player, parse_pos(row, col)?)
            .map(|_| ())
            .map_err(game_error)
    }

    pub fn setup_clear(&mut self, player: &str) -> ApiResult<()> {
        self.game
            .setup_clear(parse_player(player)?)
            .map_err(game_error)
    }

    pub fn setup_random_fill(&mut self, player: &str) -> ApiResult<()> {
        self.game
            .setup_random_fill(parse_player(player)?)
            .map_err(game_error)
    }

    pub fn setup_ready(&mut self, player: &str) -> ApiResult<()> {
        self.game
            .setup_ready(parse_player(player)?)
            .map_err(game_error)
    }

    pub fn setup_unready(&mut self, player: &str) -> ApiResult<()> {
        self.game
            .setup_unready(parse_player(player)?)
            .map_err(game_error)
    }

    /// Plays a move and returns its public report as JSON.
    pub fn play(&mut self, player: &str, mv_json: &str) -> ApiResult<String> {
        let player = parse_player(player)?;
        let mv: Move = parse("move", mv_json)?;
        let report = self.game.play(player, mv).map_err(game_error)?;
        json(&report)
    }

    pub fn resign(&mut self, player: &str) -> ApiResult<()> {
        self.game.resign(parse_player(player)?).map_err(game_error)
    }

    pub fn timeout(&mut self, player: &str) -> ApiResult<()> {
        self.game
            .end_by_timeout(parse_player(player)?)
            .map_err(game_error)
    }

    /// The replayable record, once both setups are locked in.
    pub fn record(&self) -> ApiResult<Option<String>> {
        self.game.record().map(|record| json(&record)).transpose()
    }
}

/// A computer opponent that sees only the `PlayerView` JSON it is given.
pub struct BotSession {
    bot: Bot,
}

impl BotSession {
    pub fn new(difficulty: &str, player: &str, seed: u64) -> ApiResult<BotSession> {
        let difficulty: Difficulty = parse("difficulty", &format!("\"{difficulty}\""))?;
        Ok(BotSession {
            bot: Bot::new(difficulty, parse_player(player)?, seed),
        })
    }

    /// The move for this bot's turn as JSON, or `None` when it is not its turn.
    /// Call it with the bot's own view on each of its turns so it can follow
    /// what happened in between.
    pub fn choose_move(&mut self, view_json: &str) -> ApiResult<Option<String>> {
        let view: PlayerView = parse("view", view_json)?;
        self.bot.choose_move(&view).map(|mv| json(&mv)).transpose()
    }
}

/// Plays `games` bot-versus-bot games and returns the statistics as JSON.
pub fn simulate(rules_json: &str, a: &str, b: &str, games: u32, seed: u64) -> ApiResult<String> {
    let a: Difficulty = parse("difficulty", &format!("\"{a}\""))?;
    let b: Difficulty = parse("difficulty", &format!("\"{b}\""))?;
    let stats = field_tactics_core::sim::run_match(parse_rules(rules_json)?, a, b, games, seed);
    json(&stats)
}

#[derive(Serialize)]
struct ChartRow {
    attacker: PieceKind,
    /// One result per entry of `kinds`, for this attacker against that defender.
    /// The Flag column is `null`: a Flag fights as the piece standing behind
    /// it, so it depends on the layout and is filled in from the player's view.
    results: Vec<Option<Outcome>>,
}

#[derive(Serialize)]
struct CombatChart {
    kinds: Vec<PieceKind>,
    /// Only pieces that can move appear as attackers.
    rows: Vec<ChartRow>,
}

/// The combat table straight from the rules, so the UI never keeps a copy.
pub fn combat_chart() -> ApiResult<String> {
    let rows = PieceKind::ALL
        .into_iter()
        .filter(|kind| !kind.is_immobile())
        .map(|attacker| ChartRow {
            attacker,
            results: PieceKind::ALL
                .into_iter()
                .map(|defender| {
                    (defender != PieceKind::Flag).then(|| combat::resolve(attacker, defender))
                })
                .collect(),
        })
        .collect();
    json(&CombatChart {
        kinds: PieceKind::ALL.to_vec(),
        rows,
    })
}

/// A record's actions replayed to `actions`, shown with every piece type.
pub fn replay_view(record_json: &str, actions: usize) -> ApiResult<String> {
    Session::from_record(record_json, Some(actions))?.view("all")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn value(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn started(seed: u64) -> Session {
        let mut session = Session::new("", seed).unwrap();
        for player in ["south", "north"] {
            session.setup_random_fill(player).unwrap();
            session.setup_ready(player).unwrap();
        }
        session
    }

    #[test]
    fn setup_over_json_then_play_and_record() {
        let mut session = Session::new(r#"{"engineer_long_move": false}"#, 5).unwrap();
        let view = value(&session.view("south").unwrap());
        assert_eq!(view["phase"], "setup");
        assert_eq!(view["rules"]["engineer_long_move"], false);
        assert_eq!(view["rules"]["lateral_movement"], "one_space");
        assert_eq!(view["rules"]["captured_enemy_visible"], true);

        session.setup_place("south", "flag", 7, 0).unwrap();
        let after = value(&session.view("south").unwrap());
        assert_eq!(
            after["setup"]["yours"]["placements"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // Only the placing player sees their own layout; spectators get nothing.
        let spectator = value(&session.view("spectator").unwrap());
        assert!(spectator["setup"]["yours"].is_null());

        for player in ["south", "north"] {
            session.setup_random_fill(player).unwrap();
            session.setup_ready(player).unwrap();
        }
        let view = value(&session.view("spectator").unwrap());
        assert_eq!(view["phase"], "play");
        assert!(session.record().unwrap().is_some());
    }

    #[test]
    fn the_combat_chart_has_a_row_per_mobile_piece() {
        let chart = value(&combat_chart().unwrap());
        assert_eq!(chart["kinds"].as_array().unwrap().len(), 16);
        let rows = chart["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 14);
        let spy = rows.iter().find(|row| row["attacker"] == "spy").unwrap();
        let kinds = chart["kinds"].as_array().unwrap();
        let against_general = kinds.iter().position(|k| k == "general").unwrap();
        assert_eq!(spy["results"][against_general], "attacker_wins");
        // The Flag column is live, so the chart leaves it blank.
        let against_flag = kinds.iter().position(|k| k == "flag").unwrap();
        assert!(
            rows.iter()
                .all(|row| row["results"][against_flag].is_null())
        );
    }

    #[test]
    fn errors_are_coded_json() {
        let mut session = Session::new("", 1).unwrap();
        let error = value(&session.setup_place("south", "flag", 0, 0).unwrap_err());
        assert_eq!(error["code"], "outside_your_half");
        let error = value(&session.setup_ready("south").unwrap_err());
        assert_eq!(error["code"], "setup_incomplete");
        let error = value(&session.setup_place("south", "dragon", 7, 0).unwrap_err());
        assert_eq!(error["code"], "bad_input");
        let error = value(&session.setup_place("south", "flag", 9, 9).unwrap_err());
        assert_eq!(error["code"], "bad_input");
        let error = value(
            &Session::new(r#"{"idle_plies_draw": "x"}"#, 1)
                .err()
                .unwrap(),
        );
        assert_eq!(error["code"], "bad_input");
    }

    #[test]
    fn hidden_types_stay_hidden_until_the_review_view() {
        let session = started(9);
        let view = value(&session.view("south").unwrap());
        let enemy_kinds: Vec<&Value> = view["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|p| p["owner"] == "north")
            .map(|p| &p["kind"])
            .collect();
        assert_eq!(enemy_kinds.len(), 23);
        assert!(enemy_kinds.iter().all(|kind| kind.is_null()));

        let record = session.record().unwrap().unwrap();
        let all = value(&replay_view(&record, 0).unwrap());
        assert!(
            all["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| !p["kind"].is_null())
        );
    }

    #[test]
    fn a_bot_plays_a_whole_game_through_json_and_the_record_replays() {
        let mut session = started(3);
        let mut bots = [
            BotSession::new("sergeant", "south", 1).unwrap(),
            BotSession::new("recruit", "north", 2).unwrap(),
        ];
        let mut plies = 0;
        loop {
            let view = value(&session.view("spectator").unwrap());
            if view["phase"] == "over" {
                break;
            }
            let mover = view["turn"].as_str().unwrap().to_string();
            let bot = &mut bots[usize::from(mover == "north")];
            let own = session.view(&mover).unwrap();
            let mv = bot.choose_move(&own).unwrap().expect("a move on its turn");
            session.play(&mover, &mv).unwrap();
            plies += 1;
            assert!(plies < 4000, "the game never ended");
        }
        let record = session.record().unwrap().unwrap();
        let replayed = value(&replay_view(&record, plies).unwrap());
        assert_eq!(replayed["phase"], "over");
        assert_eq!(replayed["ply"], plies);
        let halfway = value(&replay_view(&record, plies / 2).unwrap());
        assert_eq!(halfway["phase"], "play");

        let off_turn = bots[0]
            .choose_move(&session.view("north").unwrap())
            .unwrap();
        assert!(off_turn.is_none());
    }

    #[test]
    fn simulate_reports_totals() {
        let stats = value(&simulate("", "recruit", "recruit", 4, 1).unwrap());
        assert_eq!(stats["games"], 4);
        let total = stats["a_wins"].as_u64().unwrap()
            + stats["b_wins"].as_u64().unwrap()
            + stats["draws"].as_u64().unwrap();
        assert_eq!(total, 4);
    }
}
