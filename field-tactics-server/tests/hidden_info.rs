//! The security property of the whole service: until a game is over, nothing a
//! player or spectator receives may reveal a piece they are not entitled to see.

mod common;

use common::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Tally {
    views_checked: usize,
    enemy_captures_shown: usize,
    enemy_captures_hidden: usize,
    enemy_pieces_seen: usize,
    placements_seen: usize,
    history_reports: usize,
}

fn has_key(value: &Value, key: &str) -> bool {
    match value {
        Value::Object(map) => map.contains_key(key) || map.values().any(|v| has_key(v, key)),
        Value::Array(items) => items.iter().any(|v| has_key(v, key)),
        _ => false,
    }
}

fn rows_of(player: &str) -> std::ops::RangeInclusive<u64> {
    if player == "south" { 4..=7 } else { 0..=3 }
}

/// Checks every frame one connection received during one game.
fn audit(who: &str, log: &[Value], captured_visible: bool, tokens: &[String], tally: &mut Tally) {
    let viewer = (who != "spectator").then_some(who);
    let over_at = log
        .iter()
        .position(|f| f["type"] == "game_over")
        .unwrap_or_else(|| panic!("{who} never received game_over"));

    for (i, frame) in log.iter().enumerate() {
        let text = frame.to_string();
        for token in tokens {
            assert!(
                !text.contains(token.as_str()),
                "{who} was sent a token: {text}"
            );
        }
        let ty = frame["type"].as_str().expect("typed frame");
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
        }
        if !matches!(ty, "welcome" | "view" | "game_over") {
            assert!(
                frame.get("view").is_none(),
                "{who}: stray view in a {ty} frame"
            );
            continue;
        }
        let view = &frame["view"];
        if view["phase"] == "over" {
            // The final view is revealed, and only ever sent as the game ends.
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

        for bank in ["south", "north"] {
            for piece in view["captured"][bank].as_array().unwrap() {
                let owner = piece["owner"].as_str().unwrap();
                let entitled = captured_visible || Some(owner) == viewer;
                assert_eq!(
                    piece["kind"].is_string(),
                    entitled,
                    "{who}: captured {owner} piece shown wrongly (visible rule: {captured_visible}): {piece}"
                );
                if Some(owner) != viewer {
                    if entitled {
                        tally.enemy_captures_shown += 1;
                    } else {
                        tally.enemy_captures_hidden += 1;
                    }
                }
            }
        }

        for name in ["last_move", "prior_move"] {
            assert!(!has_key(&view[name], "kind"), "{who}: {name} names a kind");
        }
        if let Some(history) = frame.get("history") {
            assert!(
                !has_key(history, "kind"),
                "{who}: history names a kind: {history}"
            );
            tally.history_reports += history.as_array().unwrap().len();
        }
        if let Some(report) = frame.get("report") {
            assert!(
                !has_key(report, "kind"),
                "{who}: report names a kind: {report}"
            );
        }

        match viewer {
            None => {
                assert!(view["your_flag"].is_null());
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
                        tally.placements_seen += 1;
                    }
                } else {
                    assert!(view["setup"].is_null(), "{who}: setup data during play");
                }
            }
        }
    }
}

async fn play_and_audit(captured_visible: bool, seeds: &[u64]) {
    let server = TestServer::start(fast_config()).await;
    let mut tally = Tally::default();
    for &seed in seeds {
        let body = json!({
            "seat": if seed % 2 == 0 { "south" } else { "north" },
            "rules": { "captured_enemy_visible": captured_visible, "idle_plies_draw": 150 },
        });
        let Table {
            mut south,
            mut north,
            south_id,
            north_id,
            code,
        } = server.table(body).await;
        let early = server.spectate(&code, "Early").await;
        let late = server.spectate(&code, "Late").await;
        let mut early_watcher = server.connect(&early).await;
        early_watcher.until("welcome").await;

        // Setup-phase traffic matters too: place one piece by hand, then fill.
        south
            .send(json!({ "type": "setup", "action": "place", "kind": "spy", "row": 6, "col": 1 }))
            .await;
        north.setup("random_fill").await;
        south.setup("random_fill").await;
        south.setup("unready").await;
        north.setup("clear").await;
        let views = start_game(&mut south, &mut north).await;

        let mut late_watcher = server.connect(&late).await;
        late_watcher.until("welcome").await;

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

        let tokens = vec![
            south_id.token.clone(),
            north_id.token.clone(),
            early.token.clone(),
            late.token.clone(),
        ];
        audit("south", &south.log, captured_visible, &tokens, &mut tally);
        audit("north", &north.log, captured_visible, &tokens, &mut tally);
        audit(
            "spectator",
            &early_watcher.log,
            captured_visible,
            &tokens,
            &mut tally,
        );
        audit(
            "spectator",
            &late_watcher.log,
            captured_visible,
            &tokens,
            &mut tally,
        );
    }

    assert!(
        tally.views_checked > 100,
        "too little traffic was audited: {}",
        tally.views_checked
    );
    assert!(tally.enemy_pieces_seen > 0);
    assert!(tally.placements_seen > 0);
    if captured_visible {
        assert!(
            tally.enemy_captures_shown > 0,
            "no captures happened to audit"
        );
        assert_eq!(tally.enemy_captures_hidden, 0);
    } else {
        assert!(
            tally.enemy_captures_hidden > 0,
            "no captures happened to audit"
        );
        assert_eq!(tally.enemy_captures_shown, 0);
    }
}

#[tokio::test]
async fn nothing_leaks_when_captured_pieces_are_face_up() {
    play_and_audit(true, &[1, 2, 3]).await;
}

#[tokio::test]
async fn nothing_leaks_when_captured_pieces_stay_hidden() {
    play_and_audit(false, &[4, 5, 6]).await;
}

#[tokio::test]
async fn the_opponents_setup_never_reaches_the_other_side() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server.table(json!({ "seat": "south" })).await;
    south.setup("random_fill").await;
    let mine = south
        .view_where("south layout", |f| {
            f["view"]["setup"]["yours"]["placements"]
                .as_array()
                .is_some_and(|p| p.len() == 23)
        })
        .await;
    assert_eq!(mine["view"]["setup"]["placed"]["south"], 23);

    // North learns only a count, never where or what.
    let theirs = north
        .view_where("south count", |f| {
            f["view"]["setup"]["placed"]["south"] == 23
        })
        .await;
    assert!(
        theirs["view"]["setup"]["yours"]["placements"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(theirs["view"]["pieces"].as_array().unwrap().is_empty());
    let text = theirs.to_string();
    for placement in mine["view"]["setup"]["yours"]["placements"]
        .as_array()
        .unwrap()
    {
        assert!(
            !text.contains(&placement["pos"].to_string()),
            "a cell of south's layout leaked"
        );
    }
    for frame in &north.log {
        assert!(
            frame["view"]["setup"]["yours"]["placements"]
                .as_array()
                .is_none_or(|p| p
                    .iter()
                    .all(|x| rows_of("north").contains(&x["pos"]["row"].as_u64().unwrap())))
        );
    }
}
