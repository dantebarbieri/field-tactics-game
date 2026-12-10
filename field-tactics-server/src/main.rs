use std::path::PathBuf;
use std::time::Duration;

use clap::Parser;
use field_tactics_server::{Config, try_app_with_state};
use tracing_subscriber::EnvFilter;

/// How long open sockets get to finish after a shutdown signal.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(3);

#[derive(Parser, Debug)]
#[command(version, about = "Field Tactics server")]
struct Args {
    #[arg(long, env = "FIELD_TACTICS_PORT", default_value_t = 8080)]
    port: u16,

    /// Allowed CORS origin. Empty disables CORS, "*" allows any origin.
    #[arg(long, env = "FIELD_TACTICS_CORS_ORIGIN", default_value = "")]
    cors_origin: String,

    /// Rooms hosted at once.
    #[arg(long, env = "FIELD_TACTICS_MAX_ROOMS", default_value_t = 200)]
    max_rooms: usize,

    /// Registered spectators per room.
    #[arg(long, env = "FIELD_TACTICS_MAX_SPECTATORS", default_value_t = 20)]
    max_spectators: usize,

    /// Concurrent WebSocket connections, whole server.
    #[arg(long, env = "FIELD_TACTICS_MAX_CONNECTIONS", default_value_t = 1000)]
    max_connections: usize,

    /// Largest accepted WebSocket text message, in bytes.
    #[arg(long, env = "FIELD_TACTICS_MAX_MESSAGE_BYTES", default_value_t = 4096)]
    max_message_bytes: usize,

    /// Longest display name, in characters.
    #[arg(long, env = "FIELD_TACTICS_MAX_NAME_CHARS", default_value_t = 24)]
    max_name_chars: usize,

    /// Messages a connection may send at once.
    #[arg(long, env = "FIELD_TACTICS_RATE_BURST", default_value_t = 30)]
    rate_burst: u32,

    /// Messages per second a connection may sustain.
    #[arg(long, env = "FIELD_TACTICS_RATE_PER_SEC", default_value_t = 10)]
    rate_per_sec: u32,

    /// A room with no game activity for this long is closed.
    #[arg(long, env = "FIELD_TACTICS_ROOM_IDLE_SECS", default_value_t = 1800)]
    room_idle_secs: u64,

    /// A room nobody is connected to for this long is closed.
    #[arg(long, env = "FIELD_TACTICS_ROOM_EMPTY_SECS", default_value_t = 600)]
    room_empty_secs: u64,

    /// A room nobody ever connected to is closed after this long.
    #[arg(long, env = "FIELD_TACTICS_ROOM_UNCLAIMED_SECS", default_value_t = 120)]
    room_unclaimed_secs: u64,

    /// A player missing this long during play forfeits.
    #[arg(long, env = "FIELD_TACTICS_ABANDON_SECS", default_value_t = 300)]
    abandon_secs: u64,

    /// Seconds between server pings.
    #[arg(long, env = "FIELD_TACTICS_PING_INTERVAL_SECS", default_value_t = 20)]
    ping_interval_secs: u64,

    /// A connection silent for this long is dropped.
    #[arg(long, env = "FIELD_TACTICS_IDLE_TIMEOUT_SECS", default_value_t = 60)]
    idle_timeout_secs: u64,

    /// Directory for game.db (the game log and replays). Unset keeps every
    /// room in memory only, as before.
    #[arg(long, env = "STATE_DIR")]
    state_dir: Option<PathBuf>,

    /// Port of the admin listener (quiesce/release for deploys). It binds
    /// 127.0.0.1 only and is not meant to be published; 0 turns it off.
    #[arg(long, env = "FIELD_TACTICS_ADMIN_PORT", default_value_t = 9090)]
    admin_port: u16,
}

impl Args {
    fn config(&self) -> Config {
        Config {
            cors_origin: self.cors_origin.clone(),
            max_rooms: self.max_rooms,
            max_spectators: self.max_spectators,
            max_connections: self.max_connections,
            max_message_bytes: self.max_message_bytes,
            max_name_chars: self.max_name_chars,
            rate_burst: self.rate_burst,
            rate_per_sec: self.rate_per_sec,
            room_idle: Duration::from_secs(self.room_idle_secs),
            room_empty: Duration::from_secs(self.room_empty_secs),
            room_unclaimed: Duration::from_secs(self.room_unclaimed_secs),
            abandon_after: Duration::from_secs(self.abandon_secs),
            ping_interval: Duration::from_secs(self.ping_interval_secs.max(1)),
            idle_timeout: Duration::from_secs(self.idle_timeout_secs.max(1)),
            state_dir: self
                .state_dir
                .clone()
                .filter(|dir| !dir.as_os_str().is_empty()),
            ..Config::default()
        }
    }
}

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("field_tactics_server=info,tower_http=info")),
        )
        .init();

    let args = Args::parse();
    let config = args.config();
    let (router, state) = try_app_with_state(&config).map_err(|error| {
        tracing::error!(%error, "could not open the game store");
        std::io::Error::other(error.to_string())
    })?;
    let accounts = field_tactics_server::accounts::Accounts::from_env(config.state_dir.as_deref())
        .await
        .map_err(|error| {
            tracing::error!(%error, "could not connect to accounts");
            std::io::Error::other(error.to_string())
        })?;
    if let Some(accounts) = &accounts {
        state
            .set_accounts(accounts.clone())
            .await
            .map_err(|error| {
                tracing::error!(%error, "could not start accounts");
                std::io::Error::other(error.to_string())
            })?;
    }

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", args.port)).await?;
    tracing::info!(
        addr = %listener.local_addr()?,
        max_rooms = config.max_rooms,
        max_connections = config.max_connections,
        state_dir = ?config.state_dir,
        "listening"
    );

    if args.admin_port != 0 {
        let admin = tokio::net::TcpListener::bind(("127.0.0.1", args.admin_port)).await?;
        tracing::info!(addr = %admin.local_addr()?, "admin listening");
        let admin_router = field_tactics_server::admin::router(state.clone());
        tokio::spawn(async move {
            if let Err(error) = axum::serve(admin, admin_router).await {
                tracing::error!(%error, "admin listener stopped");
            }
        });
    }

    let shutdown_state = state.clone();
    axum::serve(listener, router)
        .with_graceful_shutdown(async move {
            shutdown_signal().await;
            tracing::info!("shutdown requested; closing sockets");
            shutdown_state.begin_shutdown();
            shutdown_state.wait_for_connections(SHUTDOWN_GRACE).await;
        })
        .await?;
    if let Some(accounts) = accounts {
        accounts.shutdown().await;
    }
    tracing::info!("stopped");
    Ok(())
}

#[cfg(unix)]
async fn shutdown_signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let terminate = signal(SignalKind::terminate());
    let interrupt = tokio::signal::ctrl_c();
    match terminate {
        Ok(mut terminate) => {
            tokio::select! {
                _ = terminate.recv() => {}
                _ = interrupt => {}
            }
        }
        Err(_) => {
            let _ = interrupt.await;
        }
    }
}

#[cfg(not(unix))]
async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
}
