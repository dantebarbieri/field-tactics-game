//! The quiesce barrier (design §8.5, test 11): while a deploy holds it nothing
//! is written and no timer runs, a write already under way finishes first, and
//! play carries on afterwards as if no time had passed.

mod common;

use std::net::SocketAddr;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::*;
use field_tactics_core::Player;
use field_tactics_server::Config;
use field_tactics_server::protocol::{ClientMessage, RawCell};
use field_tactics_server::room::Who;
use field_tactics_server::store::Store;
use serde_json::{Value, json};
use tokio::net::TcpListener;

fn stored_config(dir: &Path) -> Config {
    Config {
        state_dir: Some(dir.to_path_buf()),
        // A short turn timer that would have run out during the pause.
        timer_unit: Duration::from_millis(50),
        tick_interval: Duration::from_millis(10),
        ..fast_config()
    }
}

/// Serves the admin router the way main does, on its own loopback port.
async fn admin(server: &TestServer) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = field_tactics_server::admin::router(server.state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    addr
}

async fn admin_post(addr: SocketAddr, path: &str, body: Value) -> (u16, Value) {
    let response = reqwest::Client::new()
        .post(format!("http://{addr}{path}"))
        .json(&body)
        .send()
        .await
        .unwrap();
    let status = response.status().as_u16();
    (status, response.json().await.unwrap_or(Value::Null))
}

/// Logged actions across every game, read straight from game.db.
fn logged_actions(dir: &Path) -> usize {
    Store::open(dir)
        .unwrap()
        .execute_for_tests("UPDATE game_actions SET idx = idx")
        .unwrap()
}

fn first_move(view: &Value) -> Value {
    let choice = &view["view"]["legal_moves"][0];
    json!({ "type": "move", "from": choice["from"], "to": choice["to"] })
}

/// (a) nothing is created or committed while quiesced, (c) play resumes
/// afterwards with no forfeit, and (e) the turn timer keeps its remaining time.
#[tokio::test]
async fn quiesce_holds_every_write_and_timer_until_release() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let admin = admin(&server).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server
        .table(json!({ "variant": "stratego", "timer_seconds": 30 }))
        .await;
    let (south_view, north_view) = start_game(&mut south, &mut north).await;
    let south_moves = south_view["view"]["turn"] == "south";
    let (mover_view, mover, other) = if south_moves {
        (&south_view, &mut south, &mut north)
    } else {
        (&north_view, &mut north, &mut south)
    };
    let hash = server.state.room_state_hash(&code).unwrap();
    let before = logged_actions(dir.path());

    let (status, body) = admin_post(admin, "/admin/quiesce", json!({ "ttl_secs": 60 })).await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["paused"], true);
    assert_eq!(mover.until("paused").await["type"], "paused");
    other.until("paused").await;

    // (a) No new room, no join, no action.
    let (status, body) = server.post("/api/rooms", &json!({ "name": "Late" })).await;
    assert_eq!((status, &body["code"]), (503, &json!("updating")));
    let action = first_move(mover_view);
    mover.send(action.clone()).await;
    let paused = mover.until("paused").await;
    assert_eq!(paused["action"], action, "the refused action is echoed");
    let retry = paused["retry_after_ms"].as_u64().unwrap();
    assert!((250..=2000).contains(&retry), "{retry}");
    assert_eq!(server.state.room_state_hash(&code), Some(hash));
    assert_eq!(logged_actions(dir.path()), before, "the store is unchanged");

    // The 30 × 50 ms turn timer would have run out by now.
    tokio::time::sleep(Duration::from_millis(2000)).await;
    assert_eq!(server.state.room_state_hash(&code), Some(hash));

    // (c) Release: no forfeit, fresh clocks for everyone, and the resent
    // action now plays.
    let (status, body) = admin_post(admin, "/admin/release", json!({})).await;
    assert_eq!((status, &body["paused"]), (200, &json!(false)));
    let view = mover.until("view").await;
    assert_eq!(view["view"]["phase"], "play", "no forfeit from the pause");
    // (e) The paused turn timer resumes with the time it had left, not a
    // fresh 1500 ms or nothing.
    let remaining = view["deadline"]["remaining_ms"].as_u64().unwrap();
    assert!((750..1500).contains(&remaining), "remaining {remaining}");
    mover.send(action).await;
    let played = mover
        .view_where("the resent move", |f| f["view"]["ply"] == 1)
        .await;
    assert_eq!(played["view"]["phase"], "play");
    assert_eq!(logged_actions(dir.path()), before + 1);
}

/// (b) An action already being committed when quiesce is called finishes
/// first, and quiesce returns only after it.
#[tokio::test]
async fn quiesce_waits_for_a_commit_in_flight() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let Table {
        mut south,
        mut north,
        code,
        ..
    } = server.table(json!({})).await;
    let (south_view, north_view) = start_game(&mut south, &mut north).await;
    let (view, seat) = if south_view["view"]["turn"] == "south" {
        (&south_view, Player::South)
    } else {
        (&north_view, Player::North)
    };
    let choice = &view["view"]["legal_moves"][0];
    let cell = |v: &Value| RawCell {
        row: v["row"].as_i64().unwrap(),
        col: v["col"].as_i64().unwrap(),
    };
    let message = ClientMessage::Move {
        from: cell(&choice["from"]),
        to: cell(&choice["to"]),
    };
    let before = logged_actions(dir.path());

    let (started_tx, started_rx) = mpsc::channel();
    let state = server.state.clone();
    let room_code = code.clone();
    let writer = std::thread::spawn(move || {
        state.with_room(&room_code, |room| {
            started_tx.send(()).unwrap();
            // The commit is slow; quiesce must wait for it.
            std::thread::sleep(Duration::from_millis(300));
            let result = room.handle(Who::Seat(seat), message, Instant::now());
            (result, Instant::now())
        })
    });
    started_rx.recv().unwrap();
    let state = server.state.clone();
    let (status, returned) = tokio::task::spawn_blocking(move || {
        let status = state.quiesce(Duration::from_secs(30));
        (status, Instant::now())
    })
    .await
    .unwrap();
    let (result, committed) = writer.join().unwrap().unwrap();
    assert!(result.is_ok(), "{result:?}");
    assert!(status.paused);
    assert!(returned >= committed, "quiesce returned before the commit");
    assert_eq!(logged_actions(dir.path()), before + 1);
    server.state.release();
}

/// (d) A quiesce nobody releases lets go by itself when its TTL runs out.
#[tokio::test]
async fn quiesce_releases_itself_after_its_ttl() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(stored_config(dir.path())).await;
    let admin = admin(&server).await;
    let Table {
        mut south,
        mut north,
        ..
    } = server.table(json!({})).await;
    let (south_view, north_view) = start_game(&mut south, &mut north).await;
    let (view, mover) = if south_view["view"]["turn"] == "south" {
        (&south_view, &mut south)
    } else {
        (&north_view, &mut north)
    };

    let (status, _) = admin_post(admin, "/admin/quiesce", json!({ "ttl_secs": 121 })).await;
    assert_eq!(status, 400, "the TTL is capped at 120 s");
    let (status, _) = admin_post(admin, "/admin/quiesce", json!({ "ttl_secs": 1 })).await;
    assert_eq!(status, 200);
    let (status, _) = server.post("/api/rooms", &json!({ "name": "Early" })).await;
    assert_eq!(status, 503);

    tokio::time::sleep(Duration::from_millis(1300)).await;
    assert!(!server.state.quiesce_status().paused);
    let (status, _) = server.post("/api/rooms", &json!({ "name": "Later" })).await;
    assert_eq!(status, 201);
    mover.send(first_move(view)).await;
    mover
        .view_where("the move after the TTL", |f| f["view"]["ply"] == 1)
        .await;
}
