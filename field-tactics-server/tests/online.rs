//! REST and WebSocket behaviour over real sockets.

mod common;

use std::time::Duration;

use common::*;
use field_tactics_server::Config;
use serde_json::{Value, json};

const CODE_ALPHABET: &str = "ABCDEFGHJKMNPQRSTUVWXYZ23456789";

fn millis(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn own_piece_count(view: &Value, owner: &str) -> usize {
    view["pieces"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["owner"] == owner && !p["kind"].is_null())
        .count()
}

async fn ping_pong(client: &mut Client) {
    client.send(json!({ "type": "ping" })).await;
    client.until("pong").await;
}

const VARIANTS: [&str; 2] = ["field_tactics", "stratego"];

fn game_over_seen(client: &Client) -> bool {
    client
        .log
        .iter()
        .any(|f| f["type"] == "game_over" || f["view"]["phase"] == "over")
}

#[tokio::test]
async fn rooms_can_be_created_joined_and_watched() {
    let server = TestServer::start(fast_config()).await;
    let body = json!({ "name": "  Ann\u{7} the   Great  ", "seat": "north" });
    let (status, created) = server.post("/api/rooms", &body).await;
    assert_eq!(status, 201, "{created}");
    let code = created["code"].as_str().unwrap().to_string();
    assert_eq!(code.len(), 5);
    assert!(code.chars().all(|c| CODE_ALPHABET.contains(c)));
    assert_eq!(created["token"].as_str().unwrap().len(), 48);
    assert_eq!(created["seat"], "north");
    assert_eq!(created["room"]["phase"], "waiting");
    assert_eq!(created["room"]["names"]["north"], "Ann the Great");
    assert!(created["room"]["names"]["south"].is_null());
    assert!(created["room"]["timer_seconds"].is_null());

    let (status, room) = server
        .get(&format!("/api/rooms/{}", code.to_lowercase()))
        .await;
    assert_eq!(status, 200);
    assert_eq!(room["code"], code.as_str());
    assert!(room.get("token").is_none());

    let joined = server.join(&code, "Bo").await;
    assert_eq!(joined.seat, "south");
    assert_ne!(joined.token, created["token"].as_str().unwrap());
    let (_, room) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(room["phase"], "setup");
    assert_eq!(room["names"]["south"], "Bo");

    let (status, full) = server
        .post(&format!("/api/rooms/{code}/join"), &json!({ "name": "Cy" }))
        .await;
    assert_eq!((status, &full["code"]), (409, &json!("room_full")));

    let watcher = server.spectate(&code, "Dee").await;
    assert_eq!(watcher.token.len(), 48);
    assert_ne!(watcher.token, joined.token);

    let (status, missing) = server.get("/api/rooms/ZZZZZ").await;
    assert_eq!((status, &missing["code"]), (404, &json!("room_not_found")));
    let (status, _) = server
        .post("/api/rooms/ZZZZZ/join", &json!({ "name": "x" }))
        .await;
    assert_eq!(status, 404);
    let (status, _) = server
        .post("/api/rooms/ZZZZZ/spectate", &json!({ "name": "x" }))
        .await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn create_requests_are_validated() {
    let server = TestServer::start(fast_config()).await;
    let cases = [
        (json!({ "seat": "middle" }), "bad_seat"),
        (
            json!({ "rules": { "engineer_long_move": "yes" } }),
            "bad_rules",
        ),
        (json!({ "rules": { "idle_plies_draw": 0 } }), "bad_rules"),
        (json!({ "timer_seconds": 7 }), "bad_timer"),
    ];
    for (body, code) in cases {
        let (status, error) = server.post("/api/rooms", &body).await;
        assert_eq!((status, &error["code"]), (400, &json!(code)), "{body}");
    }
    let (status, error) = server
        .post_text("/api/rooms", "{not json".to_string())
        .await;
    assert_eq!((status, &error["code"]), (400, &json!("bad_request")));
    let (status, error) = server
        .post_text(
            "/api/rooms",
            format!("{{\"name\":\"{}\"}}", "x".repeat(20_000)),
        )
        .await;
    assert_eq!((status, &error["code"]), (413, &json!("too_large")));
    assert_eq!(server.state.room_count(), 0);

    // An empty body and a partial rule set fall back to the defaults.
    let (status, room) = server.post_text("/api/rooms", String::new()).await;
    assert_eq!(status, 201);
    assert!(room["seat"] == "south" || room["seat"] == "north");
    assert_eq!(
        room["room"]["names"][room["seat"].as_str().unwrap()],
        "Player"
    );
    let body = json!({
        "name": "N".repeat(100),
        "seat": "south",
        "rules": { "captured_enemy_visible": false },
        "timer_seconds": 60,
    });
    let (status, room) = server.post("/api/rooms", &body).await;
    assert_eq!(status, 201);
    assert_eq!(room["room"]["rules"]["captured_enemy_visible"], false);
    assert_eq!(room["room"]["rules"]["engineer_long_move"], true);
    assert_eq!(room["room"]["timer_seconds"], 60);
    assert_eq!(
        room["room"]["names"]["south"]
            .as_str()
            .unwrap()
            .chars()
            .count(),
        24
    );
}

#[tokio::test]
async fn the_room_cap_holds_and_unused_rooms_expire() {
    let config = Config {
        max_rooms: 2,
        room_unclaimed: millis(300),
        tick_interval: millis(25),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let first = server.create(json!({})).await;
    server.create(json!({})).await;
    let (status, error) = server.post("/api/rooms", &json!({})).await;
    assert_eq!((status, &error["code"]), (503, &json!("server_full")));

    tokio::time::sleep(millis(900)).await;
    let (status, _) = server.get(&format!("/api/rooms/{}", first.code)).await;
    assert_eq!(status, 404, "a room nobody connected to should expire");
    assert_eq!(server.state.room_count(), 0);
    server.create(json!({})).await;
    let (_, health) = server.get("/api/health").await;
    assert_eq!(health["rooms"], 1);
}

#[tokio::test]
async fn sockets_get_a_welcome_and_hear_about_the_room() {
    let server = TestServer::start(fast_config()).await;
    let creator = server
        .create(json!({ "name": "Ann", "seat": "south" }))
        .await;
    let mut south = server.connect(&creator).await;
    let welcome = south.frame().await;
    assert_eq!(welcome["type"], "welcome");
    assert_eq!(welcome["role"], "south");
    assert_eq!(welcome["room"]["phase"], "waiting");
    assert_eq!(welcome["view"]["phase"], "setup");
    assert_eq!(welcome["view"]["viewer"], "south");
    assert!(
        welcome["view"]["setup"]["yours"]["placements"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(welcome.get("record").is_none());

    let joiner = server.join(&creator.code, "Bo").await;
    let room = south.until("room").await;
    assert_eq!(room["room"]["names"]["north"], "Bo");
    assert_eq!(room["room"]["phase"], "setup");

    let mut north = server.connect(&joiner).await;
    assert_eq!(north.until("welcome").await["role"], "north");
    let room = south.until("room").await;
    assert_eq!(room["room"]["connected"]["north"], true);

    let watcher = server.spectate(&creator.code, "Dee").await;
    let mut spectator = server.connect(&watcher).await;
    let welcome = spectator.until("welcome").await;
    assert_eq!(welcome["role"], "spectator");
    assert!(welcome["view"]["viewer"].is_null());
    assert!(welcome["view"]["setup"]["yours"].is_null());
    assert_eq!(
        south.room_where(|r| r["spectators"] == 1).await["room"]["spectators"],
        1
    );

    ping_pong(&mut spectator).await;
}

#[tokio::test]
async fn bad_credentials_are_refused_over_the_socket() {
    let server = TestServer::start(fast_config()).await;
    let creator = server.create(json!({})).await;

    let mut stranger = server.connect_raw(&creator.code, "not-a-token").await;
    stranger.expect_error("bad_token").await;
    assert_eq!(stranger.expect_close().await, 4401);

    let mut nameless = server.connect_raw(&creator.code, "").await;
    nameless.expect_error("bad_token").await;
    assert_eq!(nameless.expect_close().await, 4401);

    let mut lost = server.connect_raw("ZZZZZ", &creator.token).await;
    lost.expect_error("room_not_found").await;
    assert_eq!(lost.expect_close().await, 4404);
    assert_eq!(server.state.connection_count(), 0);
}

#[tokio::test]
async fn a_full_game_runs_over_sockets_and_a_rematch_follows() {
    let server = TestServer::start(fast_config()).await;
    let table = server
        .table(json!({ "seat": "south", "rules": { "idle_plies_draw": 60 } }))
        .await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = table;
    let watcher = server.spectate(&code, "Dee").await;
    let mut spectator = server.connect(&watcher).await;
    spectator.until("welcome").await;

    let first_views = start_game(&mut south, &mut north).await;
    assert_eq!(own_piece_count(&first_views.0["view"], "south"), 23);
    assert_eq!(own_piece_count(&first_views.0["view"], "north"), 0);
    let (_, room) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(room["phase"], "play");

    let mut rng = Rng::new(7);
    let over = play_out(
        &mut south,
        &mut north,
        &mut [&mut spectator],
        first_views,
        &mut rng,
    )
    .await;
    assert_eq!(over["game"], 1);
    assert!(over["result"]["reason"].is_string());
    assert_eq!(over["view"]["phase"], "over");
    assert_eq!(
        over["record"]["layouts"]["south"].as_array().unwrap().len(),
        23
    );
    assert_eq!(
        over["record"]["layouts"]["north"].as_array().unwrap().len(),
        23
    );
    assert!(!over["record"]["actions"].as_array().unwrap().is_empty());
    assert!(
        over["view"]["pieces"]
            .as_array()
            .unwrap()
            .iter()
            .all(|p| !p["kind"].is_null())
    );
    let (_, room) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(room["phase"], "over");

    // Moves after the end are refused without closing the socket.
    south
        .send(json!({ "type": "move", "from": {"row": 5, "col": 0}, "to": {"row": 4, "col": 0} }))
        .await;
    south.expect_error("wrong_phase").await;

    spectator.send(json!({ "type": "rematch" })).await;
    spectator.expect_error("not_a_player").await;

    south.send(json!({ "type": "rematch" })).await;
    let room = north.room_where(|r| r["rematch"]["south"] == true).await;
    assert_eq!(room["room"]["rematch"]["north"], false);
    assert_eq!(room["room"]["games"], 1);
    north.send(json!({ "type": "rematch", "vote": true })).await;
    for client in [&mut south, &mut north, &mut spectator] {
        let view = client.view_where("game 2", |f| f["game"] == 2).await;
        assert_eq!(view["view"]["phase"], "setup");
        assert_eq!(view["view"]["ply"], 0);
    }
    let room = south.room_where(|r| r["games"] == 2).await;
    assert_eq!(room["room"]["phase"], "setup");
    assert_eq!(
        room["room"]["rematch"],
        json!({ "south": false, "north": false })
    );
}

#[tokio::test]
async fn resigning_ends_the_game() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server.table(json!({ "seat": "north" })).await;
    start_game(&mut south, &mut north).await;
    south.send(json!({ "type": "resign" })).await;
    for client in [&mut south, &mut north] {
        let over = client.until("game_over").await;
        assert_eq!(over["result"]["winner"], "north");
        assert_eq!(over["result"]["reason"], "resigned");
        assert!(over["record"].is_object());
    }
    // A second resignation is an error, not a crash.
    south.send(json!({ "type": "resign" })).await;
    south.expect_error("wrong_phase").await;
    ping_pong(&mut south).await;
}

#[tokio::test]
async fn setup_mistakes_come_back_as_coded_errors() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server.table(json!({ "seat": "south" })).await;
    south
        .send(json!({ "type": "setup", "action": "ready" }))
        .await;
    south.expect_error("setup_incomplete").await;
    south
        .send(json!({ "type": "move", "from": {"row": 5, "col": 0}, "to": {"row": 4, "col": 0} }))
        .await;
    south.expect_error("wrong_phase").await;
    // Placing into the other side's rows is refused.
    north
        .send(json!({ "type": "setup", "action": "place", "kind": "general", "row": 7, "col": 0 }))
        .await;
    north.expect_error("outside_your_half").await;
    north
        .send(json!({ "type": "setup", "action": "place", "kind": "general", "row": 99, "col": 0 }))
        .await;
    north.expect_error("bad_input").await;
    north
        .send(json!({ "type": "setup", "action": "place", "row": 1, "col": 0 }))
        .await;
    north.expect_error("bad_input").await;
    ping_pong(&mut north).await;
}

#[tokio::test]
async fn a_player_can_reconnect_with_the_same_token() {
    let server = TestServer::start(fast_config()).await;
    let table = server
        .table(json!({ "seat": "south", "rules": { "idle_plies_draw": 60 } }))
        .await;
    let Table {
        mut south,
        mut north,
        north_id,
        code,
        ..
    } = table;
    start_game(&mut south, &mut north).await;
    north.leave().await;
    let room = south.room_where(|r| r["connected"]["north"] == false).await;
    assert_eq!(room["room"]["phase"], "play");
    assert!(room["room"]["abandon"]["player"] == "north");
    let (_, summary) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(
        summary["connected"],
        json!({ "south": true, "north": false })
    );

    let mut north = server.connect(&north_id).await;
    let welcome = north.until("welcome").await;
    assert_eq!(welcome["role"], "north");
    assert_eq!(welcome["view"]["phase"], "play");
    assert_eq!(own_piece_count(&welcome["view"], "north"), 23);
    assert_eq!(own_piece_count(&welcome["view"], "south"), 0);
    let room = south.room_where(|r| r["connected"]["north"] == true).await;
    assert!(room["room"]["abandon"].is_null());

    // A second socket with the same token takes over; the first is told.
    let mut newer = server.connect(&north_id).await;
    newer.until("welcome").await;
    assert_eq!(north.expect_close().await, 4409);

    // The game carries on from where it was, all the way to the end.
    let south_view = south
        .log
        .iter()
        .rev()
        .find(|f| f["type"] == "view")
        .cloned()
        .unwrap();
    let north_view = newer.log.last().cloned().unwrap();
    assert_eq!(north_view["type"], "welcome");
    let mut rng = Rng::new(11);
    let over = play_out(
        &mut south,
        &mut newer,
        &mut [],
        (south_view, north_view),
        &mut rng,
    )
    .await;
    assert_eq!(over["view"]["phase"], "over");
}

#[tokio::test]
async fn the_turn_timer_forfeits_a_slow_player() {
    let config = Config {
        timer_options: vec![1],
        timer_unit: millis(300),
        tick_interval: millis(20),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server
        .table(json!({ "seat": "south", "timer_seconds": 1 }))
        .await;

    // The clock does not run during setup.
    south.drain(millis(700)).await;
    assert!(south.log.iter().all(|f| f["type"] != "game_over"));

    let (south_view, _) = start_game(&mut south, &mut north).await;
    let on_turn = south_view["view"]["turn"].as_str().unwrap().to_string();
    assert_eq!(south_view["deadline"]["player"], on_turn.as_str());
    let left = south_view["deadline"]["remaining_ms"].as_u64().unwrap();
    assert!((1..=300).contains(&left), "remaining_ms was {left}");

    let over = south.until("game_over").await;
    let winner = if on_turn == "south" { "north" } else { "south" };
    assert_eq!(over["result"]["winner"], winner);
    assert_eq!(over["result"]["reason"], "timeout");
    north.until("game_over").await;
}

#[tokio::test]
async fn a_seat_left_empty_during_play_is_forfeited() {
    let config = Config {
        abandon_after: millis(300),
        tick_interval: millis(20),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server.table(json!({ "seat": "south" })).await;
    start_game(&mut south, &mut north).await;
    north.leave().await;
    let room = south
        .room_where(|r| r["abandon"]["player"] == "north")
        .await;
    assert!(room["room"]["abandon"]["remaining_ms"].as_u64().unwrap() <= 300);
    let over = south.until("game_over").await;
    assert_eq!(over["result"]["winner"], "south");
    assert_eq!(over["result"]["reason"], "timeout");
    let (_, summary) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(summary["phase"], "over");
}

#[tokio::test]
async fn a_dropped_player_gets_the_same_game_back_in_either_variant() {
    let config = Config {
        abandon_after: millis(2000),
        tick_interval: millis(20),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    for variant in VARIANTS {
        let Table {
            mut south,
            mut north,
            north_id,
            code,
            ..
        } = server
            .table(json!({ "variant": variant, "seat": "south" }))
            .await;
        let first_views = start_game(&mut south, &mut north).await;
        let mut rng = Rng::new(5);
        let (south_view, north_view) =
            play_plies(&mut south, &mut north, &mut [], first_views, &mut rng, 6).await;

        north.leave().await;
        let room = south.room_where(|r| r["connected"]["north"] == false).await;
        assert_eq!(room["room"]["phase"], "play", "{variant}");
        assert_eq!(room["room"]["abandon"]["player"], "north", "{variant}");
        south.drain(millis(400)).await;
        assert!(
            !game_over_seen(&south),
            "{variant}: the drop ended the game"
        );

        let mut north = server.connect(&north_id).await;
        let welcome = north.until("welcome").await;
        assert_eq!(welcome["role"], "north", "{variant}");
        assert_eq!(
            welcome["view"], north_view["view"],
            "{variant}: the game changed while north was away"
        );
        south
            .room_where(|r| r["connected"]["north"] == true && r["abandon"].is_null())
            .await;

        // Past the deadline the drop would have had: coming back cancelled it.
        south.drain(millis(2000)).await;
        assert!(
            !game_over_seen(&south),
            "{variant}: forfeited after returning"
        );
        let (_, summary) = server.get(&format!("/api/rooms/{code}")).await;
        assert_eq!(summary["phase"], "play", "{variant}");

        play_plies(
            &mut south,
            &mut north,
            &mut [],
            (south_view, welcome),
            &mut rng,
            4,
        )
        .await;
    }
}

#[tokio::test]
async fn dropping_out_during_setup_forfeits_nothing_and_keeps_the_layout() {
    let config = Config {
        abandon_after: millis(200),
        tick_interval: millis(20),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    for variant in VARIANTS {
        let Table {
            mut south,
            mut north,
            north_id,
            ..
        } = server
            .table(json!({ "variant": variant, "seat": "south" }))
            .await;
        north.setup("random_fill").await;
        let filled = north
            .view_where("north's layout", |f| {
                f["view"]["setup"]["yours"]["placements"]
                    .as_array()
                    .is_some_and(|p| !p.is_empty())
            })
            .await;

        north.leave().await;
        let room = south.room_where(|r| r["connected"]["north"] == false).await;
        assert_eq!(room["room"]["phase"], "setup", "{variant}");
        assert!(room["room"]["abandon"].is_null(), "{variant}");
        // Longer than the abandon window, which only applies during play.
        south.drain(millis(600)).await;
        assert!(!game_over_seen(&south), "{variant}");

        let mut north = server.connect(&north_id).await;
        let welcome = north.until("welcome").await;
        assert_eq!(welcome["role"], "north", "{variant}");
        assert_eq!(welcome["view"], filled["view"], "{variant}: setup was lost");
        south.setup("random_fill").await;
        south.setup("ready").await;
        north.setup("ready").await;
        south.view_in_phase("play").await;
        north.view_in_phase("play").await;
    }
}

#[tokio::test]
async fn oversized_and_malformed_messages_are_handled() {
    let config = Config {
        max_message_bytes: 256,
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let creator = server.create(json!({})).await;

    let mut client = server.connect(&creator).await;
    client.until("welcome").await;
    ping_pong(&mut client).await;
    let off_board =
        json!({ "type": "move", "from": {"row": -1, "col": 99}, "to": {"row": 0, "col": 0} });
    client.send(off_board).await;
    client.expect_error("bad_input").await;
    client.send_text("not json".to_string()).await;
    client.expect_error("bad_message").await;
    client.send_text(r#"{"type":"fly"}"#.to_string()).await;
    client.expect_error("bad_message").await;
    client
        .send_text(r#"{"type":"setup","action":"explode"}"#.to_string())
        .await;
    client.expect_error("bad_message").await;
    client
        .send_text(
            r#"{"type":"move","from":{"row":1e30,"col":0},"to":{"row":0,"col":0}}"#.to_string(),
        )
        .await;
    client.expect_error("bad_message").await;
    // The fifth malformed message in a row ends the connection.
    client.send_text("[]".to_string()).await;
    assert_eq!(client.expect_close().await, 4400);

    let mut client = server.connect(&creator).await;
    client.until("welcome").await;
    client
        .send_text(format!(r#"{{"type":"ping","pad":"{}"}}"#, "x".repeat(300)))
        .await;
    client.expect_error("too_large").await;
    assert_eq!(client.expect_close().await, 1009);
}

#[tokio::test]
async fn a_flood_is_rate_limited_but_not_disconnected() {
    let config = Config {
        rate_burst: 5,
        rate_per_sec: 1,
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let creator = server.create(json!({})).await;
    let mut client = server.connect(&creator).await;
    client.until("welcome").await;

    for _ in 0..12 {
        client.send(json!({ "type": "ping" })).await;
    }
    client.drain(millis(400)).await;
    let count = |ty: &str, code: &str| {
        client
            .log
            .iter()
            .filter(|f| f["type"] == ty && (code.is_empty() || f["code"] == code))
            .count()
    };
    let pongs = count("pong", "");
    let limited = count("error", "rate_limited");
    assert!((5..=6).contains(&pongs), "pongs: {pongs}");
    assert_eq!(pongs + limited, 12);

    tokio::time::sleep(millis(1300)).await;
    ping_pong(&mut client).await;
}

#[tokio::test]
async fn the_connection_cap_turns_sockets_away() {
    let config = Config {
        max_connections: 2,
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let mut seated = Vec::new();
    for _ in 0..3 {
        seated.push(server.create(json!({})).await);
    }
    let mut first = server.connect(&seated[0]).await;
    let mut second = server.connect(&seated[1]).await;
    first.until("welcome").await;
    second.until("welcome").await;

    let mut third = server.connect(&seated[2]).await;
    third.expect_error("server_full").await;
    assert_eq!(third.expect_close().await, 4503);

    first.leave().await;
    let mut admitted = false;
    for _ in 0..40 {
        let mut again = server.connect(&seated[2]).await;
        if again
            .try_frame(millis(500))
            .await
            .is_ok_and(|f| f["type"] == "welcome")
        {
            admitted = true;
            break;
        }
        tokio::time::sleep(millis(50)).await;
    }
    assert!(admitted, "a freed slot should admit a new socket");
}

#[tokio::test]
async fn spectators_are_capped_and_cannot_act() {
    let config = Config {
        max_spectators: 1,
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let Table { code, .. } = server.table(json!({})).await;
    let watcher = server.spectate(&code, "Dee").await;
    let (status, error) = server
        .post(
            &format!("/api/rooms/{code}/spectate"),
            &json!({ "name": "Eve" }),
        )
        .await;
    assert_eq!((status, &error["code"]), (409, &json!("spectators_full")));

    let mut spectator = server.connect(&watcher).await;
    spectator.until("welcome").await;
    for message in [
        json!({ "type": "setup", "action": "random_fill" }),
        json!({ "type": "setup", "action": "ready" }),
        json!({ "type": "move", "from": {"row": 5, "col": 0}, "to": {"row": 4, "col": 0} }),
        json!({ "type": "resign" }),
        json!({ "type": "rematch" }),
    ] {
        spectator.send(message).await;
        spectator.expect_error("not_a_player").await;
    }
    ping_pong(&mut spectator).await;
}

#[tokio::test]
async fn a_peer_that_says_nothing_is_dropped() {
    let config = Config {
        ping_interval: Duration::from_secs(30),
        idle_timeout: millis(400),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let creator = server.create(json!({})).await;
    let mut silent = server.connect(&creator).await;
    silent.until("welcome").await;
    assert_eq!(silent.expect_close().await, 4408);
    tokio::time::sleep(millis(100)).await;
    assert_eq!(server.state.connection_count(), 0);
}

#[tokio::test]
async fn a_peer_that_answers_pings_is_kept() {
    let config = Config {
        ping_interval: millis(100),
        idle_timeout: millis(500),
        ..fast_config()
    };
    let server = TestServer::start(config).await;
    let creator = server.create(json!({})).await;
    let other = server.create(json!({})).await;

    let mut live = server.connect(&creator).await;
    // This one never reads, so it never answers the server's pings.
    let _deaf = server.connect(&other).await;
    live.drain(millis(1500)).await;
    assert!(live.closed.is_none());
    ping_pong(&mut live).await;
    assert_eq!(server.state.connection_count(), 1);
}

#[tokio::test]
async fn shutdown_closes_every_socket_politely() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        south_id,
        ..
    } = server.table(json!({})).await;
    server.state.begin_shutdown();
    assert_eq!(south.expect_close().await, 1001);
    assert_eq!(north.expect_close().await, 1001);
    let mut late = server.connect(&south_id).await;
    assert_eq!(late.expect_close().await, 1001);
    let (status, _) = server.get("/api/health").await;
    assert_eq!(status, 200);
}
