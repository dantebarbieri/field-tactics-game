//! The game log over the wire: games survive a restart, a log that no longer
//! replays is reported rather than guessed at, a failed write is never shown
//! to anyone, and a finished game leaves a replay.

mod common;

use std::path::Path;

use common::*;
use field_tactics_server::Config;
use field_tactics_server::store::Store;
use serde_json::{Value, json};

fn stored_config(dir: &Path) -> Config {
    Config {
        state_dir: Some(dir.to_path_buf()),
        ..fast_config()
    }
}

/// Stops a server the way an update does and checks both players were told.
async fn update(server: TestServer, clients: Vec<Client>) {
    server.state.begin_shutdown();
    for mut client in clients {
        client.expect_error("server_updating").await;
        assert_eq!(client.expect_close().await, 1012);
    }
    drop(server);
}

#[tokio::test]
async fn a_game_in_play_resumes_after_a_restart() {
    for variant in ["field_tactics", "stratego"] {
        let dir = tempfile::tempdir().unwrap();
        let server = TestServer::start(stored_config(dir.path())).await;
        let Table {
            mut south,
            mut north,
            south_id,
            north_id,
            code,
        } = server.table(json!({ "variant": variant })).await;
        let first = start_game(&mut south, &mut north).await;
        let mut rng = Rng::new(7);
        let (south_view, _) = play_plies(&mut south, &mut north, &mut [], first, &mut rng, 6).await;
        let hash = server.state.room_state_hash(&code).unwrap();
        update(server, vec![south, north]).await;

        let server = TestServer::start(stored_config(dir.path())).await;
        assert_eq!(server.state.room_state_hash(&code), Some(hash), "{variant}");
        let (status, room) = server.get(&format!("/api/rooms/{code}")).await;
        assert_eq!(status, 200, "{room}");

        let mut south = server.connect(&south_id).await;
        let mut north = server.connect(&north_id).await;
        let south_welcome = south.until("welcome").await;
        let north_welcome = north.until("welcome").await;
        assert_eq!(south_welcome["view"], south_view["view"], "{variant}");
        let views = (south_welcome, north_welcome);
        play_plies(&mut south, &mut north, &mut [], views, &mut rng, 4).await;
    }
}

#[tokio::test]
async fn a_game_in_setup_resumes_after_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let Table {
        mut south,
        north,
        south_id,
        north_id,
        code,
    } = server.table(json!({ "variant": "stratego" })).await;
    south.setup("random_fill").await;
    let layout = south
        .view_where("south's layout", |f| f["view"]["phase"] == "setup")
        .await;
    let hash = server.state.room_state_hash(&code).unwrap();
    update(server, vec![south, north]).await;

    let server = TestServer::start(stored_config(dir.path())).await;
    assert_eq!(server.state.room_state_hash(&code), Some(hash));
    let mut south = server.connect(&south_id).await;
    let mut north = server.connect(&north_id).await;
    let welcome = south.until("welcome").await;
    assert_eq!(welcome["view"], layout["view"]);
    north.until("welcome").await;
    south.setup("ready").await;
    north.setup("random_fill").await;
    north.setup("ready").await;
    south.view_in_phase("play").await;
}

#[tokio::test]
async fn a_log_that_no_longer_replays_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let Table {
        mut south,
        mut north,
        south_id,
        code,
        ..
    } = server.table(json!({})).await;
    start_game(&mut south, &mut north).await;
    update(server, vec![south, north]).await;

    Store::open(dir.path())
        .unwrap()
        .execute_for_tests("UPDATE game_actions SET state_hash = '0'")
        .unwrap();

    let server = TestServer::start(stored_config(dir.path())).await;
    let (status, error) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(
        (status, &error["code"]),
        (410, &json!("game_unrecoverable"))
    );
    assert_eq!(error["message"], "This game couldn't be restored");

    let mut south = server.connect(&south_id).await;
    south.expect_error("game_unrecoverable").await;
    assert_eq!(south.expect_close().await, 4410);

    // The code is not handed out again.
    let (status, _) = server
        .post(
            &format!("/api/rooms/{code}/join"),
            &json!({ "name": "Late" }),
        )
        .await;
    assert_eq!(status, 410);
}

#[tokio::test]
async fn a_move_that_cannot_be_logged_is_not_played() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server.table(json!({})).await;
    let (south_view, north_view) = start_game(&mut south, &mut north).await;
    let hash = server.state.room_state_hash(&code).unwrap();

    Store::open(dir.path())
        .unwrap()
        .execute_for_tests("DROP TABLE game_actions")
        .unwrap();

    let mover_view = if south_view["view"]["turn"] == "south" {
        &south_view
    } else {
        &north_view
    };
    let choice = mover_view["view"]["legal_moves"][0].clone();
    let (mover, other) = if south_view["view"]["turn"] == "south" {
        (&mut south, &mut north)
    } else {
        (&mut north, &mut south)
    };
    mover
        .send(json!({ "type": "move", "from": choice["from"], "to": choice["to"] }))
        .await;
    mover.expect_error("storage_failed").await;
    assert_eq!(server.state.room_state_hash(&code), Some(hash));
    other.drain(std::time::Duration::from_millis(200)).await;
    assert!(
        !other
            .log
            .iter()
            .any(|f| f["type"] == "view" && f["view"]["ply"].as_u64() > Some(0)),
        "the other player saw a move that was never logged"
    );
}

#[tokio::test]
async fn a_finished_game_leaves_a_replay() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server
        .table(json!({ "variant": "stratego", "seat": "south" }))
        .await;
    let first = start_game(&mut south, &mut north).await;
    let mut rng = Rng::new(3);
    play_plies(&mut south, &mut north, &mut [], first, &mut rng, 5).await;

    let local_ref = server.state.room_local_ref(&code).unwrap();
    let (status, _) = server.get(&format!("/api/replays/{local_ref}")).await;
    assert_eq!(status, 404, "a game in progress has no replay");

    south.send(json!({ "type": "resign" })).await;
    let over = north.until("game_over").await;
    assert_eq!(over["local_ref"], json!(local_ref));

    let (status, bundle) = server.get(&format!("/api/replays/{local_ref}")).await;
    assert_eq!(status, 200);
    assert_eq!(bundle["game"], "stratego");
    assert_eq!(bundle["variant"], "stratego");
    assert_eq!(bundle["replay_format"], 1);
    assert_eq!(bundle["header"]["room_code"], json!(code));
    let steps = bundle["steps"].as_array().unwrap();
    assert_eq!(steps[0]["label"], "Start");
    assert_eq!(steps.len(), 5 + 2, "start, five moves and the resignation");
    let last: &Value = steps.last().unwrap();
    assert_eq!(last["view_after"]["phase"], "over");
    assert!(last["label"].as_str().unwrap().contains("resigns"));

    let (status, _) = server.get("/api/replays/not-a-ref").await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn without_a_state_dir_nothing_is_kept() {
    let server = TestServer::start(fast_config()).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server.table(json!({})).await;
    start_game(&mut south, &mut north).await;
    assert_eq!(server.state.room_local_ref(&code), None);
    south.send(json!({ "type": "resign" })).await;
    let over = south.until("game_over").await;
    assert!(over.get("local_ref").is_none());

    server.state.begin_shutdown();
    assert_eq!(north.expect_close().await, 1001);
}

#[tokio::test]
async fn a_resumed_game_gets_a_fresh_turn_clock() {
    let dir = tempfile::tempdir().unwrap();
    let millis = std::time::Duration::from_millis;
    let config = Config {
        timer_options: vec![10],
        timer_unit: millis(100),
        tick_interval: millis(20),
        ..stored_config(dir.path())
    };
    let server = TestServer::start(config.clone()).await;
    let Table {
        mut south,
        mut north,
        south_id,
        north_id,
        ..
    } = server
        .table(json!({ "seat": "south", "timer_seconds": 10 }))
        .await;
    start_game(&mut south, &mut north).await;
    south.drain(millis(600)).await;
    update(server, vec![south, north]).await;

    let server = TestServer::start(config).await;
    let mut south = server.connect(&south_id).await;
    let mut north = server.connect(&north_id).await;
    let welcome = south.until("welcome").await;
    let remaining = welcome["deadline"]["remaining_ms"].as_u64().unwrap();
    assert!(
        remaining > 800,
        "the clock restarted in full, not {remaining} ms"
    );

    // The clock still runs out, and the timeout is logged like any move.
    let over = north.until("game_over").await;
    let local_ref = over["local_ref"].as_str().unwrap().to_string();
    let (status, bundle) = server.get(&format!("/api/replays/{local_ref}")).await;
    assert_eq!(status, 200);
    let last = bundle["steps"].as_array().unwrap().last().unwrap().clone();
    assert!(last["label"].as_str().unwrap().contains("time"), "{last}");
}
