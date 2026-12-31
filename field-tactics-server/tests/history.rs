//! Game history reported to accounts (`PUT /internal/v1/history/{id}`) and
//! the account-gated replay endpoint, against the in-process fake.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use common::{Client, StrictAccounts, TestServer, fast_config, start_game};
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

const ISSUER: &str = "https://games.danteb.com";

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
async fn an_anonymous_party_seat_is_reported_as_anonymous() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = start(dir.path(), fake.clone(), fast_config()).await;
    let ann = full(&fake, "Ann");
    let link = format!("/api/party/{}", Uuid::new_v4());
    let (status, made) = server.post_as(&link, &json!({}), &ann.token).await;
    assert_eq!(status, 200, "{made}");
    let (status, mom) = server.post(&link, &json!({ "player_name": "Mom" })).await;
    assert_eq!(status, 200, "{mom}");
    let code = made["room_code"].as_str().unwrap();
    let mut first = server.connect_signed_in(code, &ann.token).await;
    let mut second = server
        .connect_raw(code, mom["token"].as_str().unwrap())
        .await;
    first.until("welcome").await;
    second.until("welcome").await;
    start_game(&mut first, &mut second).await;
    let local_ref = server.state.room_local_ref(code).unwrap();
    let watcher = server.spectate(code, "Sis").await;
    let mut watching = server.connect(&watcher).await;
    watching.until("welcome").await;
    second.send(json!({ "type": "resign" })).await;

    // Only Ann may open the server's replay, so only she is told its id.
    assert_eq!(
        first.until("game_over").await["local_ref"],
        local_ref.as_str()
    );
    for client in [&mut second, &mut watching] {
        let over = client.until("game_over").await;
        assert!(over["record"].is_object());
        assert!(over.get("local_ref").is_none());
    }
    let token = mom["token"].as_str().unwrap();
    let mut second = server.connect_raw(code, token).await;
    let welcome = second.until("welcome").await;
    assert!(welcome["record"].is_object());
    assert!(welcome.get("local_ref").is_none());
    let mut first = server.connect_signed_in(code, &ann.token).await;
    assert_eq!(
        first.until("welcome").await["local_ref"],
        local_ref.as_str()
    );
    let path = format!("/api/replays/{local_ref}");
    // Accounts knows the game by the same id as a UUID, and links it that way.
    let id = local_ref.parse::<Uuid>().unwrap();
    history_of(&fake, &id.to_string()).await;
    let linked = format!("/api/replays/{}", id.hyphenated());
    let other = full(&fake, "Eve");
    for path in [&path, &linked] {
        assert_eq!(server.get(path).await.0, 404);
        assert_eq!(server.get_as(path, token).await.0, 404);
        assert_eq!(server.get_as(path, &other.token).await.0, 404);
        assert_eq!(server.get_as(path, &ann.token).await.0, 200, "{path}");
    }
    let (_, stored) = server.get_as(&path, &ann.token).await;
    assert_eq!(server.get_as(&linked, &ann.token).await.1, stored);

    let report = history_of(&fake, &local_ref).await;
    assert!(!report.rated);
    let seat = report
        .seats
        .iter()
        .find(|s| s.kind == HistorySeatKind::Anonymous)
        .expect("an anonymous seat");
    assert_eq!(seat.account_id, None);
    assert_eq!(seat.display_name.as_deref(), Some("Mom"));
    assert!(report.seats.iter().any(|s| s.account_id == Some(ann.id)));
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

// Browser-played games (`POST /api/history/local`).

const LOCAL: &str = "/api/history/local";

/// A Stratego game played out with the core engine, as a browser would.
/// `resign` makes the south (human) seat resign at once; otherwise the game
/// is played with random legal moves until it ends.
fn local_game(seed: u64, resign: bool) -> Value {
    use field_tactics_core::{AnyGame, Phase, Player, stratego::RuleSet};
    let mut game = AnyGame::new_stratego(RuleSet::default(), seed);
    for player in Player::BOTH {
        game.setup_random_fill(player).unwrap();
        game.setup_ready(player).unwrap();
    }
    let mut rng = common::Rng::new(seed);
    if resign {
        game.resign(Player::South).unwrap();
    }
    while game.phase() == Phase::Play {
        let turn = game.turn();
        let legal = game.view(Some(turn)).legal_cells();
        let (from, to) = legal[rng.below(legal.len())];
        game.play_cells(turn, from, to).unwrap();
    }
    serde_json::to_value(game.record().unwrap()).unwrap()
}

fn submission(client_game_id: &str, game: Value) -> Value {
    json!({
        "schema": 1,
        "client_game_id": client_game_id,
        "rules_rev": field_tactics_core::RULES_REV,
        "engine_build": "test",
        "started_at": "2020-01-01T00:00:00Z",
        "ended_at": "2020-01-01T00:10:00Z",
        "human_seat": 0,
        "record": { "difficulty": "commander", "game": game },
    })
}

async fn local_server(dir: &Path, fake: Arc<FakeAccounts>) -> TestServer {
    fake.set_bots(vec![BotProfile {
        strategy: "stratego-commander".into(),
        strategy_version: field_tactics_server::bots::STRATEGY_VERSION.into(),
        account_id: Uuid::from_u128(0xB0),
        name: "Bot-b0".into(),
    }]);
    start(dir, fake, fast_config()).await
}

#[tokio::test]
async fn a_local_game_is_verified_stored_and_reported() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = local_server(dir.path(), fake.clone()).await;
    let ann = full(&fake, "Ann");
    let body = submission("game-1", local_game(3, false));
    let (status, stored) = server.post_as(LOCAL, &body, &ann.token).await;
    assert_eq!(status, 200, "{stored}");
    assert_eq!(stored["status"], "stored");
    let local_ref = stored["local_ref"].as_str().unwrap().to_string();
    assert_eq!(stored["replay_url"], format!("/replay/{local_ref}"));
    let expected = Uuid::new_v5(
        &field_tactics_server::local::NAMESPACE,
        format!("stratego:{}:game-1", ann.id).as_bytes(),
    );
    assert_eq!(local_ref, expected.simple().to_string());

    let report = history_of(&fake, &local_ref).await;
    assert_eq!(report.end, HistoryEnd::Completed);
    assert!(!report.rated);
    assert_eq!(report.pool, "stratego:casual");
    assert_eq!(report.facets["mode"], "local");
    assert!(report.replay.available);
    // The claimed times are years before receipt, so the end is kept, and
    // the start is believed (it is before the end, within a week).
    assert_eq!(report.duration_secs, 600);
    let human = &report.seats[0];
    assert_eq!(human.kind, HistorySeatKind::Full);
    assert_eq!(human.account_id, Some(ann.id));
    let bot = &report.seats[1];
    assert_eq!(bot.kind, HistorySeatKind::Bot);
    assert_eq!(bot.account_id, Some(Uuid::from_u128(0xB0)));
    let profile = bot.bot.as_ref().unwrap();
    assert_eq!(profile.strategy, "stratego-commander");
    assert_eq!(profile.difficulty.as_deref(), Some("commander"));

    // Resending is a duplicate; a different body for the same id conflicts.
    let (status, again) = server.post_as(LOCAL, &body, &ann.token).await;
    assert_eq!((status, again["status"].as_str()), (200, Some("duplicate")));
    assert_eq!(again["local_ref"], local_ref.as_str());
    let other = submission("game-1", local_game(4, true));
    assert_eq!(server.post_as(LOCAL, &other, &ann.token).await.0, 409);

    // The replay is for the submitter only.
    let path = format!("/api/replays/{local_ref}");
    let (status, bundle) = server.get_as(&path, &ann.token).await;
    assert_eq!(status, 200);
    assert_eq!(bundle["game"], "stratego");
    assert_eq!(server.get(&path).await.0, 404);
    let bob = full(&fake, "Bob");
    assert_eq!(server.get_as(&path, &bob.token).await.0, 404);
    let linked = format!("/api/replays/{}", expected.hyphenated());
    assert_eq!(server.get_as(&linked, &ann.token).await, (200, bundle));
    assert_eq!(server.get_as(&linked, &bob.token).await.0, 404);
}

#[tokio::test]
async fn a_local_resignation_is_the_humans_forfeit() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = local_server(dir.path(), fake.clone()).await;
    let ann = full(&fake, "Ann");
    let body = submission("resigned", local_game(5, true));
    let (status, stored) = server.post_as(LOCAL, &body, &ann.token).await;
    assert_eq!(status, 200, "{stored}");
    let report = history_of(&fake, stored["local_ref"].as_str().unwrap()).await;
    assert_eq!(report.seats[0].result, SeatResult::Loss);
    assert_eq!(report.seats[0].end, SeatEnd::Forfeit);
    assert_eq!(report.seats[1].result, SeatResult::Win);
    assert_eq!(report.seats[1].end, SeatEnd::OpponentForfeit);
}

#[tokio::test]
async fn local_games_need_a_full_account_and_a_verified_record() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = local_server(dir.path(), fake.clone()).await;
    let body = submission("g", local_game(6, true));
    assert_eq!(server.post(LOCAL, &body).await.0, 401);
    assert_eq!(server.post_as(LOCAL, &body, "nonsense").await.0, 401);
    let gus = guest(&fake, "Gus");
    let (status, ignored) = server.post_as(LOCAL, &body, &gus.token).await;
    assert_eq!((status, ignored["status"].as_str()), (200, Some("ignored")));

    let ann = full(&fake, "Ann");
    // Unfinished: the resignation is dropped.
    let mut unfinished = local_game(6, true);
    unfinished["actions"] = json!([]);
    let (status, error) = server
        .post_as(LOCAL, &submission("u", unfinished), &ann.token)
        .await;
    assert_eq!(
        (status, error["error"].as_str()),
        (422, Some("invalid_record"))
    );
    // Illegal: an extra move slipped in before the first real one.
    let mut illegal = local_game(7, false);
    illegal["actions"].as_array_mut().unwrap().insert(
        0,
        json!({ "type": "move", "player": "north", "mv": { "from": { "row": 4, "col": 2 }, "to": { "row": 4, "col": 3 } } }),
    );
    let (status, error) = server
        .post_as(LOCAL, &submission("i", illegal), &ann.token)
        .await;
    assert_eq!(
        (status, error["error"].as_str()),
        (422, Some("invalid_record"))
    );
    // The computer resigning is not something a browser game does.
    let mut bot_resigns = local_game(8, true);
    bot_resigns["actions"] = json!([{ "type": "resign", "player": "north" }]);
    let (status, _) = server
        .post_as(LOCAL, &submission("b", bot_resigns), &ann.token)
        .await;
    assert_eq!(status, 422);
    let mut old_rules = submission("r", local_game(9, true));
    old_rules["rules_rev"] = json!(field_tactics_core::RULES_REV + 1);
    let (status, error) = server.post_as(LOCAL, &old_rules, &ann.token).await;
    assert_eq!(
        (status, error["error"].as_str()),
        (422, Some("unsupported_rules"))
    );
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(fake.history_count(), 0);
}

#[tokio::test]
async fn local_submissions_are_rate_limited_per_account() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeAccounts::default());
    let server = local_server(dir.path(), fake.clone()).await;
    let ann = full(&fake, "Ann");
    let junk = json!({});
    for _ in 0..field_tactics_server::local::RATE_PER_HOUR {
        assert_eq!(server.post_as(LOCAL, &junk, &ann.token).await.0, 422);
    }
    assert_eq!(server.post_as(LOCAL, &junk, &ann.token).await.0, 429);
    let bob = full(&fake, "Bob");
    assert_eq!(server.post_as(LOCAL, &junk, &bob.token).await.0, 422);
}
