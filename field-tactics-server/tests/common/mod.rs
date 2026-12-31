//! Shared harness for the integration tests: an app on an ephemeral port, a
//! small REST client, a WebSocket client that logs every frame, and a bot that
//! plays legal moves.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use field_tactics_server::{AppState, Config, app_with_state};
use futures_util::{SinkExt, StreamExt};
use game_accounts::client::{EventStream, Transport, WireResponse};
use game_accounts::fake::FakeAccounts;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

/// Production defaults, except that the message rate is high enough for a bot
/// that answers every frame immediately.
pub fn fast_config() -> Config {
    Config {
        rate_burst: 10_000,
        rate_per_sec: 10_000,
        ..Config::default()
    }
}

pub struct TestServer {
    pub addr: SocketAddr,
    pub state: Arc<AppState>,
    http: reqwest::Client,
    task: JoinHandle<()>,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

#[derive(Debug, Clone)]
pub struct Seated {
    pub code: String,
    pub token: String,
    pub seat: String,
}

impl TestServer {
    pub async fn start(config: Config) -> TestServer {
        let (router, state) = app_with_state(&config);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        TestServer {
            addr,
            state,
            http: reqwest::Client::new(),
            task,
        }
    }

    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.addr)
    }

    pub async fn get(&self, path: &str) -> (u16, Value) {
        let response = self.http.get(self.url(path)).send().await.expect("GET");
        read(response).await
    }

    pub async fn post(&self, path: &str, body: &Value) -> (u16, Value) {
        self.post_text(path, body.to_string()).await
    }

    pub async fn post_text(&self, path: &str, body: String) -> (u16, Value) {
        let response = self
            .http
            .post(self.url(path))
            .header("content-type", "application/json")
            .body(body)
            .send()
            .await
            .expect("POST");
        read(response).await
    }

    /// Creates a room and returns the creator's credentials.
    pub async fn create(&self, body: Value) -> Seated {
        let (status, json) = self.post("/api/rooms", &body).await;
        assert_eq!(status, 201, "create failed: {json}");
        Seated {
            code: json["code"].as_str().unwrap().to_string(),
            token: json["token"].as_str().unwrap().to_string(),
            seat: json["seat"].as_str().unwrap().to_string(),
        }
    }

    pub async fn join(&self, code: &str, name: &str) -> Seated {
        let (status, json) = self
            .post(&format!("/api/rooms/{code}/join"), &json!({ "name": name }))
            .await;
        assert_eq!(status, 200, "join failed: {json}");
        Seated {
            code: code.to_string(),
            token: json["token"].as_str().unwrap().to_string(),
            seat: json["seat"].as_str().unwrap().to_string(),
        }
    }

    pub async fn spectate(&self, code: &str, name: &str) -> Seated {
        let (status, json) = self
            .post(
                &format!("/api/rooms/{code}/spectate"),
                &json!({ "name": name }),
            )
            .await;
        assert_eq!(status, 200, "spectate failed: {json}");
        Seated {
            code: code.to_string(),
            token: json["token"].as_str().unwrap().to_string(),
            seat: "spectator".to_string(),
        }
    }

    pub async fn connect(&self, who: &Seated) -> Client {
        self.connect_raw(&who.code, &who.token).await
    }

    pub async fn connect_raw(&self, code: &str, token: &str) -> Client {
        let url = format!("ws://{}/api/rooms/{code}/ws?token={token}", self.addr);
        let (socket, _) = connect_async(url).await.expect("websocket upgrade");
        Client {
            socket,
            log: Vec::new(),
            closed: None,
        }
    }

    /// A socket that signs in with an accounts access token instead of a
    /// room token.
    pub async fn connect_signed_in(&self, code: &str, access: &str) -> Client {
        let url = format!("ws://{}/api/rooms/{code}/ws", self.addr);
        let (socket, _) = connect_async(url).await.expect("websocket upgrade");
        let mut client = Client {
            socket,
            log: Vec::new(),
            closed: None,
        };
        client
            .send(json!({ "type": "Hello", "token": access }))
            .await;
        client
    }

    pub async fn post_as(&self, path: &str, body: &Value, access: &str) -> (u16, Value) {
        let response = self
            .http
            .post(self.url(path))
            .bearer_auth(access)
            .json(body)
            .send()
            .await
            .expect("POST");
        read(response).await
    }

    pub async fn get_as(&self, path: &str, access: &str) -> (u16, Value) {
        let response = self
            .http
            .get(self.url(path))
            .bearer_auth(access)
            .send()
            .await
            .expect("GET");
        read(response).await
    }

    /// A room with a creator and a joiner, both connected, in setup.
    pub async fn table(&self, body: Value) -> Table {
        let creator = self.create(body).await;
        let joiner = self.join(&creator.code, "Joiner").await;
        let mut first = self.connect(&creator).await;
        let mut second = self.connect(&joiner).await;
        first.until("welcome").await;
        second.until("welcome").await;
        let code = creator.code.clone();
        if creator.seat == "south" {
            Table {
                south: first,
                north: second,
                south_id: creator,
                north_id: joiner,
                code,
            }
        } else {
            Table {
                south: second,
                north: first,
                south_id: joiner,
                north_id: creator,
                code,
            }
        }
    }
}

pub struct Table {
    pub south: Client,
    pub north: Client,
    pub south_id: Seated,
    pub north_id: Seated,
    pub code: String,
}

async fn read(response: reqwest::Response) -> (u16, Value) {
    let status = response.status().as_u16();
    let text = response.text().await.expect("body");
    (status, serde_json::from_str(&text).unwrap_or(Value::Null))
}

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

#[derive(Debug, PartialEq, Eq)]
pub enum Ended {
    Timeout,
    Closed(Option<u16>),
}

pub struct Client {
    socket: Socket,
    /// Every JSON frame received, in order.
    pub log: Vec<Value>,
    pub closed: Option<u16>,
}

const WAIT: Duration = Duration::from_secs(5);

impl Client {
    pub async fn send(&mut self, value: Value) {
        self.send_text(value.to_string()).await;
    }

    pub async fn send_text(&mut self, text: String) {
        // The server may already have hung up; the test reads the close code.
        let _ = self.socket.send(Message::Text(text.into())).await;
    }

    pub async fn try_frame(&mut self, wait: Duration) -> Result<Value, Ended> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            let next = tokio::time::timeout_at(deadline, self.socket.next())
                .await
                .map_err(|_| Ended::Timeout)?;
            match next {
                Some(Ok(Message::Text(text))) => {
                    let frame: Value = serde_json::from_str(text.as_str()).expect("JSON frame");
                    self.log.push(frame.clone());
                    return Ok(frame);
                }
                Some(Ok(Message::Close(frame))) => {
                    let code = frame.map(|f| u16::from(f.code));
                    self.closed = code;
                    return Err(Ended::Closed(code));
                }
                Some(Ok(_)) => {}
                Some(Err(_)) | None => return Err(Ended::Closed(None)),
            }
        }
    }

    pub async fn frame(&mut self) -> Value {
        match self.try_frame(WAIT).await {
            Ok(frame) => frame,
            Err(ended) => panic!("expected a frame, got {ended:?}; last: {:?}", self.tail()),
        }
    }

    fn tail(&self) -> Vec<String> {
        self.log
            .iter()
            .rev()
            .take(3)
            .map(|f| f.to_string().chars().take(160).collect())
            .collect()
    }

    /// Reads frames until one of type `ty` arrives; earlier frames stay in the log.
    pub async fn until(&mut self, ty: &str) -> Value {
        loop {
            match self.try_frame(WAIT).await {
                Ok(frame) if frame["type"] == ty => return frame,
                Ok(_) => {}
                Err(ended) => panic!("waiting for {ty}, got {ended:?}; last: {:?}", self.tail()),
            }
        }
    }

    /// Reads frames until a `view` frame satisfies `pred`.
    pub async fn view_where(&mut self, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
        loop {
            let frame = self.until("view").await;
            if pred(&frame) {
                return frame;
            }
            if frame["view"]["phase"] == "over" {
                panic!("the game ended while waiting for {what}");
            }
        }
    }

    pub async fn view_in_phase(&mut self, phase: &str) -> Value {
        let phase = phase.to_string();
        self.view_where(&phase.clone(), move |f| {
            f["view"]["phase"] == phase.as_str()
        })
        .await
    }

    /// Reads frames until a `room` frame satisfies `pred` (it sees `frame["room"]`).
    pub async fn room_where(&mut self, pred: impl Fn(&Value) -> bool) -> Value {
        loop {
            let frame = self.until("room").await;
            if pred(&frame["room"]) {
                return frame;
            }
        }
    }

    /// Reads frames until the socket closes; returns the close code.
    pub async fn expect_close(&mut self) -> u16 {
        loop {
            match self.try_frame(WAIT).await {
                Ok(_) => {}
                Err(Ended::Closed(Some(code))) => return code,
                Err(ended) => panic!("expected a close code, got {ended:?}"),
            }
        }
    }

    /// Reads frames until an `error` with this code arrives.
    pub async fn expect_error(&mut self, code: &str) -> Value {
        loop {
            let frame = self.until("error").await;
            if frame["code"] == code {
                return frame;
            }
        }
    }

    /// Reads whatever arrives within `wait` (for the logs) and stops at silence.
    pub async fn drain(&mut self, wait: Duration) {
        while self.try_frame(wait).await.is_ok() {}
    }

    pub async fn setup(&mut self, action: &str) {
        self.send(json!({ "type": "setup", "action": action }))
            .await;
    }

    pub async fn leave(mut self) {
        let _ = self.socket.close(None).await;
    }
}

/// A tiny xorshift generator so the bot's games are reproducible.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Rng {
        Rng(seed.max(1))
    }

    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n.max(1) as u64) as usize
    }
}

/// Both players fill their armies at random and ready up. Returns each side's
/// first view of the game in play.
pub async fn start_game(south: &mut Client, north: &mut Client) -> (Value, Value) {
    for client in [&mut *south, &mut *north] {
        client.setup("random_fill").await;
    }
    for client in [&mut *south, &mut *north] {
        client.setup("ready").await;
    }
    let south_view = south.view_in_phase("play").await;
    let north_view = north.view_in_phase("play").await;
    (south_view, north_view)
}

/// One legal random move by whoever is on turn, taken from that player's own
/// `legal_moves`; then every connection reads the resulting view. Returns the
/// new (south, north) views.
async fn step(
    south: &mut Client,
    north: &mut Client,
    watchers: &mut [&mut Client],
    views: (Value, Value),
    rng: &mut Rng,
) -> (Value, Value) {
    let (south_view, north_view) = views;
    let turn = south_view["view"]["turn"].as_str().unwrap().to_string();
    let mover_view = if turn == "south" {
        &south_view
    } else {
        &north_view
    };
    let moves = mover_view["view"]["legal_moves"].as_array().unwrap();
    assert!(!moves.is_empty(), "the player on turn has no legal moves");
    let choice = moves[rng.below(moves.len())].clone();
    let ply = south_view["view"]["ply"].as_u64().unwrap() + 1;
    let mover = if turn == "south" {
        &mut *south
    } else {
        &mut *north
    };
    mover
        .send(json!({ "type": "move", "from": choice["from"], "to": choice["to"] }))
        .await;

    let at_ply = move |f: &Value| f["view"]["ply"].as_u64() == Some(ply);
    let south_view = south.view_where("the next ply", at_ply).await;
    let north_view = north.view_where("the next ply", at_ply).await;
    for watcher in watchers.iter_mut() {
        watcher.view_where("the next ply", at_ply).await;
    }
    (south_view, north_view)
}

/// Plays `plies` legal random moves of a game that must still be running
/// afterwards. Returns the latest (south, north) views.
pub async fn play_plies(
    south: &mut Client,
    north: &mut Client,
    watchers: &mut [&mut Client],
    first_views: (Value, Value),
    rng: &mut Rng,
    plies: usize,
) -> (Value, Value) {
    let mut views = first_views;
    for _ in 0..plies {
        views = step(south, north, watchers, views, rng).await;
        assert!(
            views.0["view"]["phase"] != "over",
            "the game ended before {plies} plies"
        );
    }
    views
}

/// Plays `me` against a bot seated by the server: a legal random move on each
/// of `me`'s turns, until the game ends. Returns the `game_over` frame.
pub async fn play_against_bot(client: &mut Client, me: &str, rng: &mut Rng) -> Value {
    let mut moved_at = None;
    for _ in 0..50_000 {
        let frame = client.frame().await;
        match frame["type"].as_str() {
            Some("game_over") => return frame,
            Some("view" | "welcome") => {
                let view = &frame["view"];
                let ply = view["ply"].as_u64();
                if view["phase"] == "play" && view["turn"] == me && moved_at != ply {
                    moved_at = ply;
                    let moves = view["legal_moves"].as_array().unwrap();
                    let choice = &moves[rng.below(moves.len())];
                    client
                        .send(json!({ "type": "move", "from": choice["from"], "to": choice["to"] }))
                        .await;
                }
            }
            _ => {}
        }
    }
    panic!("the game against the bot did not end");
}

/// Plays legal random moves, taken from each mover's own `legal_moves`, until
/// the game ends. Every connection in `watchers` is read in step so its log is
/// complete. Returns the `game_over` frame the south player received.
pub async fn play_out(
    south: &mut Client,
    north: &mut Client,
    watchers: &mut [&mut Client],
    first_views: (Value, Value),
    rng: &mut Rng,
) -> Value {
    let mut views = first_views;
    for _ in 0..5000 {
        views = step(south, north, watchers, views, rng).await;
        if views.0["view"]["phase"] == "over" {
            let over = south.until("game_over").await;
            north.until("game_over").await;
            for watcher in watchers.iter_mut() {
                watcher.until("game_over").await;
            }
            return over;
        }
    }
    panic!("the game did not end within 5000 plies");
}

/// The fake accounts service, with the checks the real one makes on seat
/// outcomes and results (`server/src/matches.rs` in game-accounts) that the
/// fake leaves out.
pub struct StrictAccounts(pub Arc<FakeAccounts>);

impl StrictAccounts {
    fn refusal(&self, path: &str, body: &Value) -> Option<&'static str> {
        let (id, operation) = path
            .strip_prefix("/internal/v1/matches/")?
            .split_once('/')?;
        let game = self.0.match_state(id.parse().ok()?)?;
        if operation == "seat-outcomes" {
            let finished = body["kind"] == "finished";
            return if finished != body["place"].is_u64() {
                Some("invalid_outcome")
            } else if game.terminal.is_some() {
                Some("match_not_open")
            } else if finished && game.open.pool != "sorry:ffa4-playout" {
                Some("outcome_not_supported")
            } else {
                None
            };
        }
        if operation != "result" {
            return None;
        }
        let placements = body["payload"]["placements"].as_array()?;
        let place = |seat: u16| {
            placements
                .iter()
                .find(|p| p["seat"] == seat)
                .and_then(|p| p["place"].as_u64())
        };
        let seats: Vec<u16> = game.open.seats.iter().map(|s| s.seat).collect();
        if placements.len() != seats.len() || seats.iter().any(|s| place(*s).is_none()) {
            return Some("invalid_placements");
        }
        let forfeited = |seat: &u16| game.outcomes.iter().any(|o| o.seat == *seat);
        let (out, stayed): (Vec<u16>, Vec<u16>) = seats.iter().partition(|s| forfeited(s));
        if out
            .iter()
            .any(|f| stayed.iter().any(|s| place(*f) <= place(*s)))
        {
            return Some("forfeiter_above_finisher");
        }
        let mut ranked: Vec<u64> = seats.iter().filter_map(|s| place(*s)).collect();
        ranked.sort_unstable();
        let gap = (0..ranked.len())
            .any(|i| (i == 0 || ranked[i - 1] != ranked[i]) && ranked[i] != i as u64 + 1);
        gap.then_some("invalid_rank_sequence")
    }
}

#[async_trait::async_trait]
impl Transport for StrictAccounts {
    async fn request(
        &self,
        method: &str,
        path: &str,
        body: Option<Value>,
    ) -> Result<WireResponse, String> {
        if let Some(error) = body.as_ref().and_then(|body| self.refusal(path, body)) {
            return Ok(WireResponse {
                status: if error == "match_not_open" { 409 } else { 422 },
                body: json!({ "error": error }),
            });
        }
        self.0.request(method, path, body).await
    }

    async fn events(&self, cursor: Option<u64>) -> Result<EventStream, String> {
        self.0.events(cursor).await
    }
}
