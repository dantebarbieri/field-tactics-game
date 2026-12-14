//! Game history reported to accounts (`PUT /internal/v1/history/{id}`) and
//! the account-gated replay endpoint, against the in-process fake.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, TestServer, fast_config, start_game};
use field_tactics_server::Config;
use field_tactics_server::accounts::Accounts;
use game_accounts::client::{AccountsClient, unix_now};
use game_accounts::fake::FakeAccounts;
use game_accounts::protocol::{
    AccessClaims, AccountKind, AccountsEvent, BotProfile, EventEnvelope, HistoryEnd, HistoryReport,
    HistorySeatKind, SeatEnd, SeatResult,
};
use game_accounts::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://accounts.danteb.com";

struct Signed {
    id: Uuid,
    token: String,
}

fn sign_in_as(fake: &FakeAccounts, name: &str, kind: AccountKind) -> Signed {
    let now = unix_now();
    let claims = AccessClaims {
        iss: ISSUER.into(),
        sub: Uuid::new_v4(),
        sid: Uuid::new_v4(),
        aud: "stratego".into(),
        kind,
        name: name.into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    };
    Signed {
        id: claims.sub,
        token: fake.issuer.issue(&claims),
    }
}

fn full(fake: &FakeAccounts, name: &str) -> Signed {
    sign_in_as(fake, name, AccountKind::Full)
}

fn guest(fake: &FakeAccounts, name: &str) -> Signed {
    sign_in_as(fake, name, AccountKind::Guest)
}

async fn start(dir: &Path, fake: Arc<FakeAccounts>, config: Config) -> TestServer {
    let server = TestServer::start(Config {
        state_dir: Some(dir.to_path_buf()),
        ..config
    })
    .await;
    let url = format!("sqlite:{}?mode=rwc", dir.join("game.db").display());
    let store = Store::connect(&url).await.unwrap();
    let client =
        AccountsClient::with_transport(ISSUER, "stratego", store, fake.clone(), unix_now())
            .await
            .unwrap();
    client
        .apply_event(
            EventEnvelope {
                seq: 0,
                event: AccountsEvent::Snapshot {
                    revoked_sids: vec![],
                    suspended_accounts: vec![],
                    keys: fake.issuer.jwks(),
                },
            },
            unix_now(),
        )
        .await
        .unwrap();
    client.poll_health().await;
    server
        .state
        .set_accounts(Accounts::new(client, "https://accounts.danteb.com/"))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    server
}

async fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    for _ in 0..100 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("timed out waiting for {what}");
}

async fn history_of(fake: &FakeAccounts, local_ref: &str) -> HistoryReport {
    let id: Uuid = local_ref.parse().unwrap();
    eventually("the history report", || fake.history(id).is_some()).await;
    fake.history(id).unwrap()
}

/// `a` creates in the south seat, `b` joins; both connect.
async fn table(server: &TestServer, a: &Signed, b: &Signed) -> (String, Client, Client) {
    let (status, created) = server
        .post_as("/api/rooms", &json!({ "seat": "south" }), &a.token)
        .await;
    assert_eq!(status, 201, "{created}");
    let code = created["code"].as_str().unwrap().to_string();
    let (status, joined) = server
        .post_as(&format!("/api/rooms/{code}/join"), &json!({}), &b.token)
        .await;
    assert_eq!(status, 200, "{joined}");
    let mut south = server.connect_signed_in(&code, &a.token).await;
    let mut north = server.connect_signed_in(&code, &b.token).await;
    south.until("welcome").await;
    north.until("welcome").await;
    (code, south, north)
}

#[tokio::test]
async fn a_casual_game_with_a_guest_is_reported_and_its_replay_is_for_its_players() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = start(dir.path(), fake.clone(), fast_config()).await;
    let ann = full(&fake, "Ann");
    let gus = guest(&fake, "Gus");
    let (code, mut south, mut north) = table(&server, &ann, &gus).await;
    start_game(&mut south, &mut north).await;
    let local_ref = server.state.room_local_ref(&code).unwrap();
    let path = format!("/api/replays/{local_ref}");
    assert_eq!(server.get_as(&path, &ann.token).await.0, 404, "live");

    south.send(json!({ "type": "resign" })).await;
    north.until("game_over").await;
    let report = history_of(&fake, &local_ref).await;
    assert_eq!(report.end, HistoryEnd::Completed);
    assert!(!report.rated);
    assert_eq!(report.variant, "fieldtactics");
    assert_eq!(report.pool, "fieldtactics:casual");
    assert_eq!(
        report.rules_version,
        field_tactics_core::RULES_REV.to_string()
    );
    assert!(report.replay.available);
    assert_eq!(report.facets["end_reason"], "resigned");
    assert_eq!(report.facets["source"], "room");
    let south_seat = &report.seats[0];
    assert_eq!(south_seat.account_id, Some(ann.id));
    assert_eq!(south_seat.kind, HistorySeatKind::Full);
    assert_eq!(south_seat.result, SeatResult::Loss);
    assert_eq!(south_seat.end, SeatEnd::Forfeit);
    assert_eq!(south_seat.side.as_deref(), Some("South"));
    let north_seat = &report.seats[1];
    assert_eq!(north_seat.account_id, Some(gus.id));
    assert_eq!(north_seat.kind, HistorySeatKind::Guest);
    assert_eq!(north_seat.result, SeatResult::Win);
    assert_eq!(north_seat.place, Some(1));
    assert_eq!(north_seat.end, SeatEnd::OpponentForfeit);

    // Only the game's players may read the replay; anyone else gets a 404.
    let (status, bundle) = server.get_as(&path, &ann.token).await;
    assert_eq!(status, 200);
    assert_eq!(bundle["game"], "stratego");
    assert_eq!(server.get_as(&path, &gus.token).await.0, 200);
    assert_eq!(server.get(&path).await.0, 404);
    let carol = full(&fake, "Carol");
    assert_eq!(server.get_as(&path, &carol.token).await.0, 404);
}

#[tokio::test]
async fn guest_only_games_are_not_reported() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = start(dir.path(), fake.clone(), fast_config()).await;
    let a = guest(&fake, "Gus");
    let b = guest(&fake, "Gil");
    let (_code, mut south, mut north) = table(&server, &a, &b).await;
    start_game(&mut south, &mut north).await;
    north.send(json!({ "type": "resign" })).await;
    south.until("game_over").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(fake.history_count(), 0);
}

#[tokio::test]
async fn a_bot_game_reports_the_bot_and_its_difficulty() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(vec![BotProfile {
        strategy: "stratego-commander".into(),
        strategy_version: field_tactics_server::bots::STRATEGY_VERSION.into(),
        account_id: Uuid::from_u128(0xB0),
        name: "Bot-b0".into(),
    }]);
    let server = start(dir.path(), fake.clone(), fast_config()).await;
    let ann = full(&fake, "Ann");
    let (status, created) = server
        .post_as(
            "/api/rooms",
            &json!({ "variant": "stratego", "bot": "commander", "seat": "south" }),
            &ann.token,
        )
        .await;
    assert_eq!(status, 201, "{created}");
    let code = created["code"].as_str().unwrap().to_string();
    let mut client = server.connect_signed_in(&code, &ann.token).await;
    client.until("welcome").await;
    client.setup("random_fill").await;
    client.setup("ready").await;
    client.view_in_phase("play").await;
    client.send(json!({ "type": "resign" })).await;
    client.until("game_over").await;
    let local_ref = server.state.room_local_ref(&code).unwrap();
    let report = history_of(&fake, &local_ref).await;
    let bot = &report.seats[1];
    assert_eq!(bot.kind, HistorySeatKind::Bot);
    assert_eq!(bot.account_id, Some(Uuid::from_u128(0xB0)));
    let profile = bot.bot.as_ref().unwrap();
    assert_eq!(profile.strategy, "stratego-commander");
    assert_eq!(profile.difficulty.as_deref(), Some("commander"));
    assert_eq!(bot.result, SeatResult::Win);
    assert!(!report.rated);
}

#[tokio::test]
async fn an_expired_room_reports_an_abandoned_game() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let millis = Duration::from_millis;
    let config = Config {
        room_empty: millis(300),
        tick_interval: millis(20),
        ..fast_config()
    };
    let server = start(dir.path(), fake.clone(), config).await;
    let ann = full(&fake, "Ann");
    let bob = full(&fake, "Bob");
    let (code, mut south, north) = table(&server, &ann, &bob).await;
    south.setup("random_fill").await;
    let local_ref = server.state.room_local_ref(&code).unwrap();
    south.leave().await;
    north.leave().await;
    let report = history_of(&fake, &local_ref).await;
    assert_eq!(report.end, HistoryEnd::Abandoned);
    assert!(!report.replay.available);
    for seat in &report.seats {
        assert_eq!(seat.result, SeatResult::None);
        assert_eq!(seat.end, SeatEnd::Abandoned);
        assert_eq!(seat.place, None);
    }
    let (status, _): (u16, Value) = server
        .get_as(&format!("/api/replays/{local_ref}"), &ann.token)
        .await;
    assert_eq!(status, 404);
}
