use std::path::PathBuf;
use std::time::Duration;

/// Everything the operator or a test can tune. `Default` gives the production
/// values documented in docs/PROTOCOL.md and docs/DEPLOYMENT.md.
#[derive(Debug, Clone)]
pub struct Config {
    /// Empty = no CORS headers, "*" = any origin, otherwise one exact origin.
    pub cors_origin: String,
    pub max_rooms: usize,
    /// Registered spectators per room.
    pub max_spectators: usize,
    /// Concurrent WebSocket connections, whole server.
    pub max_connections: usize,
    /// Largest accepted client WebSocket text frame, in bytes.
    pub max_message_bytes: usize,
    pub max_name_chars: usize,
    /// Token bucket per connection: burst size and sustained messages/second.
    pub rate_burst: u32,
    pub rate_per_sec: u32,
    /// Nothing but pings for this long closes the room.
    pub room_idle: Duration,
    /// Nobody connected for this long closes the room.
    pub room_empty: Duration,
    /// A room nobody ever connected to (created over REST only) closes after this long.
    pub room_unclaimed: Duration,
    /// A seat holder missing this long during play forfeits.
    pub abandon_after: Duration,
    /// A spectator that dropped is forgotten after this long.
    pub spectator_grace: Duration,
    pub ping_interval: Duration,
    /// A peer silent (not even a pong) this long is dropped.
    pub idle_timeout: Duration,
    /// Allowed values for `timer_seconds` when creating a room.
    pub timer_options: Vec<u32>,
    /// Length of one "timer second". Tests shrink it; production keeps one second.
    pub timer_unit: Duration,
    /// How often the janitor looks at deadlines and idle rooms.
    pub tick_interval: Duration,
    /// Queued frames per connection before a slow client is dropped.
    pub outbox_capacity: usize,
    /// Where `game.db` lives. With it, every game is logged as it is played,
    /// resumes after a restart, and leaves a replay; without it rooms live
    /// only in memory.
    pub state_dir: Option<PathBuf>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            cors_origin: String::new(),
            max_rooms: 200,
            max_spectators: 20,
            max_connections: 1000,
            max_message_bytes: 4096,
            max_name_chars: 24,
            rate_burst: 30,
            rate_per_sec: 10,
            room_idle: Duration::from_secs(1800),
            room_empty: Duration::from_secs(600),
            room_unclaimed: Duration::from_secs(120),
            abandon_after: Duration::from_secs(300),
            spectator_grace: Duration::from_secs(120),
            ping_interval: Duration::from_secs(20),
            idle_timeout: Duration::from_secs(60),
            timer_options: vec![30, 60, 120, 300],
            timer_unit: Duration::from_secs(1),
            tick_interval: Duration::from_millis(250),
            outbox_capacity: 64,
            state_dir: None,
        }
    }
}
