//! The game server with accounts that exist only in memory, for the browser
//! check of shared replays. It prints its own address and that of a second
//! listener, which plays games (`POST /game/{variant}`) and suspends accounts
//! (`POST /suspend/{account}`).

#[path = "../tests/common/mod.rs"]
mod common;

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::routing::post;
use axum::{Json, Router};
use common::{Rng, StrictAccounts, TestServer, fast_config, play_plies, start_game};
use field_tactics_server::Config;
use field_tactics_server::accounts::Accounts;
use game_accounts::client::{AccountsClient, unix_now};
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{AccessClaims, AccountKind, AccountsEvent, EventEnvelope};
use game_accounts::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";

struct Table {
    server: TestServer,
    fake: Arc<FakeAccounts>,
}

/// Robin has an account and plays south; Benedict plays by name and resigns.
async fn game(State(table): State<Arc<Table>>, Path(variant): Path<String>) -> Json<Value> {
    let now = unix_now();
    let account = Uuid::new_v4();
    let token = table.fake.issuer.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub: account,
        sid: Uuid::new_v4(),
        aud: "stratego".into(),
        kind: AccountKind::Full,
        name: "Robin".into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    });
    let server = &table.server;
    let settings = json!({ "seat": "south", "variant": variant });
    let (status, made) = server.post_as("/api/rooms", &settings, &token).await;
    assert_eq!(status, 201, "{made}");
    let code = made["code"].as_str().unwrap().to_string();
    let benedict = server.join(&code, "Benedict").await;
    let mut south = server.connect_signed_in(&code, &token).await;
    let mut north = server.connect(&benedict).await;
    south.until("welcome").await;
    north.until("welcome").await;
    let views = start_game(&mut south, &mut north).await;
    play_plies(&mut south, &mut north, &mut [], views, &mut Rng::new(5), 12).await;
    north.send(json!({ "type": "resign" })).await;
    let over = south.until("game_over").await;
    Json(json!({ "id": over["local_ref"], "code": code, "account": account, "token": token }))
}

async fn suspend(State(table): State<Arc<Table>>, Path(account_id): Path<Uuid>) {
    let event = AccountsEvent::Suspended { account_id };
    let client = table.server.state.accounts().unwrap().client();
    client
        .apply_event(EventEnvelope { seq: 0, event }, unix_now())
        .await
        .unwrap();
}

#[tokio::main]
async fn main() {
    let dir = tempfile::tempdir().unwrap();
    let server = TestServer::start(Config {
        state_dir: Some(dir.path().to_path_buf()),
        ..fast_config()
    })
    .await;
    let url = format!("sqlite:{}", dir.path().join("game.db").display());
    let store = Store::connect(&url).await.unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let transport = Arc::new(StrictAccounts(fake.clone()));
    let client = AccountsClient::with_transport(ISSUER, "stratego", store, transport, unix_now())
        .await
        .unwrap();
    let event = AccountsEvent::Snapshot {
        revoked_sids: vec![],
        suspended_accounts: vec![],
        keys: fake.issuer.jwks(),
    };
    client
        .apply_event(EventEnvelope { seq: 0, event }, unix_now())
        .await
        .unwrap();
    client.poll_health().await;
    server
        .state
        .set_accounts(Accounts::new(client, ISSUER))
        .await
        .unwrap();

    let api = server.url("");
    let table = Arc::new(Table { server, fake });
    let control = Router::new()
        .route("/game/{variant}", post(game))
        .route("/suspend/{account}", post(suspend))
        .with_state(table);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    println!(
        "{}",
        json!({ "api": api, "control": format!("http://{addr}") })
    );
    axum::serve(listener, control).await.unwrap();
}
