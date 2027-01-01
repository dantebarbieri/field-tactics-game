//! The game session the browser drives, written as plain Rust returning JSON
//! strings so it can be tested natively. `lib.rs` wraps it for wasm-bindgen.
//!
//! A session plays one mode, chosen by an explicit `variant` name
//! (`"field_tactics"` or `"stratego"`) when it is created. Errors are JSON
//! too: `{"code": "...", "message": "..."}`.

use field_tactics_core::{
    AnyGame, AnyRecord, AnyView, Bot, Difficulty, GameError, GameRecord, Outcome, PieceKind,
    Player, PlayerView, RuleSet, Variant, combat, hints, stratego,
};
use serde::{Deserialize, Serialize};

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

pub fn parse_variant(name: &str) -> ApiResult<Variant> {
    Variant::from_name(name).ok_or_else(|| fail("bad_input", format!("unknown mode \"{name}\"")))
}

/// `"south"`, `"north"` for players, `"spectator"` for the hidden-information
/// spectator view, `"all"` for the replay view with every type shown.
fn view_of(game: &AnyGame, viewer: &str) -> ApiResult<AnyView> {
    match viewer {
        "spectator" => Ok(game.view(None)),
        "all" => Ok(game.view_revealed()),
        player => Ok(game.view(Some(parse_player(player)?))),
    }
}

/// The rules of `variant` as JSON, with every field at its default.
pub fn default_rules(variant: &str) -> ApiResult<String> {
    match parse_variant(variant)? {
        Variant::FieldTactics => json(&RuleSet::default()),
        Variant::Stratego => json(&stratego::RuleSet::default()),
    }
}

/// Parses a record, reading its mode from the `variant` field. A record saved
/// before the field existed is a Field Tactics game.
pub fn parse_record(record_json: &str) -> ApiResult<AnyRecord> {
    let value: serde_json::Value = parse("record", record_json)?;
    let variant = match value.get("variant") {
        None | Some(serde_json::Value::Null) => Variant::FieldTactics,
        Some(serde_json::Value::String(name)) => parse_variant(name)?,
        Some(_) => return Err(fail("bad_input", "record: variant must be a string")),
    };
    let bad = |e: serde_json::Error| fail("bad_input", format!("record: {e}"));
    Ok(match variant {
        Variant::FieldTactics => {
            AnyRecord::Ds(serde_json::from_value::<GameRecord>(value).map_err(bad)?)
        }
        Variant::Stratego => {
            AnyRecord::Stratego(serde_json::from_value::<stratego::GameRecord>(value).map_err(bad)?)
        }
    })
}

#[derive(Deserialize)]
struct CellJson {
    row: u8,
    col: u8,
}

#[derive(Deserialize)]
struct MoveJson {
    from: CellJson,
    to: CellJson,
}

pub struct Session {
    game: AnyGame,
}

impl Session {
    /// A new game of `variant`. Empty rules mean the defaults, and a missing
    /// rule field takes its default.
    pub fn new(variant: &str, rules_json: &str, seed: u64) -> ApiResult<Session> {
        let blank = rules_json.trim().is_empty();
        let game = match parse_variant(variant)? {
            Variant::FieldTactics => {
                let rules = if blank {
                    RuleSet::default()
                } else {
                    parse("rules", rules_json)?
                };
                AnyGame::new_ds(rules, seed)
            }
            Variant::Stratego => {
                let rules = if blank {
                    stratego::RuleSet::default()
                } else {
                    parse("rules", rules_json)?
                };
                AnyGame::new_stratego(rules, seed)
            }
        };
        Ok(Session { game })
    }

    /// A finished or in-progress game rebuilt from its record, at a given
    /// number of actions (`None` for all of them).
    pub fn from_record(record_json: &str, actions: Option<usize>) -> ApiResult<Session> {
        let record = parse_record(record_json)?;
        let count = match actions {
            Some(count) => count,
            None => match &record {
                AnyRecord::Ds(record) => record.actions.len(),
                AnyRecord::Stratego(record) => record.actions.len(),
            },
        };
        let game = AnyGame::from_record_until(&record, count).map_err(game_error)?;
        Ok(Session { game })
    }

    pub fn view(&self, viewer: &str) -> ApiResult<String> {
        json(&view_of(&self.game, viewer)?)
    }

    pub fn setup_place(&mut self, player: &str, kind: &str, row: u8, col: u8) -> ApiResult<()> {
        self.game
            .setup_place(parse_player(player)?, kind, row, col)
            .map_err(game_error)
    }

    pub fn setup_remove(&mut self, player: &str, row: u8, col: u8) -> ApiResult<()> {
        self.game
            .setup_remove(parse_player(player)?, row, col)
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
        let mv: MoveJson = parse("move", mv_json)?;
        let report = self
            .game
            .play_cells(player, (mv.from.row, mv.from.col), (mv.to.row, mv.to.col))
            .map_err(game_error)?;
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

enum Brain {
    Ds(Box<Bot>),
    Stratego(Box<stratego::Bot>),
}

/// A computer opponent that sees only the `PlayerView` JSON it is given. One
/// bot plays one whole game: the Stratego bot remembers every piece it has
/// seen revealed, so keep using the same instance until the game is over.
pub struct BotSession {
    brain: Brain,
}

impl BotSession {
    pub fn new(variant: &str, difficulty: &str, player: &str, seed: u64) -> ApiResult<BotSession> {
        let difficulty: Difficulty = parse("difficulty", &format!("\"{difficulty}\""))?;
        let player = parse_player(player)?;
        let brain = match parse_variant(variant)? {
            Variant::FieldTactics => Brain::Ds(Box::new(Bot::new(difficulty, player, seed))),
            Variant::Stratego => {
                Brain::Stratego(Box::new(stratego::Bot::new(difficulty, player, seed)))
            }
        };
        Ok(BotSession { brain })
    }

    /// The move for this bot's turn as JSON, or `None` when it is not its turn.
    /// Call it with the bot's own view on each of its turns so it can follow
    /// what happened in between.
    pub fn choose_move(&mut self, view_json: &str) -> ApiResult<Option<String>> {
        match &mut self.brain {
            Brain::Ds(bot) => {
                let view: PlayerView = parse("view", view_json)?;
                bot.choose_move(&view).map(|mv| json(&mv)).transpose()
            }
            Brain::Stratego(bot) => {
                let view: stratego::PlayerView = parse("view", view_json)?;
                bot.choose_move(&view).map(|mv| json(&mv)).transpose()
            }
        }
    }
}

/// Plays `games` bot-versus-bot games and returns the statistics as JSON. Only
/// the Field Tactics evaluator is simulated; the Stratego bot is its own player.
pub fn simulate(rules_json: &str, a: &str, b: &str, games: u32, seed: u64) -> ApiResult<String> {
    let a: Difficulty = parse("difficulty", &format!("\"{a}\""))?;
    let b: Difficulty = parse("difficulty", &format!("\"{b}\""))?;
    let rules = if rules_json.trim().is_empty() {
        RuleSet::default()
    } else {
        parse("rules", rules_json)?
    };
    json(&field_tactics_core::sim::run_match(
        rules, a, b, games, seed,
    ))
}

#[derive(Serialize)]
struct ChartRow<K: Serialize> {
    attacker: K,
    /// One result per entry of `kinds`, for this attacker against that defender.
    /// In Field Tactics the Regiment column is `null`: it fights as the piece
    /// standing behind it, so it depends on the layout and is filled in from
    /// the player's view.
    results: Vec<Option<Outcome>>,
}

#[derive(Serialize)]
struct RosterRow<K: Serialize> {
    kind: K,
    /// Copies of this piece each army starts with.
    count: u8,
    /// The printed rank, where the mode has one (Stratego only).
    #[serde(skip_serializing_if = "Option::is_none")]
    rank: Option<u8>,
}

#[derive(Serialize)]
struct CombatChart<K: Serialize> {
    variant: Variant,
    kinds: Vec<K>,
    /// Only pieces that can move appear as attackers.
    rows: Vec<ChartRow<K>>,
    roster: Vec<RosterRow<K>>,
}

/// The combat table straight from the rules, so the UI never keeps a copy.
pub fn combat_chart(variant: &str) -> ApiResult<String> {
    match parse_variant(variant)? {
        Variant::FieldTactics => {
            let rows = PieceKind::ALL
                .into_iter()
                .filter(|kind| !kind.is_immobile())
                .map(|attacker| ChartRow {
                    attacker,
                    results: PieceKind::ALL
                        .into_iter()
                        .map(|defender| {
                            (defender != PieceKind::Flag)
                                .then(|| combat::resolve(attacker, defender))
                        })
                        .collect(),
                })
                .collect();
            json(&CombatChart {
                variant: Variant::FieldTactics,
                kinds: PieceKind::ALL.to_vec(),
                rows,
                roster: PieceKind::ALL
                    .into_iter()
                    .map(|kind| RosterRow {
                        kind,
                        count: kind.roster_count(),
                        rank: None,
                    })
                    .collect(),
            })
        }
        Variant::Stratego => {
            let rows = stratego::Kind::ALL
                .into_iter()
                .filter(|kind| !kind.is_immobile())
                .map(|attacker| ChartRow {
                    attacker,
                    results: stratego::Kind::ALL
                        .into_iter()
                        .map(|defender| Some(stratego::resolve(attacker, defender)))
                        .collect(),
                })
                .collect();
            json(&CombatChart {
                variant: Variant::Stratego,
                kinds: stratego::Kind::ALL.to_vec(),
                rows,
                roster: stratego::Kind::ALL
                    .into_iter()
                    .map(|kind| RosterRow {
                        kind,
                        count: kind.roster_count(),
                        rank: kind.rank(),
                    })
                    .collect(),
            })
        }
    }
}

/// A record's actions replayed to `actions`, shown with every piece type.
pub fn replay_view(record_json: &str, actions: usize) -> ApiResult<String> {
    Session::from_record(record_json, Some(actions))?.view("all")
}

/// A record's actions replayed to `actions`, as `viewer` (`"south"`,
/// `"north"`, `"spectator"` or `"all"`) saw it then.
pub fn replay_view_as(record_json: &str, actions: usize, viewer: &str) -> ApiResult<String> {
    Session::from_record(record_json, Some(actions))?.view(viewer)
}

/// One short line per action of a record, e.g. "South moves 6,1 → 5,1".
pub fn replay_labels(record_json: &str) -> ApiResult<String> {
    json(&parse_record(record_json)?.action_labels())
}

/// The public report of every move in a record, as a JSON array. Report `i`
/// belongs to action `i`.
pub fn replay_history(record_json: &str) -> ApiResult<String> {
    json(
        &parse_record(record_json)?
            .move_reports()
            .map_err(game_error)?,
    )
}

pub fn review_game(record_json: &str) -> ApiResult<String> {
    let record = parse_record(record_json)?;
    json(&field_tactics_core::review::analyze(&record).map_err(game_error)?)
}

/// The types each piece hidden in `view_json` could still be, worked out from
/// that view and the reports of every move so far (`history_json`), as a JSON
/// array of `{id, owner, kinds}`. Uses nothing a viewer cannot already see.
pub fn piece_hints(view_json: &str, history_json: &str) -> ApiResult<String> {
    let value: serde_json::Value = parse("view", view_json)?;
    let variant = match value.get("variant") {
        None | Some(serde_json::Value::Null) => Variant::FieldTactics,
        Some(serde_json::Value::String(name)) => parse_variant(name)?,
        Some(_) => return Err(fail("bad_input", "view: variant must be a string")),
    };
    let bad = |e: serde_json::Error| fail("bad_input", format!("view: {e}"));
    match variant {
        Variant::FieldTactics => {
            let view: PlayerView = serde_json::from_value(value).map_err(bad)?;
            let history: Vec<field_tactics_core::MoveReport> = parse("history", history_json)?;
            json(&hints::ds_hints(&view, &history))
        }
        Variant::Stratego => {
            let view: stratego::PlayerView = serde_json::from_value(value).map_err(bad)?;
            let history: Vec<stratego::MoveReport> = parse("history", history_json)?;
            json(&hints::stratego_hints(&view, &history))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    #[test]
    fn hints_on_the_reported_game_keep_the_truth_and_hide_nothing_new() {
        let bundle: Value =
            serde_json::from_str(include_str!("../../fixtures/user-game-field-tactics.json"))
                .unwrap();
        let record = bundle["record"].to_string();
        let history: Vec<Value> = serde_json::from_str(&replay_history(&record).unwrap()).unwrap();
        let total = bundle["record"]["actions"].as_array().unwrap().len();
        assert_eq!(history.len(), total);
        for report in &history {
            // A Field Tactics report never names a piece type.
            let text = report.to_string();
            assert!(!text.contains("kind"), "{text}");
        }
        let truth = value(&replay_view(&record, total).unwrap());
        let kind_of = |id: &Value| -> Value {
            let all = truth["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .chain(truth["captured"]["south"].as_array().unwrap())
                .chain(truth["captured"]["north"].as_array().unwrap());
            all.clone()
                .find(|p| &p["id"] == id)
                .map(|p| p["kind"].clone())
                .unwrap()
        };
        for k in [0, 10, 30, total] {
            let view = replay_view_as(&record, k, "south").unwrap();
            let past = serde_json::to_string(&history[..k]).unwrap();
            let hints: Vec<Value> =
                serde_json::from_str(&piece_hints(&view, &past).unwrap()).unwrap();
            // The game is over at the end, and then nothing is hidden.
            assert_eq!(hints.is_empty(), k == total);
            for hint in hints {
                assert_eq!(hint["owner"], "north");
                let kinds = hint["kinds"].as_array().unwrap();
                assert!(kinds.contains(&kind_of(&hint["id"])), "ply {k}: {hint}");
            }
        }
        // North's first move flew 0,0 → 4,0 down a column: only an Airplane can.
        let view = replay_view_as(&record, 2, "south").unwrap();
        let past = serde_json::to_string(&history[..2]).unwrap();
        let hints: Vec<Value> = serde_json::from_str(&piece_hints(&view, &past).unwrap()).unwrap();
        let flyer = hints
            .iter()
            .find(|h| h["id"] == history[1]["piece_id"])
            .unwrap();
        assert_eq!(flyer["kinds"], serde_json::json!(["airplane"]));
    }

    #[test]
    fn a_replay_is_seen_from_either_seat() {
        let mut session = started("stratego", 3);
        let view: Value = value(&session.view("south").unwrap());
        let mv = view["legal_moves"][0].to_string();
        session.play("south", &mv).unwrap();
        session.resign("north").unwrap();
        let record = session.record().unwrap().unwrap();

        let labels: Vec<String> = serde_json::from_str(&replay_labels(&record).unwrap()).unwrap();
        assert_eq!(labels.len(), 2);
        assert!(labels[1].contains("resigns"), "{labels:?}");

        let south = value(&replay_view_as(&record, 1, "south").unwrap());
        let all = value(&replay_view_as(&record, 1, "all").unwrap());
        assert_eq!(south["viewer"], "south");
        assert_ne!(south, all);
        assert!(replay_view_as(&record, 1, "east").is_err());
    }

    fn value(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn started(variant: &str, seed: u64) -> Session {
        started_with(variant, "", seed)
    }

    fn started_with(variant: &str, rules: &str, seed: u64) -> Session {
        let mut session = Session::new(variant, rules, seed).unwrap();
        for player in ["south", "north"] {
            session.setup_random_fill(player).unwrap();
            session.setup_ready(player).unwrap();
        }
        session
    }

    fn play_out(variant: &str, difficulty: [&str; 2]) -> (Session, usize) {
        // Classic Stratego has no automatic cutoff, so a bot-vs-bot test
        // bounds its own game with the opt-in stall guard.
        let rules = if variant == "stratego" {
            r#"{"idle_plies_draw": 400}"#
        } else {
            ""
        };
        let mut session = started_with(variant, rules, 3);
        let mut bots = [
            BotSession::new(variant, difficulty[0], "south", 1).unwrap(),
            BotSession::new(variant, difficulty[1], "north", 2).unwrap(),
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
        (session, plies)
    }

    #[test]
    fn setup_over_json_then_play_and_record() {
        let mut session =
            Session::new("field_tactics", r#"{"engineer_long_move": false}"#, 5).unwrap();
        let view = value(&session.view("south").unwrap());
        assert_eq!(view["phase"], "setup");
        assert_eq!(view["variant"], "field_tactics");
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
        let record = value(&session.record().unwrap().unwrap());
        assert_eq!(record["variant"], "field_tactics");
    }

    #[test]
    fn the_combat_chart_has_a_row_per_mobile_piece() {
        let chart = value(&combat_chart("field_tactics").unwrap());
        assert_eq!(chart["variant"], "field_tactics");
        assert_eq!(chart["kinds"].as_array().unwrap().len(), 16);
        let rows = chart["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 14);
        let spy = rows.iter().find(|row| row["attacker"] == "spy").unwrap();
        let kinds = chart["kinds"].as_array().unwrap();
        let against_general = kinds.iter().position(|k| k == "general").unwrap();
        assert_eq!(spy["results"][against_general], "attacker_wins");
        // The Regiment column is live, so the chart leaves it blank.
        let against_flag = kinds.iter().position(|k| k == "flag").unwrap();
        assert!(
            rows.iter()
                .all(|row| row["results"][against_flag].is_null())
        );
        let roster_total: u64 = chart["roster"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["count"].as_u64().unwrap())
            .sum();
        assert_eq!(roster_total, 23);
    }

    #[test]
    fn the_stratego_chart_is_complete_and_carries_the_roster() {
        let chart = value(&combat_chart("stratego").unwrap());
        assert_eq!(chart["variant"], "stratego");
        let kinds = chart["kinds"].as_array().unwrap();
        assert_eq!(kinds.len(), 12);
        let rows = chart["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 10);
        let index = |name: &str| kinds.iter().position(|k| k == name).unwrap();
        let row = |name: &str| rows.iter().find(|r| r["attacker"] == name).unwrap();
        assert_eq!(
            row("st_spy")["results"][index("st_marshal")],
            "attacker_wins"
        );
        assert_eq!(
            row("st_marshal")["results"][index("st_spy")],
            "attacker_wins"
        );
        assert_eq!(
            row("st_marshal")["results"][index("st_bomb")],
            "defender_wins"
        );
        assert_eq!(
            row("st_miner")["results"][index("st_bomb")],
            "attacker_wins"
        );
        assert_eq!(
            row("st_captain")["results"][index("st_captain")],
            "both_removed"
        );
        assert_eq!(
            row("st_scout")["results"][index("st_flag")],
            "attacker_wins"
        );
        let roster = chart["roster"].as_array().unwrap();
        let total: u64 = roster.iter().map(|e| e["count"].as_u64().unwrap()).sum();
        assert_eq!(total, 40);
        let marshal = roster.iter().find(|e| e["kind"] == "st_marshal").unwrap();
        assert_eq!(marshal["rank"], 10);
        let bomb = roster.iter().find(|e| e["kind"] == "st_bomb").unwrap();
        assert!(bomb.get("rank").is_none());
    }

    #[test]
    fn modes_have_their_own_default_rules() {
        let ds = value(&default_rules("field_tactics").unwrap());
        assert_eq!(ds["lateral_movement"], "one_space");
        let st = value(&default_rules("stratego").unwrap());
        assert!(st["idle_plies_draw"].is_null());
        assert!(st.get("lateral_movement").is_none());
        let error = value(&default_rules("checkers").unwrap_err());
        assert_eq!(error["code"], "bad_input");
    }

    #[test]
    fn errors_are_coded_json() {
        let mut session = Session::new("field_tactics", "", 1).unwrap();
        let error = value(&session.setup_place("south", "flag", 0, 0).unwrap_err());
        assert_eq!(error["code"], "outside_your_half");
        let error = value(&session.setup_ready("south").unwrap_err());
        assert_eq!(error["code"], "setup_incomplete");
        let error = value(&session.setup_place("south", "dragon", 7, 0).unwrap_err());
        assert_eq!(error["code"], "unknown_piece");
        let error = value(&session.setup_place("south", "flag", 9, 9).unwrap_err());
        assert_eq!(error["code"], "off_board");
        let error = value(
            &Session::new("field_tactics", r#"{"idle_plies_draw": "x"}"#, 1)
                .err()
                .unwrap(),
        );
        assert_eq!(error["code"], "bad_input");
        // A kind from the other mode is not a kind here.
        let error = value(
            &session
                .setup_place("south", "st_marshal", 7, 0)
                .unwrap_err(),
        );
        assert_eq!(error["code"], "unknown_piece");
    }

    #[test]
    fn hidden_types_stay_hidden_until_the_review_view() {
        let session = started("field_tactics", 9);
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
        let (session, plies) = play_out("field_tactics", ["sergeant", "recruit"]);
        let record = session.record().unwrap().unwrap();
        let replayed = value(&replay_view(&record, plies).unwrap());
        assert_eq!(replayed["phase"], "over");
        assert_eq!(replayed["ply"], plies);
        let halfway = value(&replay_view(&record, plies / 2).unwrap());
        assert_eq!(halfway["phase"], "play");

        let mut bot = BotSession::new("field_tactics", "sergeant", "south", 1).unwrap();
        let off_turn = bot.choose_move(&session.view("north").unwrap());
        // A finished game has no turn, so the bot has nothing to play.
        assert!(matches!(off_turn, Ok(None)));
    }

    #[test]
    fn stratego_hides_enemy_ranks_and_replays_from_its_record() {
        let session = started("stratego", 11);
        let view = value(&session.view("south").unwrap());
        assert_eq!(view["variant"], "stratego");
        assert_eq!(view["phase"], "play");
        assert_eq!(view["turn"], "south");
        let pieces = view["pieces"].as_array().unwrap();
        assert_eq!(pieces.len(), 80);
        let enemy: Vec<&Value> = pieces.iter().filter(|p| p["owner"] == "north").collect();
        assert_eq!(enemy.len(), 40);
        assert!(enemy.iter().all(|p| p["kind"].is_null()));
        let spectator = value(&session.view("spectator").unwrap());
        assert!(
            spectator["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["kind"].is_null())
        );

        let record = session.record().unwrap().unwrap();
        assert_eq!(value(&record)["variant"], "stratego");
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
    fn a_stratego_bot_plays_a_whole_game_and_the_record_replays() {
        let (session, plies) = play_out("stratego", ["general", "recruit"]);
        let record = session.record().unwrap().unwrap();
        let replayed = value(&replay_view(&record, plies).unwrap());
        assert_eq!(replayed["phase"], "over");
        assert_eq!(replayed["ply"], plies);
        assert!(!replayed["result"].is_null());
    }

    #[test]
    fn stratego_moves_and_errors_use_the_same_json_shape() {
        let mut session = started("stratego", 4);
        let view = value(&session.view("south").unwrap());
        let legal = view["legal_moves"].as_array().unwrap();
        assert!(!legal.is_empty());
        let report = value(&session.play("south", &legal[0].to_string()).unwrap());
        assert_eq!(report["mover"], "south");

        let off = r#"{"from":{"row":3,"col":0},"to":{"row":42,"col":0}}"#;
        let error = value(&session.play("north", off).unwrap_err());
        assert_eq!(error["code"], "off_board");
        let wrong = value(
            &session
                .play(
                    "south",
                    r#"{"from":{"row":9,"col":0},"to":{"row":8,"col":0}}"#,
                )
                .unwrap_err(),
        );
        assert_eq!(wrong["code"], "not_your_turn");
        let error = value(&session.setup_place("south", "flag", 0, 0).unwrap_err());
        assert_eq!(error["code"], "unknown_piece");
    }

    #[test]
    fn a_bot_for_one_mode_refuses_the_other_modes_view() {
        let ds = started("field_tactics", 2);
        let mut bot = BotSession::new("stratego", "general", "south", 1).unwrap();
        let error = value(&bot.choose_move(&ds.view("south").unwrap()).unwrap_err());
        assert_eq!(error["code"], "bad_input");
    }

    #[test]
    fn records_without_a_variant_are_field_tactics_games() {
        let session = started("field_tactics", 6);
        let mut record = value(&session.record().unwrap().unwrap());
        record.as_object_mut().unwrap().remove("variant");
        let rebuilt = Session::from_record(&record.to_string(), None).unwrap();
        assert_eq!(
            value(&rebuilt.view("spectator").unwrap())["variant"],
            "field_tactics"
        );
        record["variant"] = Value::String("checkers".into());
        let error = value(
            &Session::from_record(&record.to_string(), None)
                .err()
                .unwrap(),
        );
        assert_eq!(error["code"], "bad_input");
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
