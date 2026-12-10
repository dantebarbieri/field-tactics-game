//! The room registry shared by every request and socket, plus the janitor
//! task that runs deadlines and expires idle rooms.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use field_tactics_core::stratego::RuleSet as StrategoRules;
use field_tactics_core::{AnyRules, Player, RuleSet, Variant};
use rand::Rng;
use serde::Serialize;
use serde_json::Value;

use crate::config::Config;
use crate::http::ApiError;
use crate::protocol::{
    ClientMessage, CreateRoomRequest, CreateRoomResponse, JoinResponse, RoomSummary,
    SpectateResponse,
};
use crate::room::{Conn, Refusal, Restored, Room, RoomError, Who};
use crate::store::{self, Status, Store, StoreError};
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
    /// The room's game was stored but could not be replayed after a restart.
    Unrecoverable,
}

/// What players of a game that could not be restored are told.
pub const UNRECOVERABLE_MESSAGE: &str = "This game couldn't be restored";

/// The frame sent to every socket when the server stops for an update.
pub const UPDATING_MESSAGE: &str = "Server updating, back in about a minute";

/// The longest one quiesce may last before it releases itself.
pub const MAX_QUIESCE: Duration = Duration::from_secs(120);

/// Where the quiesce barrier stands, as the admin listener reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QuiesceStatus {
    pub paused: bool,
    /// Until it releases itself, when paused.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_ms: Option<u64>,
}

pub struct AppState {
    pub config: Arc<Config>,
    rooms: RwLock<HashMap<String, RoomHandle>>,
    /// Room codes whose stored game could not be replayed at startup.
    lost: RwLock<HashSet<String>>,
    store: Option<Arc<Store>>,
    connections: AtomicUsize,
    next_conn_id: AtomicU64,
    shutting_down: AtomicBool,
    /// When the current quiesce releases itself. Memory only: a new process
    /// always starts unpaused.
    quiesce: Mutex<Option<Instant>>,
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
    /// Panics when the store in `config.state_dir` cannot be opened.
    pub fn new(config: &Config) -> Arc<AppState> {
        AppState::try_new(config).expect("the game store opens")
    }

    /// The shared state; with `config.state_dir`, opens the store and brings
    /// back every game the last run left unfinished.
    pub fn try_new(config: &Config) -> Result<Arc<AppState>, StoreError> {
        let store = match &config.state_dir {
            Some(dir) => Some(Arc::new(Store::open(dir)?)),
            None => None,
        };
        AppState::with_store(config, store)
    }

    /// Like [`AppState::try_new`] with an already open store.
    pub fn with_store(
        config: &Config,
        store: Option<Arc<Store>>,
    ) -> Result<Arc<AppState>, StoreError> {
        let state = AppState {
            config: Arc::new(config.clone()),
            rooms: RwLock::new(HashMap::new()),
            lost: RwLock::new(HashSet::new()),
            store,
            connections: AtomicUsize::new(0),
            next_conn_id: AtomicU64::new(1),
            shutting_down: AtomicBool::new(false),
            quiesce: Mutex::new(None),
        };
        state.restore()?;
        Ok(Arc::new(state))
    }

    /// Replays every stored active game. One that fails is marked
    /// unrecoverable and its code remembered so its players are told.
    fn restore(&self) -> Result<(), StoreError> {
        let Some(store) = &self.store else {
            return Ok(());
        };
        let now = Instant::now();
        let mut rooms = self.write_rooms();
        let mut lost = self.lost.write().unwrap_or_else(PoisonError::into_inner);
        let (mut resumed, mut finished, mut failed) = (0, 0, 0);
        // Newest first: if a code was reused, the newest game keeps it.
        for active in store.active_games()? {
            let code = active.room_code.clone();
            if rooms.contains_key(&code) || lost.contains(&code) {
                store.set_status(&active.local_ref, Status::Closed)?;
                continue;
            }
            let outcome = active
                .row
                .and_then(|row| active.actions.map(|actions| (row, actions)))
                .and_then(|(row, actions)| {
                    Room::restore(row, &actions, self.config.clone(), store.clone(), now)
                        .map_err(|e| e.0)
                });
            match outcome {
                Ok(Restored::Room(room)) => {
                    resumed += 1;
                    rooms.insert(code, Arc::new(Mutex::new(*room)));
                }
                Ok(Restored::Finished) => finished += 1,
                Err(why) => {
                    failed += 1;
                    tracing::error!(room = %code, local_ref = %active.local_ref, %why, "game could not be restored");
                    store.set_status(&active.local_ref, Status::Unrecoverable)?;
                    lost.insert(code);
                }
            }
        }
        if resumed + finished + failed > 0 {
            tracing::info!(resumed, finished, failed, "stored games restored");
        }
        Ok(())
    }

    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    /// When the current quiesce ends, if one is in force. One whose time is
    /// up is released here, so it never outlives its TTL.
    fn quiesce_until(&self, now: Instant) -> Option<Instant> {
        let mut until = self.quiesce.lock().unwrap_or_else(PoisonError::into_inner);
        if until.is_some_and(|at| now >= at) {
            *until = None;
            tracing::warn!("quiesce ran out; released");
        }
        *until
    }

    /// Lines a room up with the quiesce; called under the room's lock before
    /// anything else touches it.
    fn sync_pause(&self, room: &mut Room, now: Instant) {
        room.sync_pause(self.quiesce_until(now), now);
    }

    pub fn quiesce_status(&self) -> QuiesceStatus {
        let now = Instant::now();
        let until = self.quiesce_until(now);
        QuiesceStatus {
            paused: until.is_some(),
            remaining_ms: until.map(|at| {
                u64::try_from(at.saturating_duration_since(now).as_millis()).unwrap_or(u64::MAX)
            }),
        }
    }

    /// The quiesce barrier (deploys take it before snapshotting the store).
    /// From now until [`AppState::release`] or `ttl` (at most
    /// [`MAX_QUIESCE`]), nothing is written: room creation, joins and every
    /// game action are refused, and every timer stands still.
    ///
    /// Blocks until whatever was being written has finished: taking the
    /// registry's write lock waits out a room being created, and locking each
    /// room waits out an action being committed. Rooms check the barrier under
    /// their own lock, so nothing commits once this returns.
    pub fn quiesce(&self, ttl: Duration) -> QuiesceStatus {
        let ttl = ttl.clamp(Duration::from_secs(1), MAX_QUIESCE);
        *self.quiesce.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now() + ttl);
        let snapshot: Vec<RoomHandle> = self.write_rooms().values().cloned().collect();
        for handle in &snapshot {
            self.sync_pause(&mut lock(handle), Instant::now());
        }
        tracing::info!(ttl_secs = ttl.as_secs(), rooms = snapshot.len(), "quiesced");
        self.quiesce_status()
    }

    /// Lifts the quiesce. Every room gets the paused time back on its timers.
    pub fn release(&self) -> QuiesceStatus {
        let was = self
            .quiesce
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        for handle in &snapshot {
            self.sync_pause(&mut lock(handle), Instant::now());
        }
        if was.is_some() {
            tracing::info!("released");
        }
        self.quiesce_status()
    }

    /// The replay bundle (JSON) of a finished game, if there is one.
    pub fn replay(&self, local_ref: &str) -> Result<Option<Vec<u8>>, StoreError> {
        match &self.store {
            Some(store) if store::is_local_ref(local_ref) => store.replay(local_ref),
            _ => Ok(None),
        }
    }

    fn is_lost(&self, code: &str) -> bool {
        util::normalize_code(code).is_some_and(|code| {
            self.lost
                .read()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&code)
        })
    }

    #[doc(hidden)]
    pub fn room_state_hash(&self, code: &str) -> Option<u64> {
        let handle = self.find_room(code).ok()?;
        Some(lock(&handle).state_hash())
    }

    #[doc(hidden)]
    pub fn room_local_ref(&self, code: &str) -> Option<String> {
        let handle = self.find_room(code).ok()?;
        lock(&handle).local_ref().map(str::to_string)
    }

    /// Runs `f` while holding the room's lock, as a request would.
    #[doc(hidden)]
    pub fn with_room<T>(&self, code: &str, f: impl FnOnce(&mut Room) -> T) -> Option<T> {
        let handle = self.find_room(code).ok()?;
        let mut room = lock(&handle);
        Some(f(&mut room))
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
        let found =
            util::normalize_code(code).and_then(|code| self.read_rooms().get(&code).cloned());
        match found {
            Some(handle) => Ok(handle),
            None if self.is_lost(code) => Err(ApiError::new(
                StatusCode::GONE,
                "game_unrecoverable",
                UNRECOVERABLE_MESSAGE,
            )),
            None => Err(room_not_found()),
        }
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
        if self.quiesce_until(now).is_some() {
            return Err(updating());
        }
        if rooms.len() >= self.config.max_rooms {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "server_full",
                "the server is hosting as many rooms as it allows; try again later",
            ));
        }
        let mut rng = rand::rng();
        let lost = self.lost.read().unwrap_or_else(PoisonError::into_inner);
        let code = (0..50)
            .map(|_| util::generate_code(&mut rng))
            .find(|code| !rooms.contains_key(code) && !lost.contains(code))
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
            self.store.clone(),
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
        let mut room = lock(&handle);
        self.sync_pause(&mut room, Instant::now());
        let now = Instant::now();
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
        let handle = self.find_room(code).map_err(|e| {
            if e.code == "game_unrecoverable" {
                AttachFailure::Unrecoverable
            } else {
                AttachFailure::NotFound
            }
        })?;
        let mut room = lock(&handle);
        self.sync_pause(&mut room, Instant::now());
        room.attach(token, conn, Instant::now())
            .ok_or(AttachFailure::BadToken)
    }

    pub fn detach(&self, code: &str, who: Who, conn_id: u64) {
        if let Ok(handle) = self.find_room(code) {
            let mut room = lock(&handle);
            self.sync_pause(&mut room, Instant::now());
            room.detach(who, conn_id, Instant::now());
        }
    }

    pub fn handle(&self, code: &str, who: Who, msg: ClientMessage) -> Result<(), RoomError> {
        let handle = self
            .find_room(code)
            .map_err(|e| RoomError::new(e.code, e.message))?;
        let mut room = lock(&handle);
        self.sync_pause(&mut room, Instant::now());
        room.handle(who, msg, Instant::now())
    }

    /// One janitor pass: run deadlines, then drop rooms that expired.
    pub fn tick(&self, now: Instant) {
        let snapshot: Vec<(String, RoomHandle)> = self
            .read_rooms()
            .iter()
            .map(|(code, room)| (code.clone(), room.clone()))
            .collect();
        for (code, handle) in snapshot {
            let mut room = lock(&handle);
            self.sync_pause(&mut room, now);
            if room.tick(now) {
                drop(room);
                let mut rooms = self.write_rooms();
                if rooms.get(&code).is_some_and(|r| Arc::ptr_eq(r, &handle)) {
                    rooms.remove(&code);
                }
            }
        }
    }

    /// Stops new connections and asks every open socket to close. With a
    /// store the games come back after the restart, so clients are told the
    /// server is updating (1012, service restart) and should reconnect;
    /// without one it is a plain goodbye (1001).
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        for handle in snapshot {
            let mut room = lock(&handle);
            if self.store.is_some() {
                room.close_all(
                    Some(("server_updating", UPDATING_MESSAGE)),
                    1012,
                    "server updating",
                );
            } else {
                room.close_all(None, 1001, "server shutting down");
            }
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
pub(crate) fn parse_rules(variant: Variant, value: Option<Value>) -> Result<AnyRules, ApiError> {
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

fn updating() -> ApiError {
    ApiError::new(
        StatusCode::SERVICE_UNAVAILABLE,
        "updating",
        "the server is updating; try again in a moment",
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
        Refusal::Paused => updating(),
    }
}
