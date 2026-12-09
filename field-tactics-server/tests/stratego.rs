//! The classic Stratego variant over the wire: room creation, piece names,
//! the hidden-information guarantees, and the variant surviving a rematch.

mod common;

use common::*;
use serde_json::{Value, json};

fn place(kind: &str, row: i64, col: i64) -> Value {
    json!({ "type": "setup", "action": "place", "kind": kind, "row": row, "col": col })
}

fn rows_of(player: &str) -> std::ops::RangeInclusive<u64> {
    if player == "south" { 6..=9 } else { 0..=3 }
}

async fn ping_pong(client: &mut Client) {
    client.send(json!({ "type": "ping" })).await;
    client.until("pong").await;
}

fn has_key(value: &Value, key: &str) -> bool {
    match value {
        Value::Object(map) => map.contains_key(key) || map.values().any(|v| has_key(v, key)),
        Value::Array(items) => items.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

/// Collects the path of every named piece type in `value` that the viewer is
/// not entitled to. Allowed: the viewer's own pieces on the board, their own
/// setup (`yours`), the face-up captured banks, and `revealed` lists, which
/// Stratego makes public to everyone.
fn unexpected_kinds(
    value: &Value,
    path: &str,
    viewer: Option<&str>,
    entitled: bool,
    found: &mut Vec<String>,
) {
    match value {
        Value::Object(map) => {
            let mine = matches!(
                (map.get("owner").and_then(Value::as_str), viewer),
                (Some(owner), Some(me)) if owner == me
            );
            let names_a_kind = map.get("kind").is_some_and(|kind| !kind.is_null());
            if names_a_kind && !entitled && !(mine && path.contains("pieces")) {
                found.push(path.to_string());
            }
            for (key, child) in map {
                let child_entitled = entitled
                    || key == "revealed"
                    || key == "captured"
                    || (key == "yours" && viewer.is_some());
                unexpected_kinds(
                    child,
                    &format!("{path}.{key}"),
                    viewer,
                    child_entitled,
                    found,
                );
            }
        }
        Value::Array(items) => {
            for (i, child) in items.iter().enumerate() {
                unexpected_kinds(child, &format!("{path}[{i}]"), viewer, entitled, found);
            }
        }
        _ => {}
    }
}

#[derive(Default)]
struct Tally {
    views_checked: usize,
    enemy_pieces_seen: usize,
    placements_seen: usize,
    reveals_checked: usize,
    fights_seen: usize,
}

/// A `revealed` entry must name a piece that took part in that very move, and
/// the kind it states must be the kind the finished record says it was.
fn check_reveals(who: &str, report: &Value, record: &Value, tally: &mut Tally) {
    if report.is_null() {
        return;
    }
    let revealed = report["revealed"].as_array().expect("revealed list");
    let mut parties = vec![(report["mover"].clone(), report["piece_id"].clone())];
    if report["combat"].is_object() {
        tally.fights_seen += 1;
        for side in ["attacker", "defender"] {
            parties.push((
                report["combat"][side]["owner"].clone(),
                report["combat"][side]["id"].clone(),
            ));
        }
    }
    assert!(revealed.len() <= 2, "{who}: too many reveals: {report}");
    for entry in revealed {
        assert!(
            parties.contains(&(entry["owner"].clone(), entry["id"].clone())),
            "{who}: revealed a piece that was not in the move: {report}"
        );
        let owner = entry["owner"].as_str().unwrap();
        let layout = record["layouts"][owner].as_array().unwrap();
        let truth = layout
            .iter()
            .find(|p| p["id"] == entry["id"])
            .unwrap_or_else(|| panic!("{who}: revealed an unknown piece: {entry}"));
        assert_eq!(truth["kind"], entry["kind"], "{who}: wrong revealed kind");
        tally.reveals_checked += 1;
    }
}

/// Checks every frame one connection received during one Stratego game.
fn audit(who: &str, log: &[Value], tokens: &[String], tally: &mut Tally) {
    let viewer = (who != "spectator").then_some(who);
    let over_at = log
        .iter()
        .position(|f| f["type"] == "game_over")
        .unwrap_or_else(|| panic!("{who} never received game_over"));
    let record = &log[over_at]["record"];
    assert_eq!(record["variant"], "stratego");

    for (i, frame) in log.iter().enumerate() {
        let text = frame.to_string();
        for token in tokens {
            assert!(
                !text.contains(token.as_str()),
                "{who} was sent a token: {text}"
            );
        }
        let ty = frame["type"].as_str().expect("typed frame");
        let over_view = frame["view"]["phase"] == "over";
        if i < over_at {
            assert!(
                frame.get("record").is_none(),
                "{who}: record before game_over"
            );
            for key in ["layouts", "actions", "seed"] {
                assert!(
                    !has_key(frame, key),
                    "{who}: `{key}` before game_over: {text}"
                );
            }
            // The final, revealed view is sent as the game ends; every earlier
            // frame is held to the rules of an unfinished game.
            if !over_view {
                let mut found = Vec::new();
                unexpected_kinds(frame, "frame", viewer, false, &mut found);
                assert!(
                    found.is_empty(),
                    "{who} was sent piece types it may not see at {found:?}: {text}"
                );
            }
        }
        if !matches!(ty, "welcome" | "view" | "game_over") {
            assert!(
                frame.get("view").is_none(),
                "{who}: stray view in a {ty} frame"
            );
            continue;
        }
        let view = &frame["view"];
        assert_eq!(view["variant"], "stratego", "{who}: wrong variant");
        if view["phase"] == "over" {
            assert!(
                i + 1 >= over_at,
                "{who}: a revealed view came early: {text}"
            );
            continue;
        }
        assert!(i < over_at, "{who}: game_over must close the game");
        tally.views_checked += 1;
        assert_eq!(view["viewer"], json!(viewer), "{who}: wrong viewer");

        for piece in view["pieces"].as_array().unwrap() {
            if Some(piece["owner"].as_str().unwrap()) == viewer {
                assert!(piece["kind"].is_string(), "{who} cannot see its own piece");
            } else {
                assert!(piece["kind"].is_null(), "{who} sees an enemy kind: {piece}");
                tally.enemy_pieces_seen += 1;
            }
        }

        if let Some(report) = frame.get("report") {
            check_reveals(who, report, record, tally);
        }
        for name in ["last_move", "prior_move"] {
            check_reveals(who, &view[name], record, tally);
        }

        match viewer {
            None => {
                assert!(view["legal_moves"].as_array().unwrap().is_empty());
                assert!(view["setup"]["yours"].is_null());
            }
            Some(me) => {
                if view["turn"] != me {
                    assert!(view["legal_moves"].as_array().unwrap().is_empty());
                }
                if view["phase"] == "setup" {
                    assert!(view["pieces"].as_array().unwrap().is_empty());
                    for placement in view["setup"]["yours"]["placements"].as_array().unwrap() {
                        let row = placement["pos"]["row"].as_u64().unwrap();
                        assert!(
                            rows_of(me).contains(&row),
                            "{who} was sent a foreign placement"
                        );
                        assert!(
                            placement["kind"].as_str().unwrap().starts_with("st_"),
                            "{who}: not a Stratego piece: {placement}"
                        );
                        tally.placements_seen += 1;
                    }
                } else {
                    assert!(view["setup"].is_null(), "{who}: setup data during play");
                }
            }
        }
    }
}

#[tokio::test]
async fn nothing_leaks_during_a_stratego_game() {
    let server = TestServer::start(fast_config()).await;
    let mut tally = Tally::default();
    for seed in [11_u64, 12, 13] {
        let Table {
            mut south,
            mut north,
            south_id,
            north_id,
            code,
        } = server
            .table(json!({
                "variant": "stratego",
                "seat": if seed % 2 == 0 { "south" } else { "north" },
                "rules": { "idle_plies_draw": 60 },
            }))
            .await;
        let early = server.spectate(&code, "Early").await;
        let late = server.spectate(&code, "Late").await;
        let mut early_watcher = server.connect(&early).await;
        let welcome = early_watcher.until("welcome").await;
        assert_eq!(welcome["room"]["variant"], "stratego");
        assert_eq!(welcome["view"]["variant"], "stratego");

        // Setup-phase traffic matters too: place one piece by hand, then fill.
        south
            .send(
                json!({ "type": "setup", "action": "place", "kind": "st_spy", "row": 6, "col": 1 }),
            )
            .await;
        north.setup("random_fill").await;
        south.setup("random_fill").await;
        south.setup("unready").await;
        north.setup("clear").await;
        let views = start_game(&mut south, &mut north).await;
        for view in [&views.0, &views.1] {
            assert_eq!(view["view"]["variant"], "stratego");
            assert_eq!(view["view"]["pieces"].as_array().unwrap().len(), 80);
            assert_eq!(view["view"]["turn"], "south", "red moves first");
        }

        let mut late_watcher = server.connect(&late).await;
        let welcome = late_watcher.until("welcome").await;
        assert!(
            welcome["view"]["pieces"]
                .as_array()
                .unwrap()
                .iter()
                .all(|p| p["kind"].is_null()),
            "a spectator was shown a piece type"
        );

        let mut rng = Rng::new(seed);
        let over = play_out(
            &mut south,
            &mut north,
            &mut [&mut early_watcher, &mut late_watcher],
            views,
            &mut rng,
        )
        .await;
        assert_eq!(over["view"]["phase"], "over");
        assert_eq!(over["record"]["variant"], "stratego");

        let tokens = vec![
            south_id.token.clone(),
            north_id.token.clone(),
            early.token.clone(),
            late.token.clone(),
        ];
        audit("south", &south.log, &tokens, &mut tally);
        audit("north", &north.log, &tokens, &mut tally);
        audit("spectator", &early_watcher.log, &tokens, &mut tally);
        audit("spectator", &late_watcher.log, &tokens, &mut tally);
    }

    assert!(
        tally.views_checked > 100,
        "too little traffic was audited: {}",
        tally.views_checked
    );
    assert!(tally.enemy_pieces_seen > 0);
    assert!(tally.placements_seen > 0);
    assert!(tally.fights_seen > 0, "no fights happened to audit");
    assert!(tally.reveals_checked > 0, "no reveals happened to audit");
}

#[tokio::test]
async fn resigning_a_stratego_game_reveals_every_piece() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server
        .table(json!({ "variant": "stratego", "seat": "north" }))
        .await;
    let watcher = server.spectate(&code, "Watcher").await;
    let mut spectator = server.connect(&watcher).await;
    spectator.until("welcome").await;

    let views = start_game(&mut south, &mut north).await;
    let mut rng = Rng::new(5);
    play_plies(
        &mut south,
        &mut north,
        &mut [&mut spectator],
        views,
        &mut rng,
        6,
    )
    .await;

    south.send(json!({ "type": "resign" })).await;
    for client in [&mut south, &mut north, &mut spectator] {
        let over = client.until("game_over").await;
        assert_eq!(over["result"]["winner"], "north");
        assert_eq!(over["result"]["reason"], "resigned");
        assert_eq!(over["record"]["variant"], "stratego");
        assert_eq!(over["view"]["variant"], "stratego");
        assert_eq!(over["view"]["phase"], "over");

        let record = &over["record"];
        let pieces = over["view"]["pieces"].as_array().unwrap();
        assert!(!pieces.is_empty());
        for piece in pieces {
            let kind = piece["kind"]
                .as_str()
                .unwrap_or_else(|| panic!("a piece stayed hidden at the end: {piece}"));
            assert!(kind.starts_with("st_"));
            let layout = record["layouts"][piece["owner"].as_str().unwrap()]
                .as_array()
                .unwrap();
            let truth = layout.iter().find(|p| p["id"] == piece["id"]).unwrap();
            assert_eq!(truth["kind"], piece["kind"]);
        }
        for side in ["south", "north"] {
            assert_eq!(record["layouts"][side].as_array().unwrap().len(), 40);
        }
    }

    south.send(json!({ "type": "resign" })).await;
    south.expect_error("wrong_phase").await;
    ping_pong(&mut south).await;
}

#[tokio::test]
async fn a_rematch_keeps_the_variant_and_its_rules() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server
        .table(json!({ "variant": "stratego", "rules": { "idle_plies_draw": 77 } }))
        .await;
    start_game(&mut south, &mut north).await;
    south.send(json!({ "type": "resign" })).await;
    south.until("game_over").await;
    north.until("game_over").await;

    south.send(json!({ "type": "rematch" })).await;
    north.send(json!({ "type": "rematch" })).await;
    for client in [&mut south, &mut north] {
        let view = client.view_where("game 2", |f| f["game"] == 2).await;
        assert_eq!(view["view"]["variant"], "stratego");
        assert_eq!(view["view"]["phase"], "setup");
        assert_eq!(view["view"]["rules"]["idle_plies_draw"], 77);
        let room = client.room_where(|r| r["games"] == 2).await;
        assert_eq!(room["room"]["variant"], "stratego");
        assert_eq!(room["room"]["rules"], json!({ "idle_plies_draw": 77 }));
    }
    // The new game is a real Stratego game: 40 pieces a side.
    let (south_view, _) = start_game(&mut south, &mut north).await;
    assert_eq!(south_view["view"]["pieces"].as_array().unwrap().len(), 80);
}

#[tokio::test]
async fn stratego_setup_only_accepts_stratego_pieces_on_the_board() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server
        .table(json!({ "variant": "stratego", "seat": "south" }))
        .await;

    // Pieces of the other game, and names that are no piece at all.
    for kind in ["flag", "spy", "dragon", "", "ST_SCOUT"] {
        south.send(place(kind, 6, 0)).await;
        let error = south.expect_error("bad_input").await;
        assert!(error["message"].as_str().is_some_and(|m| !m.is_empty()));
    }
    // Off the 10x10 board, including numbers that are not bytes.
    for (row, col) in [(10, 0), (6, 10), (99, 99), (-1, 0), (6, 100_000)] {
        south.send(place("st_scout", row, col)).await;
        south.expect_error("bad_input").await;
    }
    // The other player's half is not yours.
    south.send(place("st_scout", 3, 0)).await;
    south.expect_error("outside_your_half").await;
    north.send(place("st_scout", 6, 0)).await;
    north.expect_error("outside_your_half").await;
    // The mistakes never closed the socket, and nothing was placed.
    ping_pong(&mut south).await;
    ping_pong(&mut north).await;

    south.send(place("st_scout", 6, 0)).await;
    let view = south
        .view_where("one placement", |f| {
            f["view"]["setup"]["yours"]["placements"]
                .as_array()
                .is_some_and(|p| p.len() == 1)
        })
        .await;
    let placement = &view["view"]["setup"]["yours"]["placements"][0];
    assert_eq!(placement["kind"], "st_scout");
    assert_eq!(view["view"]["setup"]["placed"]["south"], 1);
    south.send(place("st_scout", 6, 0)).await;
    south.expect_error("cell_occupied").await;

    north.send(place("st_flag", 0, 9)).await;
    north
        .view_where("north placement", |f| {
            f["view"]["setup"]["placed"]["north"] == 1
        })
        .await;

    // Moves off the board are bad input too, not a crash.
    south.setup("random_fill").await;
    south.setup("ready").await;
    north.setup("random_fill").await;
    north.setup("ready").await;
    south.view_in_phase("play").await;
    south
        .send(json!({ "type": "move", "from": {"row": 10, "col": 0}, "to": {"row": 9, "col": 0} }))
        .await;
    south.expect_error("bad_input").await;
    ping_pong(&mut south).await;
}

#[tokio::test]
async fn a_field_tactics_room_behaves_as_before() {
    let server = TestServer::start(fast_config()).await;

    // No variant means the original game; naming it is the same thing.
    for body in [
        json!({ "name": "Ada", "seat": "south" }),
        json!({ "name": "Ada", "seat": "south", "variant": "field_tactics" }),
    ] {
        let (status, created) = server.post("/api/rooms", &body).await;
        assert_eq!(status, 201, "{created}");
        assert_eq!(created["room"]["variant"], "field_tactics");
        assert_eq!(created["room"]["rules"]["captured_enemy_visible"], true);
        assert!(created["room"]["rules"]["idle_plies_draw"].is_number());
    }

    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server.table(json!({ "seat": "south" })).await;
    let (status, summary) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(status, 200);
    assert_eq!(summary["variant"], "field_tactics");

    // Stratego pieces are not part of this game, and the board is still 8x6.
    south.send(place("st_scout", 5, 0)).await;
    south.expect_error("bad_input").await;
    south.send(place("general", 8, 0)).await;
    south.expect_error("bad_input").await;
    south.send(place("general", 5, 6)).await;
    south.expect_error("bad_input").await;

    let (south_view, north_view) = start_game(&mut south, &mut north).await;
    for view in [&south_view, &north_view] {
        assert_eq!(view["view"]["variant"], "field_tactics");
        assert_eq!(view["view"]["pieces"].as_array().unwrap().len(), 46);
    }
    for piece in south_view["view"]["pieces"].as_array().unwrap() {
        if piece["owner"] == "south" {
            assert!(!piece["kind"].as_str().unwrap().starts_with("st_"));
        }
    }
}

#[tokio::test]
async fn the_variant_and_rules_are_chosen_when_the_room_is_created() {
    let server = TestServer::start(fast_config()).await;

    let (status, created) = server
        .post(
            "/api/rooms",
            &json!({ "name": "Ada", "variant": "stratego", "seat": "north" }),
        )
        .await;
    assert_eq!(status, 201, "{created}");
    assert_eq!(created["seat"], "north");
    assert_eq!(created["room"]["variant"], "stratego");
    assert_eq!(created["room"]["rules"], json!({ "idle_plies_draw": null }));
    let code = created["code"].as_str().unwrap();

    let (status, summary) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(status, 200);
    assert_eq!(summary["variant"], "stratego");
    let (status, joined) = server
        .post(&format!("/api/rooms/{code}/join"), &json!({ "name": "Bo" }))
        .await;
    assert_eq!(status, 200);
    assert_eq!(joined["room"]["variant"], "stratego");
    let (status, watched) = server
        .post(
            &format!("/api/rooms/{code}/spectate"),
            &json!({ "name": "Cy" }),
        )
        .await;
    assert_eq!(status, 200);
    assert_eq!(watched["room"]["variant"], "stratego");

    // The idle draw is the one Stratego option, off unless a room asks for it;
    // fields of the other game's rules are ignored rather than echoed back.
    let (status, custom) = server
        .post(
            "/api/rooms",
            &json!({
                "variant": "stratego",
                "rules": { "idle_plies_draw": 60, "captured_enemy_visible": false },
            }),
        )
        .await;
    assert_eq!(status, 201, "{custom}");
    assert_eq!(custom["room"]["rules"], json!({ "idle_plies_draw": 60 }));

    let (status, none) = server
        .post(
            "/api/rooms",
            &json!({ "variant": "stratego", "rules": { "idle_plies_draw": 0 } }),
        )
        .await;
    assert_eq!((status, &none["code"]), (400, &json!("bad_rules")));

    let (_, meta) = server.get("/api/meta").await;
    assert_eq!(meta["variants"], json!(["field_tactics", "stratego"]));
}

#[tokio::test]
async fn an_unknown_variant_is_rejected_and_creates_no_room() {
    let server = TestServer::start(fast_config()).await;
    for variant in ["chess", "", "Stratego", "st_scout"] {
        let (status, body) = server
            .post("/api/rooms", &json!({ "name": "Ada", "variant": variant }))
            .await;
        assert_eq!(
            (status, &body["code"]),
            (400, &json!("bad_input")),
            "{variant}: {body}"
        );
    }
    // Not even a string.
    let (status, body) = server
        .post("/api/rooms", &json!({ "name": "Ada", "variant": 7 }))
        .await;
    assert_eq!((status, &body["code"]), (400, &json!("bad_request")));
    assert_eq!(server.state.room_count(), 0);
}
