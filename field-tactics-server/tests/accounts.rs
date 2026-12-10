//! Shared accounts against the in-process fake from `game-accounts`: sign-in,
//! casual matches reported to accounts, the accounts queue and revocation.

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
    AccessClaims, AccountKind, AccountsEvent, EventEnvelope, RoomStart, Seat, Terminal, TimeControl,
};
use game_accounts::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://accounts.danteb.com";

struct Signed {
    id: Uuid,
    sid: Uuid,
    token: String,
}

fn sign_in(fake: &FakeAccounts, name: &str) -> Signed {
    let now = unix_now();
    let claims = AccessClaims {
        iss: ISSUER.into(),
        sub: Uuid::new_v4(),
        sid: Uuid::new_v4(),
        aud: "stratego".into(),
        kind: AccountKind::Full,
        name: name.into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    };
    Signed {
        id: claims.sub,
        sid: claims.sid,
        token: fake.issuer.issue(&claims),
    }
}

async fn start(dir: &Path) -> (TestServer, Arc<FakeAccounts>) {
    let fake = Arc::new(FakeAccounts::default());
    (start_with(dir, fake.clone()).await, fake)
}

async fn start_with(dir: &Path, fake: Arc<FakeAccounts>) -> TestServer {
    let server = TestServer::start(Config {
        state_dir: Some(dir.to_path_buf()),
        ..fast_config()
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
    // Let the event stream subscribe before a test publishes anything.
    tokio::time::sleep(Duration::from_millis(300)).await;
    server
}

/// Publishes `event` until `check` holds: a freshly started event stream may
/// not have subscribed yet, and queue requests are idempotent.
async fn publish_until(fake: &FakeAccounts, event: AccountsEvent, mut check: impl FnMut() -> bool) {
    for attempt in 0..100 {
        if attempt % 10 == 0 {
            fake.publish(event.clone());
        }
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("accounts never saw the room request answered");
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

#[tokio::test]
async fn accounts_off_ignores_bearer_and_stays_anonymous() {
    let server = TestServer::start(fast_config()).await;
    let (status, meta) = server.get("/api/meta").await;
    assert_eq!(status, 200);
    assert!(meta.get("accounts").is_none());
    let (status, body) = server
        .post_as("/api/rooms", &json!({ "name": "Ann" }), "not-a-jwt")
        .await;
    assert_eq!(status, 201, "{body}");
    assert!(body["token"].is_string());
    let (status, _) = server.get_as("/api/me/rooms", "not-a-jwt").await;
    assert_eq!(status, 404);
}

#[tokio::test]
async fn accounts_on_requires_sign_in_to_seat_players() {
    let dir = tempfile::tempdir().unwrap();
    let (server, _fake) = start(dir.path()).await;
    let (_, meta) = server.get("/api/meta").await;
    assert_eq!(
        meta["accounts"]["public_url"],
        "https://accounts.danteb.com"
    );
    let (status, body) = server.post("/api/rooms", &json!({ "name": "Ann" })).await;
    assert_eq!(status, 401);
    assert_eq!(body["code"], "sign_in_required");
    let (status, _) = server
        .post_as("/api/rooms", &json!({ "name": "Ann" }), "garbage")
        .await;
    assert_eq!(status, 401);
}

/// Creates a room as `a`, joins as `b`, and connects both by Hello.
async fn signed_in_table(
    server: &TestServer,
    a: &Signed,
    b: &Signed,
    body: Value,
) -> (String, Client, Client) {
    let (status, created) = server.post_as("/api/rooms", &body, &a.token).await;
    assert_eq!(status, 201, "{created}");
    assert!(
        created.get("token").is_none(),
        "account seats get no room token"
    );
    let code = created["code"].as_str().unwrap().to_string();
    let (status, joined) = server
        .post_as(
            &format!("/api/rooms/{code}/join"),
            &json!({ "name": "P" }),
            &b.token,
        )
        .await;
    assert_eq!(status, 200, "{joined}");
    let mut first = server.connect_signed_in(&code, &a.token).await;
    let mut second = server.connect_signed_in(&code, &b.token).await;
    first.until("welcome").await;
    second.until("welcome").await;
    if created["seat"] == "south" {
        (code, first, second)
    } else {
        (code, second, first)
    }
}

#[tokio::test]
async fn casual_game_is_opened_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    let (code, mut south, mut north) =
        signed_in_table(&server, &ann, &bob, json!({ "seat": "south" })).await;

    let (status, mine) = server.get_as("/api/me/rooms", &ann.token).await;
    assert_eq!(status, 200);
    assert_eq!(mine["rooms"][0]["room"]["code"], code);
    assert_eq!(mine["rooms"][0]["seat"], "south");

    // Rejoining with the same account returns the same seat.
    let (status, again) = server
        .post_as(
            &format!("/api/rooms/{code}/join"),
            &json!({ "name": "P" }),
            &bob.token,
        )
        .await;
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["seat"], "north");

    start_game(&mut south, &mut north).await;
    south.send(json!({ "type": "resign" })).await;
    north.until("game_over").await;

    eventually("the result to reach accounts", || fake.result_count() == 1).await;
    let id = fake
        .calls()
        .iter()
        .find_map(|(method, path, _)| {
            (method == "PUT")
                .then(|| path.strip_prefix("/internal/v1/matches/"))
                .flatten()
                .and_then(|id| id.parse::<Uuid>().ok())
        })
        .expect("the match was opened");
    let game = fake.match_state(id).unwrap();
    assert!(!game.open.rated);
    assert_eq!(game.open.room_code, code);
    assert!(game.open.pool.ends_with(":casual"), "{}", game.open.pool);
    let seat_of = |account| {
        game.open
            .seats
            .iter()
            .find(|s| s.account_id == account)
            .unwrap()
            .seat
    };
    let Some(Terminal::Result(result)) = game.terminal else {
        panic!("expected a result, got {:?}", game.terminal);
    };
    let place = |seat| {
        result
            .placements
            .iter()
            .find(|p| p.seat == seat)
            .unwrap()
            .place
    };
    assert_eq!(place(seat_of(bob.id)), 1);
    assert_eq!(place(seat_of(ann.id)), 2);
}

#[tokio::test]
async fn socket_without_hello_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let (_, created) = server
        .post_as("/api/rooms", &json!({ "name": "Ann" }), &ann.token)
        .await;
    let code = created["code"].as_str().unwrap();
    let mut socket = server.connect_signed_in(code, "forged").await;
    assert_eq!(socket.expect_close().await, 4401);
}

#[tokio::test]
async fn revoked_session_is_closed() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    let (_, mut south, mut north) =
        signed_in_table(&server, &ann, &bob, json!({ "seat": "south" })).await;
    fake.publish(AccountsEvent::Revoked {
        sid: ann.sid,
        until: unix_now() + 600,
    });
    assert_eq!(south.expect_close().await, 4401);
    north.drain(Duration::from_millis(200)).await;
    assert_eq!(north.closed, None);
}

#[tokio::test]
async fn queue_room_opens_when_both_players_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    let request_id = Uuid::new_v4();
    let event = AccountsEvent::CreateRoom {
        request_id,
        seats: vec![
            Seat {
                seat: 0,
                account_id: ann.id,
                bot: false,
            },
            Seat {
                seat: 1,
                account_id: bob.id,
                bot: false,
            },
        ],
        pool: "stratego:1v1".into(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        variant: "stratego".into(),
        rated: true,
        time_control: TimeControl::Realtime { turn_secs: 60 },
        start: RoomStart::OnJoin,
        join_deadline: Some(unix_now() + 60),
    };
    let ack_path = format!("/internal/v1/room-requests/{request_id}");
    let mut code = String::new();
    publish_until(&fake, event, || {
        let ack = fake
            .calls()
            .into_iter()
            .find(|(_, path, _)| *path == ack_path)
            .and_then(|(_, _, body)| body);
        if let Some(body) = ack {
            assert_eq!(body["state"], "created", "{body}");
            code = body["room_code"].as_str().unwrap().to_string();
            true
        } else {
            false
        }
    })
    .await;

    // Not a public room: an anonymous or third-party join is refused.
    let carol = sign_in(&fake, "Carol");
    let (status, _) = server
        .post_as(
            &format!("/api/rooms/{code}/join"),
            &json!({ "name": "P" }),
            &carol.token,
        )
        .await;
    assert_ne!(status, 200);

    let mut south = server.connect_signed_in(&code, &ann.token).await;
    let mut north = server.connect_signed_in(&code, &bob.token).await;
    // Moves are refused with `match_starting` until accounts acks the open.
    for client in [&mut south, &mut north] {
        let welcome = client.until("welcome").await;
        if welcome["room"]["phase"] != "setup" {
            client.room_where(|r| r["phase"] == "setup").await;
        }
    }
    assert!(
        fake.calls()
            .iter()
            .any(|(method, path, _)| method == "PUT" && path.starts_with("/internal/v1/matches/"))
    );
    start_game(&mut south, &mut north).await;
    north.send(json!({ "type": "resign" })).await;
    south.until("game_over").await;
    eventually("the rated result", || fake.result_count() == 1).await;
}

#[tokio::test]
async fn queue_room_with_bots_is_declined() {
    let dir = tempfile::tempdir().unwrap();
    let (_server, fake) = start(dir.path()).await;
    let request_id = Uuid::new_v4();
    let event = AccountsEvent::CreateRoom {
        request_id,
        seats: vec![
            Seat {
                seat: 0,
                account_id: Uuid::new_v4(),
                bot: false,
            },
            Seat {
                seat: 1,
                account_id: Uuid::new_v4(),
                bot: true,
            },
        ],
        pool: "stratego:1v1".into(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        variant: "stratego".into(),
        rated: false,
        time_control: TimeControl::Realtime { turn_secs: 0 },
        start: RoomStart::Immediate,
        join_deadline: None,
    };
    let ack_path = format!("/internal/v1/room-requests/{request_id}");
    publish_until(&fake, event, || {
        fake.calls().iter().any(|(_, path, body)| {
            *path == ack_path && body.as_ref().is_some_and(|b| b["state"] == "failed")
        })
    })
    .await;
}

#[tokio::test]
async fn reported_game_resumes_after_a_restart_and_still_reports() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    let (code, mut south, mut north) = signed_in_table(
        &server,
        &ann,
        &bob,
        json!({ "seat": "south", "variant": "stratego" }),
    )
    .await;
    start_game(&mut south, &mut north).await;
    let hash = server.state.room_state_hash(&code).unwrap();
    server.state.begin_shutdown();
    for mut client in [south, north] {
        client.expect_error("server_updating").await;
        assert_eq!(client.expect_close().await, 1012);
    }
    server.state.accounts().unwrap().shutdown().await;
    drop(server);

    let server = start_with(dir.path(), fake.clone()).await;
    assert_eq!(server.state.room_state_hash(&code), Some(hash));
    let mut south = server.connect_signed_in(&code, &ann.token).await;
    let mut north = server.connect_signed_in(&code, &bob.token).await;
    south.until("welcome").await;
    north.until("welcome").await;
    north.send(json!({ "type": "resign" })).await;
    south.until("game_over").await;
    eventually("the result after the restart", || fake.result_count() == 1).await;
    let terminals = fake
        .calls()
        .iter()
        .filter(|(_, path, _)| path.ends_with("/abandon"))
        .count();
    assert_eq!(terminals, 0, "a resumed game must not be abandoned");
}
