//! Moves and accounts' own transactions share one database file, and may have
//! one worker thread between them, as in a small container.

mod common;

use std::time::{Duration, Instant};

use common::*;
use field_tactics_server::Config;
use field_tactics_server::store::Store;
use serde_json::json;
use tokio::sync::oneshot;

/// SQLite gives up on a busy database after five seconds.
const PROMPT: Duration = Duration::from_secs(3);

/// Holds the database's write lock for a while, as a report being delivered
/// does, on the runtime's worker. Returns once it is held.
async fn hold_database(dir: &std::path::Path) -> tokio::task::JoinHandle<()> {
    let url = format!("sqlite:{}", dir.join("game.db").display());
    let (held, wait) = oneshot::channel();
    let task = tokio::spawn(async move {
        let store = game_accounts::Store::connect(&url).await.unwrap();
        let mut tx = store.begin().await.unwrap();
        held.send(()).unwrap();
        tokio::time::sleep(Duration::from_millis(400)).await;
        tx.cache_put("test", &1).await.unwrap();
        tx.commit().await.unwrap();
    });
    wait.await.unwrap();
    task
}

fn logged(store: &Store, code: &str) -> usize {
    let games = store.active_games().unwrap();
    games
        .iter()
        .find(|game| game.room_code == code)
        .map_or(0, |game| game.actions.as_ref().unwrap().len())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_move_waits_for_the_database_without_stopping_the_server() {
    for variant in ["field_tactics", "stratego"] {
        let dir = tempfile::tempdir().unwrap();
        let config = || Config {
            state_dir: Some(dir.path().to_path_buf()),
            ..fast_config()
        };
        let server = TestServer::start(config()).await;
        let mut table = server.table(json!({ "variant": variant })).await;
        let first = start_game(&mut table.south, &mut table.north).await;
        let mut rng = Rng::new(3);
        let mut views = play_plies(
            &mut table.south,
            &mut table.north,
            &mut [],
            first,
            &mut rng,
            2,
        )
        .await;
        let log = Store::open(dir.path()).unwrap();
        let before = logged(&log, &table.code);

        let report = hold_database(dir.path()).await;
        let started = Instant::now();
        let (south, north) = (&mut table.south, &mut table.north);
        let room = format!("/api/rooms/{}", table.code);
        let settings = json!({ "name": "Cat", "variant": variant, "bot": "recruit" });
        let later = |ms| tokio::time::sleep(Duration::from_millis(ms));
        let (played, ..) = tokio::join!(
            play_plies(south, north, &mut [], views, &mut rng, 1),
            // These wait for the room that is saving, and for the list of rooms
            // while another one is written.
            async {
                later(50).await;
                assert_eq!(logged(&log, &table.code), before);
                assert_eq!(server.get(&room).await.0, 200);
            },
            async {
                later(60).await;
                assert_eq!(server.post("/api/rooms", &settings).await.0, 201);
            },
            async {
                later(90).await;
                assert_eq!(server.get(&room).await.0, 200);
            },
        );
        views = played;
        report.await.unwrap();
        let took = started.elapsed();
        assert!(
            took < PROMPT,
            "{variant}: the server stood still for {took:?}"
        );
        // Whoever has seen the move can rely on it.
        assert_eq!(logged(&log, &table.code), before + 1);

        // The moves are stored in order: a restart replays them.
        play_plies(south, north, &mut [], views, &mut rng, 4).await;
        assert_eq!(logged(&log, &table.code), before + 5);
        let hash = server.state.room_state_hash(&table.code);
        server.state.begin_shutdown();
        drop(server);
        let server = TestServer::start(config()).await;
        assert_eq!(server.state.room_state_hash(&table.code), hash);
    }
}
