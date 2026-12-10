//! Engine bots as online opponents, without accounts: a bot takes the other
//! seat of a private room, plays only through its own view, and picks up
//! where it left off after a restart.

mod common;

use std::path::Path;

use common::*;
use field_tactics_server::Config;
use serde_json::json;

fn stored_config(dir: &Path) -> Config {
    Config {
        state_dir: Some(dir.to_path_buf()),
        ..fast_config()
    }
}

#[tokio::test]
async fn a_bot_plays_a_whole_game_in_either_variant() {
    for (variant, bot) in [("field_tactics", "sergeant"), ("stratego", "recruit")] {
        let server = TestServer::start(fast_config()).await;
        let me = server
            .create(json!({ "variant": variant, "bot": bot, "seat": "south" }))
            .await;
        let (status, room) = server.get(&format!("/api/rooms/{}", me.code)).await;
        assert_eq!(status, 200, "{room}");
        assert_eq!(room["bots"]["north"], bot, "{room}");
        assert!(room["bots"]["south"].is_null());
        assert_eq!(room["phase"], "setup");
        assert_eq!(room["connected"]["north"], true);

        // The bot's seat is not up for grabs.
        let (status, _) = server
            .post(
                &format!("/api/rooms/{}/join", me.code),
                &json!({ "name": "Eve" }),
            )
            .await;
        assert_ne!(status, 200);

        let mut client = server.connect(&me).await;
        client.until("welcome").await;
        client.setup("random_fill").await;
        client.setup("ready").await;
        let mut rng = Rng::new(11);
        let over = play_against_bot(&mut client, "south", &mut rng).await;
        assert!(over["result"]["reason"].is_string(), "{over}");

        // The bot has already voted for a rematch.
        client.send(json!({ "type": "rematch" })).await;
        client.view_in_phase("setup").await;
    }
}

#[tokio::test]
async fn bot_requests_are_validated() {
    let server = TestServer::start(fast_config()).await;
    let (status, body) = server
        .post("/api/rooms", &json!({ "bot": "grandmaster" }))
        .await;
    assert_eq!((status, &body["code"]), (400, &json!("bad_bot")));
    let (status, body) = server.post("/api/rooms", &json!({ "rated": true })).await;
    assert_eq!((status, &body["code"]), (400, &json!("bad_rated")));
    // Games against bots are never rated.
    let (status, body) = server
        .post("/api/rooms", &json!({ "bot": "general", "rated": true }))
        .await;
    assert_eq!((status, &body["code"]), (400, &json!("bad_rated")));
}

#[tokio::test]
async fn a_bot_game_resumes_after_a_restart() {
    for variant in ["field_tactics", "stratego"] {
        let dir = tempfile::tempdir().unwrap();
        let server = TestServer::start(stored_config(dir.path())).await;
        let me = server
            .create(json!({ "variant": variant, "bot": "commander", "seat": "north" }))
            .await;
        let mut client = server.connect(&me).await;
        client.until("welcome").await;
        client.setup("random_fill").await;
        client.setup("ready").await;
        // A few moves each, ending with the human on turn.
        let mut rng = Rng::new(3);
        let mut moves = 0;
        let mut moved_at = None;
        let view = loop {
            let view = client.view_in_phase("play").await;
            let ply = view["view"]["ply"].as_u64();
            if view["view"]["turn"] != "north" || moved_at == ply {
                continue;
            }
            if moves == 4 {
                break view;
            }
            moved_at = ply;
            let legal = view["view"]["legal_moves"].as_array().unwrap();
            let choice = &legal[rng.below(legal.len())];
            client
                .send(json!({ "type": "move", "from": choice["from"], "to": choice["to"] }))
                .await;
            moves += 1;
        };
        let hash = server.state.room_state_hash(&me.code).unwrap();
        server.state.begin_shutdown();
        client.expect_error("server_updating").await;
        assert_eq!(client.expect_close().await, 1012);
        drop(server);

        let server = TestServer::start(stored_config(dir.path())).await;
        assert_eq!(
            server.state.room_state_hash(&me.code),
            Some(hash),
            "{variant}"
        );
        let mut client = server.connect(&me).await;
        let welcome = client.until("welcome").await;
        assert_eq!(welcome["view"], view["view"], "{variant}");
        // The human is on turn; move, then play the rest out.
        let legal = welcome["view"]["legal_moves"].as_array().unwrap();
        let choice = &legal[rng.below(legal.len())];
        client
            .send(json!({ "type": "move", "from": choice["from"], "to": choice["to"] }))
            .await;
        let over = play_against_bot(&mut client, "north", &mut rng).await;
        assert!(over["result"]["reason"].is_string(), "{over}");
    }
}
