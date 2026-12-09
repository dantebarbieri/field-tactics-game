use clap::Parser;
use field_tactics_server::{Config, app};
use tracing_subscriber::EnvFilter;

#[derive(Parser, Debug)]
#[command(version, about = "Field Tactics server")]
struct Args {
    #[arg(long, env = "FIELD_TACTICS_PORT", default_value_t = 8080)]
    port: u16,

    /// Allowed CORS origin. Empty disables CORS, "*" allows any origin.
    #[arg(long, env = "FIELD_TACTICS_CORS_ORIGIN", default_value = "")]
    cors_origin: String,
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
    let config = Config {
        cors_origin: args.cors_origin,
    };

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", args.port)).await?;
    tracing::info!("listening on {}", listener.local_addr()?);
    axum::serve(listener, app(&config)).await
}
