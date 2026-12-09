//! The room registry shared by every request and socket, plus the janitor
//! task that runs deadlines and expires idle rooms.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use field_tactics_core::stratego::RuleSet as StrategoRules;
use field_tactics_core::{AnyRules, Player, RuleSet, Variant};
use rand::Rng;
use serde_json::Value;

use crate::config::Config;
use crate::http::ApiError;
use crate::protocol::{
    ClientMessage, CreateRoomRequest, CreateRoomResponse, JoinResponse, RoomSummary,
    SpectateResponse,
};
use crate::room::{Conn, Refusal, Room, RoomError, Who};
use crate::util;

type RoomHandle = Arc<Mutex<Room>>;

/// A poisoned lock means a panic in another request; the room data is still
/// consistent enough to serve, so keep going rather than panicking again.
fn lock(room: &RoomHandle) -> MutexGuard<'_, Room> {
    room.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttachFailure {
    NotFound,
    BadToken,
    ShuttingDown,
}

pub struct AppState {
    pub config: Arc<Config>,
    rooms: RwLock<HashMap<String, RoomHandle>>,
    connections: AtomicUsize,
    next_conn_id: AtomicU64,
    shutting_down: AtomicBool,
}

/// Counts one live WebSocket; releases the slot when dropped.
pub struct ConnGuard {
    state: Arc<AppState>,
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.state.connections.fetch_sub(1, Ordering::SeqCst);
    }
}

impl AppState {
    pub fn new(config: &Config) -> Arc<AppState> {
        Arc::new(AppState {
            config: Arc::new(config.clone()),
            rooms: RwLock::new(HashMap::new()),
            connections: AtomicUsize::new(0),
            next_conn_id: AtomicU64::new(1),
            shutting_down: AtomicBool::new(false),
        })
    }

    /// Starts the background task that ticks deadlines and expires rooms. It
    /// stops by itself once the last `Arc<AppState>` is gone or on shutdown.
    pub fn spawn_janitor(self: &Arc<Self>) {
        let weak = Arc::downgrade(self);
        let every = self.config.tick_interval.max(Duration::from_millis(1));
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(every);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                ticker.tick().await;
                let Some(state) = weak.upgrade() else { break };
                if state.is_shutting_down() {
                    break;
                }
                state.tick(Instant::now());
            }
        });
    }

    fn read_rooms(&self) -> std::sync::RwLockReadGuard<'_, HashMap<String, RoomHandle>> {
        self.rooms.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn write_rooms(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, RoomHandle>> {
        self.rooms.write().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn room_count(&self) -> usize {
        self.read_rooms().len()
    }

    pub fn connection_count(&self) -> usize {
        self.connections.load(Ordering::SeqCst)
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::SeqCst)
    }

    pub fn next_conn_id(&self) -> u64 {
        self.next_conn_id.fetch_add(1, Ordering::SeqCst)
    }

    /// Reserves a connection slot, or `None` when the server is at capacity.
    pub fn acquire_connection(self: &Arc<Self>) -> Option<ConnGuard> {
        let max = self.config.max_connections;
        let mut current = self.connections.load(Ordering::SeqCst);
        loop {
            if current >= max {
                return None;
            }
            match self.connections.compare_exchange_weak(
                current,
                current + 1,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => {
                    return Some(ConnGuard {
                        state: self.clone(),
                    });
                }
                Err(actual) => current = actual,
            }
        }
    }

    fn find_room(&self, code: &str) -> Result<RoomHandle, ApiError> {
        util::normalize_code(code)
            .and_then(|code| self.read_rooms().get(&code).cloned())
            .ok_or_else(room_not_found)
    }

    pub fn create_room(&self, req: CreateRoomRequest) -> Result<CreateRoomResponse, ApiError> {
        let seat = match req.seat.as_deref() {
            None | Some("random") => None,
            Some("south") => Some(Player::South),
            Some("north") => Some(Player::North),
            Some(_) => {
                return Err(ApiError::bad_request(
                    "bad_seat",
                    "seat must be south, north or random",
                ));
            }
        };
        let variant = match req.variant.as_deref() {
            None => Variant::FieldTactics,
            Some(name) => Variant::from_name(name).ok_or_else(|| {
                ApiError::bad_request("bad_input", "variant must be field_tactics or stratego")
            })?,
        };
        let rules = parse_rules(variant, req.rules)?;
        if req
            .timer_seconds
            .is_some_and(|secs| !self.config.timer_options.contains(&secs))
        {
            return Err(ApiError::bad_request(
                "bad_timer",
                "timer_seconds is not one of the allowed values",
            ));
        }
        let seat = seat.unwrap_or_else(|| {
            if rand::rng().random::<bool>() {
                Player::South
            } else {
                Player::North
            }
        });

        let now = Instant::now();
        let mut rooms = self.write_rooms();
        if rooms.len() >= self.config.max_rooms {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "server_full",
                "the server is hosting as many rooms as it allows; try again later",
            ));
        }
        let mut rng = rand::rng();
        let code = (0..50)
            .map(|_| util::generate_code(&mut rng))
            .find(|code| !rooms.contains_key(code))
            .ok_or_else(|| {
                ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "server_full",
                    "could not allocate a room code",
                )
            })?;
        let mut room = Room::new(
            code.clone(),
            self.config.clone(),
            rules,
            req.timer_seconds,
            now,
        );
        let token = room.seat_creator(seat, &req.name, now);
        let summary = room.summary(now);
        rooms.insert(code.clone(), Arc::new(Mutex::new(room)));
        tracing::info!(room = %code, rooms = rooms.len(), timer = ?req.timer_seconds, "room created");
        Ok(CreateRoomResponse {
            code,
            token,
            seat,
            room: summary,
        })
    }

    pub fn join_room(&self, code: &str, name: &str) -> Result<JoinResponse, ApiError> {
        let handle = self.find_room(code)?;
        let now = Instant::now();
        let mut room = lock(&handle);
        let (seat, token) = room.join(name, now).map_err(refusal)?;
        tracing::info!(room = %room.code(), seat = ?seat, "player joined");
        Ok(JoinResponse {
            token,
            seat,
            room: room.summary(now),
        })
    }

    pub fn spectate_room(&self, code: &str, name: &str) -> Result<SpectateResponse, ApiError> {
        let handle = self.find_room(code)?;
        let now = Instant::now();
        let mut room = lock(&handle);
        let token = room.spectate(name, now).map_err(refusal)?;
        Ok(SpectateResponse {
            token,
            room: room.summary(now),
        })
    }

    pub fn room_summary(&self, code: &str) -> Result<RoomSummary, ApiError> {
        let handle = self.find_room(code)?;
        let room = lock(&handle);
        if room.is_closed() {
            return Err(room_not_found());
        }
        Ok(room.summary(Instant::now()))
    }

    /// Binds a socket to a participant. The room sends the `welcome` frame
    /// through `conn` before this returns.
    pub fn attach(&self, code: &str, token: &str, conn: Conn) -> Result<Who, AttachFailure> {
        if self.is_shutting_down() {
            return Err(AttachFailure::ShuttingDown);
        }
        let handle = self.find_room(code).map_err(|_| AttachFailure::NotFound)?;
        let mut room = lock(&handle);
        room.attach(token, conn, Instant::now())
            .ok_or(AttachFailure::BadToken)
    }

    pub fn detach(&self, code: &str, who: Who, conn_id: u64) {
        if let Ok(handle) = self.find_room(code) {
            lock(&handle).detach(who, conn_id, Instant::now());
        }
    }

    pub fn handle(&self, code: &str, who: Who, msg: ClientMessage) -> Result<(), RoomError> {
        let handle = self.find_room(code).map_err(|_| RoomError {
            code: "room_not_found".to_string(),
            message: "this room no longer exists".to_string(),
        })?;
        lock(&handle).handle(who, msg, Instant::now())
    }

    /// One janitor pass: run deadlines, then drop rooms that expired.
    pub fn tick(&self, now: Instant) {
        let snapshot: Vec<(String, RoomHandle)> = self
            .read_rooms()
            .iter()
            .map(|(code, room)| (code.clone(), room.clone()))
            .collect();
        for (code, handle) in snapshot {
            if lock(&handle).tick(now) {
                let mut rooms = self.write_rooms();
                if rooms.get(&code).is_some_and(|r| Arc::ptr_eq(r, &handle)) {
                    rooms.remove(&code);
                }
            }
        }
    }

    /// Stops new connections and asks every open socket to close (1001).
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        for handle in snapshot {
            lock(&handle).close_all(None, 1001, "server shutting down");
        }
    }

    /// Waits until every socket has finished, or `limit` has passed.
    pub async fn wait_for_connections(&self, limit: Duration) {
        let deadline = tokio::time::Instant::now() + limit;
        while self.connection_count() > 0 && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

/// The rules for a new room. Absent or null means the variant's defaults;
/// fields the variant does not know are ignored, missing ones take defaults.
fn parse_rules(variant: Variant, value: Option<Value>) -> Result<AnyRules, ApiError> {
    let bad =
        |e: serde_json::Error| ApiError::bad_request("bad_rules", format!("invalid rules: {e}"));
    let (rules, idle_plies_draw) = match (variant, value) {
        (Variant::FieldTactics, None | Some(Value::Null)) => {
            let rules = RuleSet::default();
            (AnyRules::Ds(rules), rules.idle_plies_draw)
        }
        (Variant::FieldTactics, Some(value)) => {
            let rules = serde_json::from_value::<RuleSet>(value).map_err(bad)?;
            (AnyRules::Ds(rules), rules.idle_plies_draw)
        }
        (Variant::Stratego, None | Some(Value::Null)) => {
            let rules = StrategoRules::default();
            (AnyRules::Stratego(rules), rules.idle_plies_draw)
        }
        (Variant::Stratego, Some(value)) => {
            let rules = serde_json::from_value::<StrategoRules>(value).map_err(bad)?;
            (AnyRules::Stratego(rules), rules.idle_plies_draw)
        }
    };
    if idle_plies_draw == Some(0) {
        return Err(ApiError::bad_request(
            "bad_rules",
            "idle_plies_draw must be at least 1 or null",
        ));
    }
    Ok(rules)
}

fn room_not_found() -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        "room_not_found",
        "there is no room with that code",
    )
}

fn refusal(refusal: Refusal) -> ApiError {
    match refusal {
        Refusal::RoomFull => ApiError::new(
            StatusCode::CONFLICT,
            "room_full",
            "both seats are taken; you can watch instead",
        ),
        Refusal::SpectatorsFull => ApiError::new(
            StatusCode::CONFLICT,
            "spectators_full",
            "this room has as many spectators as it allows",
        ),
        Refusal::Gone => room_not_found(),
    }
}
