//! Shared accounts against the in-process fake from `game-accounts`: sign-in,
//! casual matches reported to accounts, the accounts queue and revocation.

mod common;

use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::{
    Client, Rng, StrictAccounts, TestServer, fast_config, play_against_bot, play_out, start_game,
};
use field_tactics_server::Config;
use field_tactics_server::accounts::Accounts;
use game_accounts::client::{AccountsClient, unix_now};
use game_accounts::fake::{FakeAccounts, FakeIssuer, FakeMatch};
use game_accounts::protocol::{
    AccessClaims, AccountKind, AccountsEvent, BotProfile, EventEnvelope, MatchSource, OutcomeKind,
    RoomStart, Seat, Terminal, TimeControl,
};
use game_accounts::store::Store;
use serde_json::{Value, json};
use uuid::Uuid;

const ISSUER: &str = "https://games.danteb.com";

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
    start_configured(dir, fake, fast_config()).await
}

async fn start_configured(dir: &Path, fake: Arc<FakeAccounts>, config: Config) -> TestServer {
    let server = TestServer::start(Config {
        state_dir: Some(dir.to_path_buf()),
        ..config
    })
    .await;
    let url = format!("sqlite:{}?mode=rwc", dir.join("game.db").display());
    let store = Store::connect(&url).await.unwrap();
    let transport = Arc::new(StrictAccounts(fake.clone()));
    let client = AccountsClient::with_transport(ISSUER, "stratego", store, transport, unix_now())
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
        .set_accounts(Accounts::new(client, "https://games.danteb.com/"))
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

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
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

/// Anything but a missing header has to be a good sign-in.
fn bad_sign_ins(fake: &FakeAccounts) -> Vec<String> {
    let now = unix_now();
    let claims = |aud: &str, exp| AccessClaims {
        iss: ISSUER.into(),
        sub: Uuid::new_v4(),
        sid: Uuid::new_v4(),
        aud: aud.into(),
        kind: AccountKind::Full,
        name: "Old".into(),
        flag: None,
        iat: now - 7200,
        exp,
        kv: 1,
    };
    vec![
        "garbage".into(),
        String::new(),
        fake.issuer.issue(&claims("stratego", now - 3600)),
        fake.issuer.issue(&claims("skyjo", now + 600)),
    ]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn casual_rooms_seat_players_without_an_account() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let (_, meta) = server.get("/api/meta").await;
    assert_eq!(meta["accounts"]["public_url"], "https://games.danteb.com");
    let (status, ann) = server
        .post("/api/rooms", &json!({ "name": "  An\u{7}n \n Lee " }))
        .await;
    assert_eq!(status, 201, "{ann}");
    assert_eq!(ann["room"]["names"][text(&ann, "seat")], "Ann Lee");
    let code = text(&ann, "code");
    let (status, bo) = server
        .post(
            &format!("/api/rooms/{code}/join"),
            &json!({ "name": "B".repeat(100) }),
        )
        .await;
    assert_eq!(status, 200, "{bo}");
    assert_ne!(bo["seat"], ann["seat"]);
    assert_eq!(
        bo["room"]["names"][text(&bo, "seat")],
        "B".repeat(24).as_str()
    );

    let mut first = server.connect_raw(code, text(&ann, "token")).await;
    let mut second = server.connect_raw(code, text(&bo, "token")).await;
    assert_eq!(first.until("welcome").await["role"], ann["seat"]);
    assert_eq!(second.until("welcome").await["role"], bo["seat"]);
    start_game(&mut first, &mut second).await;

    // The token gives the seat back, in the middle of a game too.
    first.leave().await;
    let mut first = server.connect_raw(code, text(&ann, "token")).await;
    let welcome = first.until("welcome").await;
    assert_eq!(welcome["role"], ann["seat"]);
    assert_eq!(welcome["room"]["phase"], "play");

    // Accounts never hears of a game nobody has an account in.
    first.send(json!({ "type": "resign" })).await;
    second.until("game_over").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fake.result_count(), 0);
    assert_eq!(fake.history_count(), 0);
    assert!(
        fake.calls()
            .iter()
            .all(|(method, path, _)| method != "PUT" || !path.starts_with("/internal/v1/matches/"))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_anonymous_seat_in_a_casual_room_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = server.create(json!({ "name": "Ann" })).await;
    server.state.begin_shutdown();
    server.state.accounts().unwrap().shutdown().await;
    drop(server);

    let server = start_with(dir.path(), fake).await;
    let mut socket = server.connect(&ann).await;
    let welcome = socket.until("welcome").await;
    assert_eq!(welcome["role"], ann.seat.as_str());
    assert_eq!(welcome["room"]["names"][&ann.seat], "Ann");
    assert_ne!(server.join(&ann.code, "Bo").await.seat, ann.seat);
}

/// Only a missing header means anonymous.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn casual_rooms_refuse_a_bad_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = server.create(json!({ "name": "Ann" })).await;
    let join = format!("/api/rooms/{}/join", ann.code);
    for token in bad_sign_ins(&fake) {
        for path in ["/api/rooms", join.as_str()] {
            let (status, body) = server
                .post_as(path, &json!({ "name": "Old" }), &token)
                .await;
            assert_eq!(
                (status, &body["code"]),
                (401, &json!("sign_in_required")),
                "{path} {token:?}"
            );
        }
    }
    assert_eq!(server.state.room_count(), 1);
    // The seat was never taken: the next player gets it.
    server.join(&ann.code, "Bo").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn rated_games_and_account_pages_need_an_account() {
    let dir = tempfile::tempdir().unwrap();
    let (server, _fake) = start(dir.path()).await;
    for body in [
        json!({ "name": "Ann", "rated": true }),
        json!({ "name": "Ann", "variant": "stratego", "bot": "recruit", "rated": true }),
    ] {
        let (status, error) = server.post("/api/rooms", &body).await;
        assert_eq!((status, &error["code"]), (400, &json!("bad_rated")));
    }
    assert_eq!(server.state.room_count(), 0);

    let ann = server.create(json!({ "name": "Ann" })).await;
    let (status, error) = server.get("/api/me/rooms").await;
    assert_eq!((status, &error["code"]), (401, &json!("sign_in_required")));
    let (status, _) = server.get_as("/api/me/rooms", &ann.token).await;
    assert_eq!(status, 401, "a room token is no sign-in");
    let (status, error) = server.post("/api/history/local", &json!({})).await;
    assert_eq!((status, &error["code"]), (401, &json!("sign_in_required")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_account_seat_is_only_resumed_by_its_account() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let (ann, bob) = (sign_in(&fake, "Ann"), sign_in(&fake, "Bob"));
    let (_, made) = server.post_as("/api/rooms", &json!({}), &ann.token).await;
    let code = text(&made, "code");

    // Asking by Ann's name gives the free seat, and then nothing.
    let guest = server.join(code, "Ann").await;
    assert_ne!(guest.seat, text(&made, "seat"));
    let join = format!("/api/rooms/{code}/join");
    let (status, full) = server.post(&join, &json!({ "name": "Ann" })).await;
    assert_eq!((status, &full["code"]), (409, &json!("room_full")));
    let (status, _) = server.post_as(&join, &json!({}), &bob.token).await;
    assert_eq!(status, 409);

    let mut socket = server.connect(&guest).await;
    assert_eq!(socket.until("welcome").await["role"], guest.seat.as_str());
    for token in ["", &bob.token, &guest.token] {
        let mut other = server.connect_signed_in(code, token).await;
        assert_eq!(other.expect_close().await, 4401);
    }
    let mut other = server.connect_raw(code, &ann.id.to_string()).await;
    assert_eq!(other.expect_close().await, 4401);

    let (status, again) = server.post_as(&join, &json!({}), &ann.token).await;
    assert_eq!((status, &again["seat"]), (200, &made["seat"]));
    let mut mine = server.connect_signed_in(code, &ann.token).await;
    assert_eq!(mine.until("welcome").await["role"], made["seat"]);
}

/// The server cannot check a token while it reconnects to accounts, or before
/// it has the key. That is no reason to send the player to sign in.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_token_that_cannot_be_checked_yet_is_tried_again() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let client = server.state.accounts().unwrap().client().clone();
    let ann = sign_in(&fake, "Ann");
    let (_, made) = server.post_as("/api/rooms", &json!({}), &ann.token).await;
    let code = text(&made, "code");

    let mut next = FakeIssuer::new(ISSUER);
    next.kid = "next-key".into();
    let now = unix_now();
    let newer = next.issue(&AccessClaims {
        iss: ISSUER.into(),
        sub: ann.id,
        sid: ann.sid,
        aud: "stratego".into(),
        kind: AccountKind::Full,
        name: "Ann".into(),
        flag: None,
        iat: now,
        exp: now + 600,
        kv: 1,
    });
    let mut keys = fake.issuer.jwks();
    let old_keys = keys.clone();
    keys.keys.extend(next.jwks().keys);

    for (token, reconnecting) in [(&ann.token, true), (&newer, false)] {
        client.verifier().replace_jwks(old_keys.clone()).unwrap();
        let mut playing = server.connect_signed_in(code, &ann.token).await;
        playing.until("welcome").await;
        if reconnecting {
            client.verifier().require_snapshot().unwrap();
        }
        let join = format!("/api/rooms/{code}/join");
        let party = party_link();
        for path in ["/api/rooms", &join, &party, "/api/history/local"] {
            let (status, error) = server.post_as(path, &json!({}), token).await;
            assert_eq!(
                (status, &error["code"]),
                (503, &json!("accounts_unavailable")),
                "{path}"
            );
        }
        let replay = format!("/api/replays/{}", "ab".repeat(16));
        for path in ["/api/me/rooms", &replay] {
            assert_eq!(server.get_as(path, token).await.0, 503, "{path}");
        }
        assert_eq!(server.get(&replay).await.0, 404);
        assert_eq!(server.state.room_count(), 1);

        let mut again = server.connect_signed_in(code, token).await;
        assert_eq!(again.until("error").await["code"], "accounts_unavailable");
        assert_eq!(again.expect_close().await, 1013);

        // The player already connected goes on playing.
        playing.send(json!({ "type": "ping" })).await;
        playing.until("pong").await;

        let snapshot = AccountsEvent::Snapshot {
            revoked_sids: vec![],
            suspended_accounts: vec![],
            keys: keys.clone(),
        };
        let envelope = EventEnvelope {
            seq: 0,
            event: snapshot,
        };
        client.apply_event(envelope, unix_now()).await.unwrap();
        let mut again = server.connect_signed_in(code, token).await;
        assert_eq!(again.until("welcome").await["role"], made["seat"]);
    }
}

static LOG: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct LogWriter;

impl Write for LogWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        LOG.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Tokens reach the server in addresses, headers and frames. None is logged,
/// not even at the most detailed level.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn tokens_are_never_logged() {
    tracing_subscriber::fmt()
        .with_env_filter("field_tactics_server=trace,tower_http=trace")
        .with_writer(|| LogWriter)
        .init();
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let (_, made) = server.post_as("/api/rooms", &json!({}), &ann.token).await;
    let code = text(&made, "code");
    let bo = server.join(code, "Bo").await;
    let sis = server.spectate(code, "Sis").await;
    let wrong = "leak-wrong-token";

    for token in [&bo.token, &sis.token] {
        let mut socket = server.connect_raw(code, token).await;
        socket.until("welcome").await;
        socket.leave().await;
    }
    server
        .connect_signed_in(code, &ann.token)
        .await
        .until("welcome")
        .await;
    for room in [code, "ZZZZZ"] {
        server.connect_raw(room, wrong).await.expect_close().await;
        let mut socket = server.connect_signed_in(room, wrong).await;
        socket.expect_close().await;
    }
    for path in ["/api/rooms", "/api/me/rooms", "/api/nowhere"] {
        let path = format!("{path}?token={wrong}");
        server.get_as(&path, wrong).await;
        server.post_as(&path, &json!({}), wrong).await;
    }

    let log = String::from_utf8(LOG.lock().unwrap().clone()).unwrap();
    for line in ["room created", "socket attached", "socket sign-in failed"] {
        assert!(log.contains(line), "{line}");
    }
    for token in [&ann.token, &bo.token, &sis.token, wrong] {
        assert!(!log.contains(token));
    }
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

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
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
    let [outcome] = &game.outcomes[..] else {
        panic!("expected one seat outcome, got {:?}", game.outcomes);
    };
    assert_eq!(outcome.kind, OutcomeKind::Resign);
    assert_eq!(outcome.seat, seat_of(ann.id));
}

/// Checks the report of a game played to its end, with `over` its last frame.
/// Accounts takes no seat outcome for a player who saw the game through, and
/// a refused one would hold the result back.
async fn check_played_out(fake: &FakeAccounts, code: &str, over: &Value, south: Uuid, north: Uuid) {
    let mut game = opened_match(fake, code).await;
    eventually("the result to reach accounts", || {
        game = fake.match_state(game.open.local_ref).unwrap();
        game.terminal.is_some()
    })
    .await;
    assert!(game.outcomes.is_empty(), "{:?}", game.outcomes);
    let Some(Terminal::Result(result)) = game.terminal else {
        panic!("expected a result, got {:?}", game.terminal);
    };
    let loser = match over["result"]["winner"].as_str() {
        Some("south") => Some(north),
        Some(_) => Some(south),
        None => None,
    };
    assert_eq!(result.placements.len(), 2);
    for seat in &game.open.seats {
        let placement = result.placements.iter().find(|p| p.seat == seat.seat);
        let place = if loser == Some(seat.account_id) { 2 } else { 1 };
        assert_eq!(placement.unwrap().place, place, "{over}");
    }
}

// More than one worker, here and in the queue test below: a move's commit blocks
// its thread, and would wait on the ledger's own writes if both shared one.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn games_played_to_the_end_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    for (body, draw) in [
        (json!({ "seat": "south" }), false),
        (
            json!({ "seat": "south", "rules": { "idle_plies_draw": 1 } }),
            true,
        ),
    ] {
        let (code, mut south, mut north) = signed_in_table(&server, &ann, &bob, body).await;
        let views = start_game(&mut south, &mut north).await;
        let over = play_out(&mut south, &mut north, &mut [], views, &mut Rng::new(7)).await;
        assert_eq!(over["result"]["winner"].is_null(), draw, "{over}");
        check_played_out(&fake, &code, &over, ann.id, bob.id).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_link_seats_accounts_and_gives_a_seat_back() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let link = format!("/api/party/{}", Uuid::new_v4());
    let ann = sign_in(&fake, "Ann");
    let bob = sign_in(&fake, "Bob");
    let mut opened = Vec::new();
    for who in [&ann, &bob, &ann] {
        let (status, body) = server
            .post_as(&link, &json!({ "player_name": "P" }), &who.token)
            .await;
        assert_eq!(status, 200, "{body}");
        assert!(body.get("token").is_none());
        opened.push(body);
    }
    assert_eq!(opened[0]["created"], true);
    assert_eq!(opened[1]["room_code"], opened[0]["room_code"]);
    assert_ne!(opened[1]["seat"], opened[0]["seat"]);
    assert_eq!(opened[2]["seat"], opened[0]["seat"]);
    assert_eq!(opened[2]["created"], false);
}

fn party_link() -> String {
    format!("/api/party/{}", Uuid::new_v4())
}

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key}: {body}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_seats_players_without_an_account() {
    let dir = tempfile::tempdir().unwrap();
    let (server, _fake) = start(dir.path()).await;
    let link = party_link();
    let (status, mom) = server
        .post(&link, &json!({ "player_name": "  Mo\u{7}m \n Smith " }))
        .await;
    assert_eq!(status, 200, "{mom}");
    assert_eq!(mom["room"]["names"][text(&mom, "seat")], "Mom Smith");
    let (status, dad) = server
        .post(&link, &json!({ "player_name": "D".repeat(100) }))
        .await;
    assert_eq!(status, 200, "{dad}");
    assert_eq!(
        dad["room"]["names"][text(&dad, "seat")],
        "D".repeat(24).as_str()
    );
    let code = text(&mom, "room_code");
    let mut first = server.connect_raw(code, text(&mom, "token")).await;
    let mut second = server.connect_raw(code, text(&dad, "token")).await;
    assert_eq!(first.until("welcome").await["role"], mom["seat"]);
    assert_eq!(second.until("welcome").await["role"], dad["seat"]);
    start_game(&mut first, &mut second).await;

    let watcher = server.spectate(code, "Sis").await;
    let mut watching = server.connect(&watcher).await;
    assert_eq!(watching.until("welcome").await["role"], "spectator");
}

/// Only a missing header means anonymous.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_refuses_a_bad_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let link = party_link();
    for token in bad_sign_ins(&fake) {
        let (status, body) = server
            .post_as(&link, &json!({ "player_name": "Old" }), &token)
            .await;
        assert_eq!(
            (status, &body["code"]),
            (401, &json!("sign_in_required")),
            "{token:?}"
        );
    }
    assert_eq!(server.state.room_count(), 0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_and_an_anonymous_token_stay_in_their_own_room() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let ann = sign_in(&fake, "Ann");
    let party = Uuid::new_v4();
    let link = format!("/api/party/{party}");
    let (_, mom) = server.post(&link, &json!({ "player_name": "Mom" })).await;

    // Naming a party in an ordinary request changes nothing.
    let room = server
        .create(json!({ "name": "Mom", "party": party }))
        .await;
    let (_, again) = server
        .post_as(&link, &json!({ "variant": "stratego" }), &ann.token)
        .await;
    assert_eq!(again["room_code"], mom["room_code"]);

    // An anonymous token opens nothing in another room, and no token at all
    // means signing in.
    let mut socket = server.connect_raw(&room.code, text(&mom, "token")).await;
    assert_eq!(socket.expect_close().await, 4401);
    let mut socket = server
        .connect_signed_in(&room.code, text(&mom, "token"))
        .await;
    assert_eq!(socket.expect_close().await, 4401);
}

/// A room the accounts queue made takes no anonymous player by any route.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_matched_room_takes_no_anonymous_player() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let (ann, bob) = (sign_in(&fake, "Ann"), sign_in(&fake, "Bob"));
    let (_, mom) = server
        .post(&party_link(), &json!({ "player_name": "Mom" }))
        .await;
    let seat = |seat, who: &Signed| Seat {
        seat,
        account_id: who.id,
        bot: false,
    };
    let event = AccountsEvent::CreateRoom {
        request_id: Uuid::new_v4(),
        seats: vec![seat(0, &ann), seat(1, &bob)],
        pool: "stratego:1v1".into(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        variant: "stratego".into(),
        rated: true,
        time_control: TimeControl::Realtime { turn_secs: 60 },
        start: RoomStart::OnJoin,
        join_deadline: Some(unix_now() + 60),
    };
    publish_until(&fake, event, || !server.state.rooms_for(ann.id).is_empty()).await;
    let code = server.state.rooms_for(ann.id)[0].room.code.clone();
    let join = format!("/api/rooms/{code}/join");
    // Neither before the players arrive nor once one of them has.
    for arrived in [false, true] {
        for name in ["x", "Ann"] {
            let (status, refused) = server.post(&join, &json!({ "name": name })).await;
            assert_eq!((status, &refused["code"]), (409, &json!("room_full")));
        }
        let mut socket = server.connect_raw(&code, text(&mom, "token")).await;
        assert_eq!(socket.expect_close().await, 4401);
        if !arrived {
            let mut early = server.connect_signed_in(&code, &ann.token).await;
            early.until("welcome").await;
            early.leave().await;
        }
    }

    let mut south = server.connect_signed_in(&code, &ann.token).await;
    let mut north = server.connect_signed_in(&code, &bob.token).await;
    south.until("welcome").await;
    north.until("welcome").await;
    assert!(opened_match(&fake, &code).await.open.rated);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_seat_belongs_to_whoever_took_it() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let (ann, bob) = (sign_in(&fake, "Ann"), sign_in(&fake, "Bob"));
    let link = party_link();
    let (_, made) = server.post_as(&link, &json!({}), &ann.token).await;
    let (_, mom) = server.post(&link, &json!({ "player_name": "Mom" })).await;
    let code = text(&made, "room_code");

    // Mom's token gives her own seat, never Ann's.
    assert_ne!(mom["seat"], made["seat"]);
    let mut socket = server.connect_raw(code, text(&mom, "token")).await;
    assert_eq!(socket.until("welcome").await["role"], mom["seat"]);
    // Nobody else gets either seat: not by name, not as another account.
    let (status, _) = server.post(&link, &json!({ "player_name": "Ann" })).await;
    assert_eq!(status, 409);
    let (status, _) = server.post_as(&link, &json!({}), &bob.token).await;
    assert_eq!(status, 409);
    let mut other = server.connect_signed_in(code, &bob.token).await;
    assert_eq!(other.expect_close().await, 4401);
    // Ann's id is no secret, and it is no key either.
    let mut other = server.connect_raw(code, &ann.id.to_string()).await;
    assert_eq!(other.expect_close().await, 4401);

    // Ann signing out disconnects Ann and leaves Mom alone.
    let mut first = server.connect_signed_in(code, &ann.token).await;
    assert_eq!(first.until("welcome").await["role"], made["seat"]);
    fake.publish(AccountsEvent::Revoked {
        sid: ann.sid,
        until: unix_now() + 600,
    });
    assert_eq!(first.expect_close().await, 4401);
    socket.drain(Duration::from_millis(200)).await;
    assert_eq!(socket.closed, None);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn an_anonymous_party_seat_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let link = party_link();
    let (_, mom) = server.post(&link, &json!({ "player_name": "Mom" })).await;
    server.state.begin_shutdown();
    server.state.accounts().unwrap().shutdown().await;
    drop(server);

    let server = start_with(dir.path(), fake).await;
    let code = text(&mom, "room_code");
    let mut socket = server.connect_raw(code, text(&mom, "token")).await;
    let welcome = socket.until("welcome").await;
    assert_eq!(welcome["role"], mom["seat"]);
    assert_eq!(welcome["room"]["names"][text(&mom, "seat")], "Mom");
    let (status, dad) = server.post(&link, &json!({ "player_name": "Dad" })).await;
    assert_eq!(status, 200, "{dad}");
    assert_eq!(dad["room_code"], mom["room_code"]);
    assert_eq!(dad["created"], false);
}

/// Even with a stored room that claims to be rated, and after a rematch.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_party_game_is_never_rated() {
    let dir = tempfile::tempdir().unwrap();
    let (server, fake) = start(dir.path()).await;
    let (ann, bob) = (sign_in(&fake, "Ann"), sign_in(&fake, "Bob"));
    let link = party_link();
    let (_, made) = server
        .post_as(&link, &json!({ "rated": true }), &ann.token)
        .await;
    let code = text(&made, "room_code");
    server.state.begin_shutdown();
    server.state.accounts().unwrap().shutdown().await;
    drop(server);
    let changed = field_tactics_server::store::Store::open(dir.path())
        .unwrap()
        .execute_for_tests(
            "UPDATE game_rooms SET config = replace(config, '\"rated\":false', '\"rated\":true')
             WHERE config LIKE '%\"rated\":false%'",
        )
        .unwrap();
    assert_eq!(changed, 1);

    let server = start_with(dir.path(), fake.clone()).await;
    let (status, joined) = server.post_as(&link, &json!({}), &bob.token).await;
    assert_eq!(status, 200, "{joined}");
    let mut first = server.connect_signed_in(code, &ann.token).await;
    let mut second = server.connect_signed_in(code, &bob.token).await;
    first.until("welcome").await;
    second.until("welcome").await;
    assert!(!opened_match(&fake, code).await.open.rated);
    start_game(&mut first, &mut second).await;
    first.send(json!({ "type": "resign" })).await;
    for client in [&mut first, &mut second] {
        client.until("game_over").await;
        client.send(json!({ "type": "rematch" })).await;
    }
    first.view_where("game 2", |f| f["game"] == 2).await;
    eventually("the party result", || fake.result_count() == 1).await;
    let opened = || {
        fake.calls()
            .iter()
            .filter(|(method, path, _)| {
                method == "PUT" && path.starts_with("/internal/v1/matches/")
            })
            .filter_map(|(_, path, _)| path.rsplit('/').next()?.parse::<Uuid>().ok())
            .filter_map(|id| fake.match_state(id))
            .map(|m| (m.open.local_ref, m.open.rated))
            .collect::<std::collections::HashMap<_, _>>()
    };
    eventually("both matches", || opened().len() == 2).await;
    assert!(opened().values().all(|rated| !rated));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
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

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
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
    assert!(opened_match(&fake, &code).await.open.rated);
    let views = start_game(&mut south, &mut north).await;
    let over = play_out(&mut south, &mut north, &mut [], views, &mut Rng::new(7)).await;
    assert!(over["result"]["winner"].is_string(), "{over}");
    check_played_out(&fake, &code, &over, ann.id, bob.id).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn queue_room_with_an_unknown_bot_is_declined() {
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

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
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

const BOT_IDS: [(&str, u128); 2] = [("stratego-recruit", 0xB0), ("stratego-general", 0xB1)];

/// Accounts' bot profiles for the Stratego Recruit and General.
fn stratego_bots() -> Vec<BotProfile> {
    BOT_IDS
        .iter()
        .map(|(strategy, id)| BotProfile {
            strategy: (*strategy).into(),
            strategy_version: field_tactics_server::bots::STRATEGY_VERSION.into(),
            account_id: Uuid::from_u128(*id),
            name: format!("Bot-{id:x}"),
        })
        .collect()
}

/// The match opened for room `code`, once accounts has it.
async fn opened_match(fake: &FakeAccounts, code: &str) -> FakeMatch {
    let mut found = None;
    eventually("the match to open", || {
        found = fake.calls().iter().find_map(|(method, path, _)| {
            let id = (method == "PUT")
                .then(|| path.strip_prefix("/internal/v1/matches/"))
                .flatten()?
                .parse::<Uuid>()
                .ok()?;
            fake.match_state(id).filter(|m| m.open.room_code == code)
        });
        found.is_some()
    })
    .await;
    found.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn a_bot_seat_is_reported_with_its_bot_account() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(stratego_bots());
    let server = start_with(dir.path(), fake.clone()).await;
    let ann = sign_in(&fake, "Ann");
    let (status, created) = server
        .post_as(
            "/api/rooms",
            &json!({ "variant": "stratego", "bot": "recruit", "seat": "south" }),
            &ann.token,
        )
        .await;
    assert_eq!(status, 201, "{created}");
    let code = created["code"].as_str().unwrap().to_string();
    let (_, room) = server.get(&format!("/api/rooms/{code}")).await;
    assert_eq!(room["bots"]["north"], "recruit");
    assert_eq!(room["names"]["north"], "Bot-b0", "{room}");

    let game = opened_match(&fake, &code).await;
    assert_eq!(game.open.source, MatchSource::Room);
    assert_eq!(game.open.pool, "stratego:casual");
    assert!(!game.open.rated);
    let bot = game.open.seats.iter().find(|s| s.bot).unwrap();
    assert_eq!(bot.account_id, Uuid::from_u128(0xB0));
    assert_eq!(bot.seat, 1);

    let mut client = server.connect_signed_in(&code, &ann.token).await;
    client.until("welcome").await;
    client.setup("random_fill").await;
    client.setup("ready").await;
    client.view_in_phase("play").await;
    client.send(json!({ "type": "resign" })).await;
    client.until("game_over").await;
    eventually("the result", || fake.result_count() == 1).await;
}

/// Humans never win or lose rating points to a bot: asking for a rated
/// private room is refused, with or without a bot.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn games_against_bots_are_never_rated() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(stratego_bots());
    let server = start_with(dir.path(), fake.clone()).await;
    let ann = sign_in(&fake, "Ann");
    for body in [
        json!({ "variant": "stratego", "bot": "general", "rated": true }),
        json!({ "variant": "stratego", "rated": true }),
    ] {
        let (status, error) = server.post_as("/api/rooms", &body, &ann.token).await;
        assert_eq!(
            (status, &error["code"]),
            (400, &json!("bad_rated")),
            "{body}"
        );
    }

    // The queue cannot make one rated either.
    let request_id = Uuid::new_v4();
    let event = AccountsEvent::CreateRoom {
        request_id,
        seats: vec![
            Seat {
                seat: 0,
                account_id: Uuid::from_u128(0xB1),
                bot: true,
            },
            Seat {
                seat: 1,
                account_id: ann.id,
                bot: false,
            },
        ],
        pool: "stratego:1v1".into(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        variant: "stratego".into(),
        rated: true,
        time_control: TimeControl::Realtime { turn_secs: 0 },
        start: RoomStart::OnJoin,
        join_deadline: Some(unix_now() + 60),
    };
    let ack_path = format!("/internal/v1/room-requests/{request_id}");
    publish_until(&fake, event, || {
        fake.calls().iter().any(|(_, path, body)| {
            *path == ack_path && body.as_ref().is_some_and(|b| b["state"] == "failed")
        })
    })
    .await;
}
/// While accounts is unreachable nobody can vouch for the clocks, so a turn
/// timer that runs out is extended rather than forfeited; once accounts is
/// back the forfeit applies.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn forfeits_are_withheld_while_accounts_is_unreachable() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(stratego_bots());
    let config = Config {
        timer_options: vec![1],
        timer_unit: Duration::from_millis(300),
        tick_interval: Duration::from_millis(20),
        ..fast_config()
    };
    let server = start_configured(dir.path(), fake.clone(), config).await;
    let ann = sign_in(&fake, "Ann");
    let (status, created) = server
        .post_as(
            "/api/rooms",
            &json!({ "variant": "stratego", "bot": "recruit", "seat": "south", "timer_seconds": 1 }),
            &ann.token,
        )
        .await;
    assert_eq!(status, 201, "{created}");
    let code = created["code"].as_str().unwrap().to_string();
    opened_match(&fake, &code).await;
    let mut client = server.connect_signed_in(&code, &ann.token).await;
    client.until("welcome").await;

    // Accounts goes away (a failed health poll) before the clocks start;
    // the background poller's first poll lands before that.
    let accounts = server.state.accounts().unwrap();
    eventually("accounts healthy", || accounts.client().penalties_allowed()).await;
    for _ in 0..20 {
        if !accounts.client().penalties_allowed() {
            break;
        }
        fake.fail_next(503);
        accounts.client().poll_health().await;
    }
    assert!(!accounts.client().penalties_allowed());

    client.setup("random_fill").await;
    client.setup("ready").await;
    client
        .view_where("ann on turn", |f| {
            f["view"]["phase"] == "play" && f["view"]["turn"] == "south"
        })
        .await;
    // Several turn periods pass without a forfeit.
    let window = tokio::time::Instant::now() + Duration::from_millis(1500);
    while let Some(left) = window.checked_duration_since(tokio::time::Instant::now()) {
        let _ = client.try_frame(left).await;
    }
    assert!(
        client.log.iter().all(|f| f["type"] != "game_over"),
        "forfeited while accounts was unreachable: {:?}",
        client.log.iter().find(|f| f["type"] == "game_over")
    );
    assert_eq!(fake.result_count(), 0);

    accounts.client().poll_health().await;
    assert!(accounts.client().penalties_allowed());
    let over = client.until("game_over").await;
    assert_eq!(over["result"]["winner"], "north");
    assert_eq!(over["result"]["reason"], "timeout");
    eventually("the forfeit result", || fake.result_count() == 1).await;
    let game = opened_match(&fake, &code).await;
    let kinds: Vec<_> = game.outcomes.iter().map(|o| o.kind.clone()).collect();
    assert_eq!(kinds, [OutcomeKind::Timeout]);
}

/// Forward-compatible: should the accounts queue seat a bot, the room seats
/// the engine bot and opens the match with it.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn queue_room_with_a_known_bot_seats_the_engine_bot() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    fake.set_bots(stratego_bots());
    let server = start_with(dir.path(), fake.clone()).await;
    let ann = sign_in(&fake, "Ann");
    let request_id = Uuid::new_v4();
    let event = AccountsEvent::CreateRoom {
        request_id,
        seats: vec![
            Seat {
                seat: 0,
                account_id: Uuid::from_u128(0xB1),
                bot: true,
            },
            Seat {
                seat: 1,
                account_id: ann.id,
                bot: false,
            },
        ],
        pool: "stratego:casual".into(),
        rules_version: field_tactics_core::RULES_REV.to_string(),
        variant: "stratego".into(),
        rated: false,
        time_control: TimeControl::Realtime { turn_secs: 0 },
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
    let mut client = server.connect_signed_in(&code, &ann.token).await;
    let welcome = client.until("welcome").await;
    assert_eq!(welcome["role"], "north");
    let game = opened_match(&fake, &code).await;
    assert_eq!(game.open.source, MatchSource::Queue);
    assert!(game.open.seats.iter().any(|s| s.bot && s.seat == 0));
    client.room_where(|r| r["phase"] == "setup").await;
    client.setup("random_fill").await;
    client.setup("ready").await;
    let mut rng = Rng::new(5);
    play_against_bot(&mut client, "north", &mut rng).await;
    eventually("the result", || fake.result_count() == 1).await;
}
