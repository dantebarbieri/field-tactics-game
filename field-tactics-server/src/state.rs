//! The room registry shared by every request and socket, plus the janitor
//! task that runs deadlines and expires idle rooms.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, RwLock};
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use field_tactics_core::stratego::RuleSet as StrategoRules;
use field_tactics_core::{AnyRules, Player, RuleSet, Variant};
use game_accounts::auth::TokenVerifier;
use game_accounts::client::ClientError;
use game_accounts::protocol::{AccountsEvent, RoomRequestState, TimeControl};
use rand::Rng;
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::accounts::Accounts;
use crate::blocking::wait_lock;
use crate::config::Config;
use crate::http::ApiError;
use crate::limits::{self, Limiter};
use crate::protocol::{
    ClientMessage, CreateRoomRequest, CreateRoomResponse, JoinResponse, MyRoom, PartyRequest,
    PartyResponse, RoomSummary, SpectateResponse,
};
use crate::room::{BotSeat, Conn, QueueSeat, Refusal, Restored, Room, RoomError, Who};
use crate::store::{self, FinishedGame, Matching, Status, Store, StoreError};
use crate::{bots, ledger, util};

type RoomHandle = Arc<Mutex<Room>>;
pub type ReplayResponse = (Vec<u8>, Option<Player>);

/// A room stays locked while it saves a move, so this may wait for the database.
fn lock(room: &RoomHandle) -> MutexGuard<'_, Room> {
    wait_lock(|| room.try_lock(), || room.lock())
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
    quiesce: Arc<Mutex<Option<Instant>>>,
    /// Set once at startup when `ACCOUNTS_INTERNAL_URL` is configured.
    accounts: OnceLock<Arc<Accounts>>,
    /// Rooms the accounts queue asked for, by request, so a redelivered
    /// request gets the same room.
    queue_requests: Mutex<HashMap<Uuid, String>>,
    /// Held while a party link finds or makes its room, so two people opening
    /// it at once share one.
    opening_party: Mutex<()>,
    /// Browser-played game submissions per account.
    local_rate: crate::local::RateLimit,
    /// Replay links changed, and shared replays opened, per client address.
    pub(crate) share_limit: Limiter,
    pub(crate) shared_view_limit: Limiter,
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
            quiesce: Arc::new(Mutex::new(None)),
            accounts: OnceLock::new(),
            queue_requests: Mutex::new(HashMap::new()),
            opening_party: Mutex::new(()),
            local_rate: crate::local::RateLimit::default(),
            share_limit: Limiter::new(limits::MAX_SHARES),
            shared_view_limit: Limiter::new(limits::MAX_SHARED_VIEWS),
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

    pub fn store(&self) -> Option<&Arc<Store>> {
        self.store.as_ref()
    }

    pub fn local_rate_limit(&self) -> &crate::local::RateLimit {
        &self.local_rate
    }

    pub fn has_store(&self) -> bool {
        self.store.is_some()
    }

    /// The accounts connection, when accounts are configured.
    pub fn accounts(&self) -> Option<&Arc<Accounts>> {
        self.accounts.get()
    }

    /// Turns accounts on: settles the ledger of every game the last run
    /// left, lines the restored rooms up with it, then starts delivery and
    /// the event stream. Called once, before the server takes requests.
    pub async fn set_accounts(
        self: &Arc<Self>,
        accounts: Arc<Accounts>,
    ) -> Result<(), ClientError> {
        let client = accounts.client().clone();
        // Recovery must precede delivery: a match whose game is gone is
        // abandoned instead of left open.
        for (id, _) in client.store().ledger_entries().await? {
            let local_ref = ledger::local_ref_of(id);
            let status = self
                .store
                .as_ref()
                .and_then(|s| s.game_status(&local_ref).ok().flatten());
            client
                .store()
                .recover(id, status.as_deref() == Some("active"))
                .await?;
        }
        let entries: HashMap<String, game_accounts::store::LedgerEntry> = client
            .store()
            .ledger_entries()
            .await?
            .into_iter()
            .map(|(id, entry)| (ledger::local_ref_of(id), entry))
            .collect();
        let gate = accounts.penalty_gate();
        let now = Instant::now();
        let snapshot: Vec<(String, RoomHandle)> = self
            .read_rooms()
            .iter()
            .map(|(code, room)| (code.clone(), room.clone()))
            .collect();
        let mut void = Vec::new();
        for (code, handle) in snapshot {
            let mut room = lock(&handle);
            room.enable_accounts(gate.clone());
            let entry = room.local_ref().and_then(|r| entries.get(r));
            if !room.reconcile_ledger(entry, now) {
                void.push(code);
            } else if let Some(request) = room.queue_request() {
                self.queue_requests().insert(request, code);
            }
        }
        if !void.is_empty() {
            tracing::warn!(rooms = void.len(), "restored matches were called off");
            let mut rooms = self.write_rooms();
            for code in void {
                rooms.remove(&code);
            }
        }
        let events = client.events();
        accounts.load_bots().await;
        if self.accounts.set(accounts.clone()).is_err() {
            return Err(ClientError::Config("accounts are already set".into()));
        }
        accounts.start();
        self.spawn_account_events(events);
        tracing::info!(public_url = accounts.public_url(), "accounts on");
        Ok(())
    }

    fn queue_requests(&self) -> MutexGuard<'_, HashMap<Uuid, String>> {
        self.queue_requests
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn spawn_account_events(
        self: &Arc<Self>,
        mut events: tokio::sync::broadcast::Receiver<game_accounts::protocol::EventEnvelope>,
    ) {
        use tokio::sync::broadcast::error::RecvError;
        let weak = Arc::downgrade(self);
        tokio::spawn(async move {
            loop {
                let received = events.recv().await;
                let Some(state) = weak.upgrade() else { break };
                match received {
                    Ok(envelope) => state.on_accounts_event(&envelope.event),
                    Err(RecvError::Lagged(missed)) => {
                        tracing::warn!(missed, "accounts events lagged; rechecking every player");
                        if let Some(accounts) = state.accounts() {
                            let verifier = accounts.client().verifier().clone();
                            let now = game_accounts::client::unix_now();
                            state.close_signed_in(|p| !verifier.admitted_player_allowed(p, now));
                        }
                    }
                    Err(RecvError::Closed) => break,
                }
            }
        });
    }

    /// Acts on one accounts event: queue rooms, and disconnecting players
    /// whose session or account was revoked.
    pub fn on_accounts_event(&self, event: &AccountsEvent) {
        let now = game_accounts::client::unix_now();
        match event {
            AccountsEvent::CreateRoom {
                request_id,
                seats,
                pool,
                rules_version,
                variant,
                rated,
                time_control,
                join_deadline,
                ..
            } => {
                let made = self.create_queue_room(
                    *request_id,
                    seats,
                    pool,
                    rules_version,
                    variant,
                    *rated,
                    time_control,
                    *join_deadline,
                );
                let ack = match made {
                    Ok(room_code) => RoomRequestState::Created { room_code },
                    Err(reason) => {
                        tracing::warn!(request = %request_id, %reason, "queue room refused");
                        RoomRequestState::Failed { reason }
                    }
                };
                if let Some(accounts) = self.accounts() {
                    let client = accounts.client().clone();
                    let request_id = *request_id;
                    tokio::spawn(async move {
                        if let Err(error) = client.room_request_ack(request_id, ack).await {
                            tracing::warn!(request = %request_id, %error, "queue room ack failed");
                        }
                    });
                }
            }
            AccountsEvent::CancelRoom { request_id } => {
                let code = self.queue_requests().get(request_id).cloned();
                if let Some(code) = code
                    && let Ok(handle) = self.find_room(&code)
                    && lock(&handle).cancel_queue()
                {
                    tracing::info!(room = %code, request = %request_id, "queue room canceled");
                }
            }
            _ => {
                self.close_signed_in(|p| TokenVerifier::closes_player(event, p, now));
            }
        }
    }

    fn close_signed_in(&self, closes: impl Fn(&game_accounts::Player) -> bool) {
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        let mut closed = 0;
        for handle in snapshot {
            closed += lock(&handle).close_signed_in(&closes, Instant::now());
        }
        if closed > 0 {
            tracing::info!(closed, "signed-out players disconnected");
        }
    }

    /// The room the accounts queue asked for: both seats reserved for the
    /// matched players. A repeated request gets the room already made.
    #[allow(clippy::too_many_arguments)]
    fn create_queue_room(
        &self,
        request_id: Uuid,
        seats: &[game_accounts::protocol::Seat],
        pool: &str,
        rules_version: &str,
        variant: &str,
        rated: bool,
        time_control: &TimeControl,
        join_deadline: Option<i64>,
    ) -> Result<String, String> {
        let accounts = self.accounts().ok_or("accounts are off")?;
        // Not held while waiting for the rooms, which may be waiting to be saved.
        let made = self.queue_requests().get(&request_id).cloned();
        if let Some(code) = made
            && self.read_rooms().contains_key(&code)
        {
            return Ok(code);
        }
        let variant = match variant {
            "stratego" => Variant::Stratego,
            "fieldtactics" => Variant::FieldTactics,
            other => return Err(format!("unknown variant {other:?}")),
        };
        if rules_version != field_tactics_core::RULES_REV.to_string() {
            return Err(format!("rules version {rules_version} is not served here"));
        }
        if seats.len() != 2 {
            return Err("only two players are supported".into());
        }
        let mut by_seat: [Option<QueueSeat>; 2] = [None, None];
        for seat in seats {
            let slot = by_seat
                .get_mut(usize::from(seat.seat))
                .ok_or("seats must be 0 and 1")?;
            *slot = Some(if seat.bot {
                let strategy = accounts
                    .bot_strategy(seat.account_id)
                    .ok_or("unknown bot account")?;
                let (bot_variant, difficulty) =
                    bots::parse_strategy(&strategy).ok_or("unknown bot strategy")?;
                if bot_variant != variant {
                    return Err(format!("bot {strategy} plays another variant"));
                }
                let account = accounts.bot_account(&strategy);
                QueueSeat::Bot(BotSeat {
                    difficulty,
                    account,
                })
            } else {
                QueueSeat::Human(seat.account_id)
            });
        }
        let [Some(first), Some(second)] = by_seat else {
            return Err("seats must be 0 and 1".into());
        };
        match (&first, &second) {
            (QueueSeat::Bot(_), QueueSeat::Bot(_)) => {
                return Err("a queue room needs a human player".into());
            }
            (QueueSeat::Human(a), QueueSeat::Human(b)) if a == b => {
                return Err("seats must be held by two players".into());
            }
            (QueueSeat::Bot(_), _) | (_, QueueSeat::Bot(_)) if rated => {
                return Err("games with a bot are never rated".into());
            }
            _ => {}
        }
        let accounts_by_seat = [first, second];
        let timer = match time_control {
            TimeControl::Realtime { turn_secs: 0 } => None,
            TimeControl::Realtime { turn_secs }
                if self.config.timer_options.contains(turn_secs) =>
            {
                Some(*turn_secs)
            }
            _ => return Err("unsupported time control".into()),
        };
        if self.store.is_none() {
            return Err("this server keeps no game log".into());
        }
        let rules = parse_rules(variant, None).map_err(|e| e.message)?;
        let now = Instant::now();
        let join_window = join_deadline
            .map(|at| at.saturating_sub(game_accounts::client::unix_now()))
            .map_or(Duration::from_secs(60), |secs| {
                Duration::from_secs(u64::try_from(secs).unwrap_or(0))
            });
        let mut rooms = self.write_rooms();
        if self.quiesce_until(now).is_some() {
            return Err("the server is updating".into());
        }
        let code = self.allocate_code(&rooms).map_err(|e| e.message)?;
        let mut room = Room::new(
            code.clone(),
            self.config.clone(),
            rules,
            timer,
            now,
            self.store.clone(),
        );
        room.enable_accounts(accounts.penalty_gate());
        room.reserve_queue(
            request_id,
            Matching {
                pool: pool.to_string(),
                rated,
                request_id: Some(request_id),
            },
            accounts_by_seat,
            now + join_window,
            now,
        );
        rooms.insert(code.clone(), Arc::new(Mutex::new(room)));
        self.queue_requests().insert(request_id, code.clone());
        tracing::info!(room = %code, request = %request_id, pool, rated, "queue room created");
        Ok(code)
    }

    /// Every live room the account holds a seat in.
    pub fn rooms_for(&self, account: Uuid) -> Vec<MyRoom> {
        let now = Instant::now();
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        let mut mine: Vec<MyRoom> = snapshot
            .iter()
            .filter_map(|handle| {
                let room = lock(handle);
                let seat = room.seat_of(account)?;
                (!room.is_closed()).then(|| MyRoom {
                    seat,
                    room: room.summary(now),
                })
            })
            .collect();
        mine.sort_by(|a, b| a.room.code.cmp(&b.room.code));
        mine
    }

    /// When the current quiesce ends, if one is in force. One whose time is
    /// up is released here, so it never outlives its TTL.
    fn quiesce_until(&self, now: Instant) -> Option<Instant> {
        quiesce_until(&self.quiesce, now)
    }

    /// Starts any bot move due in the room. The move is worked out on a
    /// blocking thread (inline without a runtime) and played once the room
    /// lock is taken again; a pause or a newer action in the meantime makes
    /// the room drop it and ask again later.
    fn drive_bots(&self, handle: &RoomHandle) {
        drive_bots_in(handle, &self.quiesce);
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

    /// A finished game with a replay. Live, abandoned and unknown ones are
    /// all `None`.
    pub fn finished_game(&self, local_ref: &str) -> Result<Option<FinishedGame>, StoreError> {
        match (self.store.as_ref(), store::parse_local_ref(local_ref)) {
            (Some(store), Some(local_ref)) => store.finished_game(&local_ref),
            _ => Ok(None),
        }
    }

    /// The replay of a finished game and the authenticated seat if restricted to its
    /// players. A game where any human seat held an account is shown only to
    /// those accounts (`viewer`); anything else is `None`, as if unknown.
    pub fn replay(
        &self,
        local_ref: &str,
        viewer: Option<uuid::Uuid>,
    ) -> Result<Option<ReplayResponse>, StoreError> {
        let Some(game) = self.finished_game(local_ref)? else {
            return Ok(None);
        };
        let accounts = game.accounts();
        let bundle = game.bundle;
        if accounts.is_empty() {
            return Ok(Some((bundle, None)));
        }
        let seat = Player::BOTH.into_iter().find(|&p| {
            game.seats[p]
                .as_ref()
                .is_some_and(|s| s.bot.is_none() && viewer.is_some() && s.account_id == viewer)
        });
        Ok(seat.map(|p| (bundle, Some(p))))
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
        wait_lock(|| self.rooms.try_read(), || self.rooms.read())
    }

    fn write_rooms(&self) -> std::sync::RwLockWriteGuard<'_, HashMap<String, RoomHandle>> {
        wait_lock(|| self.rooms.try_write(), || self.rooms.write())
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

    /// Opens a room and seats its creator: a signed-in `player`, otherwise an
    /// anonymous one with a bearer token.
    pub fn create_room(
        &self,
        req: CreateRoomRequest,
        player: Option<&game_accounts::Player>,
    ) -> Result<CreateRoomResponse, ApiError> {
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
        let bot = match req.bot.as_deref() {
            None => None,
            Some(name) => {
                let difficulty = bots::parse_difficulty(name).ok_or_else(|| {
                    ApiError::bad_request(
                        "bad_bot",
                        "bot must be recruit, sergeant, commander or general",
                    )
                })?;
                let account = self
                    .accounts()
                    .and_then(|a| a.bot_account(&bots::strategy_id(variant, difficulty)));
                Some(BotSeat {
                    difficulty,
                    account,
                })
            }
        };
        if req.rated {
            return Err(ApiError::bad_request(
                "bad_rated",
                "private rooms and games against bots are never rated; use the queue",
            ));
        }

        let now = Instant::now();
        let mut rooms = self.write_rooms();
        if self.quiesce_until(now).is_some() {
            return Err(updating());
        }
        let code = self.allocate_code(&rooms)?;
        let mut room = Room::new(
            code.clone(),
            self.config.clone(),
            rules,
            req.timer_seconds,
            now,
            self.store.clone(),
        );
        if let Some(accounts) = self.accounts() {
            room.enable_accounts(accounts.penalty_gate());
        }
        if req.hints {
            room.enable_hints();
        }
        if let Some(party) = req.party {
            room.set_party(party);
        }

        if let Some(bot) = &bot {
            room.seat_bot(seat.opponent(), bot, now);
        }
        let token = match player {
            Some(player) => {
                room.seat_creator_account(seat, player.id, &player.name, player.guest, now);
                None
            }
            None => Some(room.seat_creator(seat, &req.name, now)),
        };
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

    fn allocate_code(&self, rooms: &HashMap<String, RoomHandle>) -> Result<String, ApiError> {
        if rooms.len() >= self.config.max_rooms {
            return Err(ApiError::new(
                StatusCode::SERVICE_UNAVAILABLE,
                "server_full",
                "the server is hosting as many rooms as it allows; try again later",
            ));
        }
        let mut rng = rand::rng();
        let lost = self.lost.read().unwrap_or_else(PoisonError::into_inner);
        (0..50)
            .map(|_| util::generate_code(&mut rng))
            .find(|code| !rooms.contains_key(code) && !lost.contains(code))
            .ok_or_else(|| {
                ApiError::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "server_full",
                    "could not allocate a room code",
                )
            })
    }

    pub fn join_room(
        &self,
        code: &str,
        name: &str,
        player: Option<&game_accounts::Player>,
    ) -> Result<JoinResponse, ApiError> {
        let handle = self.find_room(code)?;
        let mut room = lock(&handle);
        self.sync_pause(&mut room, Instant::now());
        let now = Instant::now();
        let (seat, token) = match player {
            Some(player) => (
                room.join_account(player.id, &player.name, player.guest, now)
                    .map_err(refusal)?,
                None,
            ),
            None => {
                let (seat, token) = room.join(name, now).map_err(refusal)?;
                (seat, Some(token))
            }
        };
        tracing::info!(room = %room.code(), seat = ?seat, "player joined");
        Ok(JoinResponse {
            token,
            seat,
            room: room.summary(now),
        })
    }

    /// Joins the party's live room, or creates it when there is none.
    pub fn open_party(
        &self,
        party: Uuid,
        req: PartyRequest,
        player: Option<&game_accounts::Player>,
    ) -> Result<PartyResponse, ApiError> {
        let _opening = wait_lock(
            || self.opening_party.try_lock(),
            || self.opening_party.lock(),
        );
        if let Some(code) = self.party_room(party) {
            match self.join_room(&code, &req.player_name, player) {
                Ok(joined) => {
                    return Ok(PartyResponse {
                        joined,
                        room_code: code,
                        created: false,
                    });
                }
                // It closed since it was looked up.
                Err(error) if error.code == "room_not_found" => {}
                Err(error) => {
                    return Err(ApiError {
                        room_code: Some(code),
                        ..error
                    });
                }
            }
        }
        let made = self.create_room(
            CreateRoomRequest {
                name: req.player_name,
                variant: req.variant,
                party: Some(party),
                ..CreateRoomRequest::default()
            },
            player,
        )?;
        Ok(PartyResponse {
            joined: JoinResponse {
                token: made.token,
                seat: made.seat,
                room: made.room,
            },
            room_code: made.code,
            created: true,
        })
    }

    fn party_room(&self, party: Uuid) -> Option<String> {
        let snapshot: Vec<RoomHandle> = self.read_rooms().values().cloned().collect();
        snapshot.iter().find_map(|handle| {
            let room = lock(handle);
            (room.party() == Some(party) && !room.is_closed()).then(|| room.code().to_string())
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
        let who = room
            .attach(token, conn, Instant::now())
            .ok_or(AttachFailure::BadToken)?;
        drop(room);
        self.drive_bots(&handle);
        Ok(who)
    }

    /// Binds a socket to the seat a signed-in player holds. In a queue room
    /// the second arrival asks accounts to open the match.
    pub fn attach_account(
        &self,
        code: &str,
        player: &game_accounts::Player,
        conn: Conn,
    ) -> Result<Who, AttachFailure> {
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
        let now = Instant::now();
        self.sync_pause(&mut room, now);
        let who = room
            .attach_account(player, conn, now)
            .ok_or(AttachFailure::BadToken)?;
        if let Some(open) = room.take_queue_open(now)
            && let Some(accounts) = self.accounts()
        {
            let client = accounts.client().clone();
            let handle = handle.clone();
            let quiesce = self.quiesce.clone();
            tokio::spawn(async move {
                let result = client
                    .open_queued_match(open.open, open.deadline)
                    .await
                    .map_err(|e| e.to_string());
                let now = Instant::now();
                lock(&handle).queue_opened(result, now);
                drive_bots_in(&handle, &quiesce);
            });
        }
        drop(room);
        self.drive_bots(&handle);
        Ok(who)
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
        let result = room.handle(who, msg, Instant::now());
        drop(room);
        self.drive_bots(&handle);
        result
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
                drop(rooms);
                let rooms = self.read_rooms();
                self.queue_requests()
                    .retain(|_, code| rooms.contains_key(code));
            } else {
                drop(room);
                self.drive_bots(&handle);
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

/// See [`AppState::drive_bots`].
fn drive_bots_in(handle: &RoomHandle, quiesce: &Arc<Mutex<Option<Instant>>>) {
    let Some(job) = lock(handle).bot_job() else {
        return;
    };
    let handle = handle.clone();
    let quiesce = quiesce.clone();
    let work = move || {
        let done = job.run();
        let now = Instant::now();
        let mut room = lock(&handle);
        room.sync_pause(quiesce_until(&quiesce, now), now);
        room.bot_done(done, now);
    };
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn_blocking(work);
        }
        Err(_) => work(),
    }
}

/// When the quiesce held in `quiesce` ends, releasing one whose time is up.
fn quiesce_until(quiesce: &Mutex<Option<Instant>>, now: Instant) -> Option<Instant> {
    let mut until = quiesce.lock().unwrap_or_else(PoisonError::into_inner);
    if until.is_some_and(|at| now >= at) {
        *until = None;
        tracing::warn!("quiesce ran out; released");
    }
    *until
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
