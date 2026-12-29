//! Party links: one link, one room, whoever opens it first.

mod common;

use std::path::Path;
use std::time::Duration;

use common::*;
use field_tactics_server::Config;
use serde_json::{Value, json};
use uuid::Uuid;

fn link() -> String {
    format!("/api/party/{}", Uuid::new_v4())
}

fn seated(body: &Value) -> Seated {
    Seated {
        code: body["room_code"].as_str().unwrap().to_string(),
        token: body["token"].as_str().unwrap().to_string(),
        seat: body["seat"].as_str().unwrap().to_string(),
    }
}

async fn open(server: &TestServer, link: &str, name: &str) -> Value {
    let (status, body) = server.post(link, &json!({ "player_name": name })).await;
    assert_eq!(status, 200, "{body}");
    body
}

fn stored_config(dir: &Path) -> Config {
    Config {
        state_dir: Some(dir.to_path_buf()),
        ..fast_config()
    }
}

#[tokio::test]
async fn the_first_caller_makes_the_room_and_the_second_joins_it() {
    let server = TestServer::start(fast_config()).await;
    let link = link();
    let first = open(&server, &link, "  Mom ").await;
    assert_eq!(first["created"], true);
    let room = &first["room"];
    assert_eq!(first["room_code"], room["code"]);
    assert_eq!(room["variant"], "field_tactics");
    assert_eq!(room["rules"]["lateral_movement"], "one_space");
    assert!(room["timer_seconds"].is_null());
    assert!(room.get("hints").is_none());
    assert_eq!(
        room["names"][first["seat"].as_str().unwrap()],
        "Mom",
        "{room}"
    );

    // The variant is only the creator's to choose.
    let (status, second) = server
        .post(
            &link,
            &json!({ "player_name": "Dad", "variant": "stratego" }),
        )
        .await;
    assert_eq!(status, 200, "{second}");
    assert_eq!(second["created"], false);
    assert_eq!(second["room_code"], first["room_code"]);
    assert_ne!(second["seat"], first["seat"]);
    assert_eq!(second["room"]["variant"], "field_tactics");
    assert_eq!(second["room"]["phase"], "setup");
    assert_eq!(server.state.room_count(), 1);

    let mut mom = server.connect(&seated(&first)).await;
    let mut dad = server.connect(&seated(&second)).await;
    mom.until("welcome").await;
    dad.until("welcome").await;
    start_game(&mut mom, &mut dad).await;

    // A third person gets the normal refusal, and the code to watch with.
    let (status, full) = server.post(&link, &json!({ "player_name": "Sis" })).await;
    assert_eq!((status, &full["code"]), (409, &json!("room_full")));
    assert_eq!(full["room_code"], first["room_code"]);
    server
        .spectate(full["room_code"].as_str().unwrap(), "Sis")
        .await;
}

#[tokio::test]
async fn the_creator_may_choose_the_game() {
    let server = TestServer::start(fast_config()).await;
    let (status, body) = server
        .post(&link(), &json!({ "variant": "stratego" }))
        .await;
    assert_eq!(status, 200, "{body}");
    assert_eq!(body["room"]["variant"], "stratego");
    let (status, error) = server.post(&link(), &json!({ "variant": "chess" })).await;
    assert_eq!((status, &error["code"]), (400, &json!("bad_input")));
    assert_eq!(server.state.room_count(), 1);
}

#[tokio::test]
async fn opening_a_link_at_the_same_moment_gives_one_room() {
    let server = TestServer::start(fast_config()).await;
    for _ in 0..20 {
        let link = link();
        let (a, b) = tokio::join!(open(&server, &link, "Ann"), open(&server, &link, "Bo"));
        assert_eq!(a["room_code"], b["room_code"]);
        assert_ne!(a["seat"], b["seat"]);
        assert_ne!(a["created"], b["created"]);
    }
    assert_eq!(server.state.room_count(), 20);
}

#[tokio::test]
async fn only_a_uuid_is_a_party() {
    let server = TestServer::start(fast_config()).await;
    for id in ["K7QXD", "123", "3f2b8c1e7a4d4e0b9c550d1f6a2b7e90"] {
        let (status, error) = server
            .post(&format!("/api/party/{id}"), &json!({ "player_name": "x" }))
            .await;
        assert_eq!((status, &error["code"]), (400, &json!("bad_party")), "{id}");
    }
    assert_eq!(server.state.room_count(), 0);
}

#[tokio::test]
async fn a_link_whose_room_is_gone_makes_a_new_one() {
    let server = TestServer::start(Config {
        room_empty: Duration::from_millis(100),
        tick_interval: Duration::from_millis(10),
        ..fast_config()
    })
    .await;
    let link = link();
    let first = open(&server, &link, "Ann").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(server.state.room_count(), 0);
    let again = open(&server, &link, "Ann").await;
    assert_eq!(again["created"], true);
    assert_ne!(again["room_code"], first["room_code"]);
}

/// A phone that is locked or switched away keeps its seat in the lobby, even
/// one that never got as far as connecting.
#[tokio::test]
async fn an_absent_lobby_seat_is_kept_until_the_empty_room_closes() {
    let server = TestServer::start(Config {
        room_unclaimed: Duration::from_millis(100),
        room_empty: Duration::from_millis(1500),
        tick_interval: Duration::from_millis(10),
        ..fast_config()
    })
    .await;
    let normal = server.create(json!({ "name": "Ann" })).await;
    let link = link();
    let mom = seated(&open(&server, &link, "Mom").await);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let (status, _) = server.get(&format!("/api/rooms/{}", normal.code)).await;
    assert_eq!(status, 404, "an ordinary room still expires unclaimed");

    let mut socket = server.connect(&mom).await;
    assert_eq!(socket.until("welcome").await["role"], mom.seat.as_str());
    socket.leave().await;
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Her absence does not keep a friend out, and she returns to her seat.
    let dad = seated(&open(&server, &link, "Dad").await);
    assert_eq!(dad.code, mom.code);
    let mut other = server.connect(&dad).await;
    other.until("welcome").await;
    tokio::time::sleep(Duration::from_millis(2000)).await;
    let mut socket = server.connect(&mom).await;
    assert_eq!(socket.until("welcome").await["role"], mom.seat.as_str());
    start_game(&mut socket, &mut other).await;
}

#[tokio::test]
async fn a_party_keeps_its_room_across_a_restart_and_a_rematch() {
    let dir = tempfile::tempdir().unwrap();
    let link = link();
    let server = TestServer::start(stored_config(dir.path())).await;
    let first = open(&server, &link, "Ann").await;
    server.state.begin_shutdown();
    drop(server);

    let server = TestServer::start(stored_config(dir.path())).await;
    let second = open(&server, &link, "Bo").await;
    assert_eq!(second["created"], false);
    assert_eq!(second["room_code"], first["room_code"]);

    let mut ann = server.connect(&seated(&first)).await;
    let mut bo = server.connect(&seated(&second)).await;
    ann.until("welcome").await;
    bo.until("welcome").await;
    start_game(&mut ann, &mut bo).await;
    ann.send(json!({ "type": "resign" })).await;
    ann.until("game_over").await;
    let over = bo.until("game_over").await;

    // The link still lets people in, so the replay must not give it away.
    let local_ref = over["local_ref"].as_str().unwrap();
    let (status, bundle) = server.get(&format!("/api/replays/{local_ref}")).await;
    assert_eq!(status, 200);
    let party = link.rsplit('/').next().unwrap();
    assert!(!bundle.to_string().contains(party));

    ann.send(json!({ "type": "rematch" })).await;
    bo.send(json!({ "type": "rematch" })).await;
    ann.view_where("game 2", |f| f["game"] == 2).await;
    server.state.begin_shutdown();
    drop(server);

    let server = TestServer::start(stored_config(dir.path())).await;
    let (status, full) = server.post(&link, &json!({ "player_name": "Cy" })).await;
    assert_eq!(status, 409, "{full}");
    assert_eq!(full["room_code"], first["room_code"]);
}

#[tokio::test]
async fn a_paused_server_opens_no_party() {
    let server = TestServer::start(fast_config()).await;
    let link = link();
    server.state.quiesce(Duration::from_secs(60));
    let (status, error) = server.post(&link, &json!({ "player_name": "Ann" })).await;
    assert_eq!((status, &error["code"]), (503, &json!("updating")));
    server.state.release();
    assert_eq!(open(&server, &link, "Ann").await["created"], true);
}
