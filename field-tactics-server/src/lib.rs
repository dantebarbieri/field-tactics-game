//! Field Tactics online server: REST for rooms, one WebSocket per participant.
//!
//! docs/PROTOCOL.md describes the wire format; docs/DEPLOYMENT.md the
//! operational contract.

pub mod accounts;
pub mod admin;
pub mod blocking;
pub mod bots;
pub mod calibrate;
pub mod config;
pub mod http;
pub mod ledger;
pub mod limits;
pub mod local;
pub mod protocol;
pub mod replay;
pub mod room;
pub mod shared;
pub mod state;
pub mod store;
pub mod util;
pub mod ws;

use std::sync::Arc;

use axum::Router;

pub use config::Config;
pub use state::AppState;

/// Builds the application. Needs a running tokio runtime: it starts the
/// background task that enforces turn timers and expires idle rooms.
pub fn app(config: &Config) -> Router {
    app_with_state(config).0
}

/// Like [`app`], and also hands back the shared state (for graceful shutdown
/// and for tests that want to look inside).
///
/// Panics when `config.state_dir` is set and the store cannot be opened; use
/// [`try_app_with_state`] to handle that.
pub fn app_with_state(config: &Config) -> (Router, Arc<AppState>) {
    try_app_with_state(config).expect("the game store opens")
}

/// Like [`app_with_state`], but reports a store that cannot be opened. With a
/// store, games left unfinished by the last run are restored first.
pub fn try_app_with_state(config: &Config) -> Result<(Router, Arc<AppState>), store::StoreError> {
    let state = AppState::try_new(config)?;
    state.spawn_janitor();
    Ok((http::router(state.clone(), config), state))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use http_body_util::BodyExt;
    use serde_json::Value;
    use tower::ServiceExt;

    async fn get_json(router: Router, path: &str) -> (u16, Value) {
        let response = router
            .oneshot(Request::get(path).body(Body::empty()).unwrap())
            .await
            .unwrap();
        let status = response.status().as_u16();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (
            status,
            serde_json::from_slice(&bytes).unwrap_or(Value::Null),
        )
    }

    #[tokio::test]
    async fn health_is_ok() {
        let (status, body) = get_json(app(&Config::default()), "/api/health").await;
        assert_eq!(status, 200);
        assert_eq!(body["status"], "ok");
    }

    #[tokio::test]
    async fn meta_reports_confirmed_rules_and_limits() {
        let (status, body) = get_json(app(&Config::default()), "/api/meta").await;
        assert_eq!(status, 200);
        assert_eq!(body["rules_status"], "confirmed");
        assert_eq!(body["online"], true);
        assert_eq!(body["timer_options"], serde_json::json!([30, 60, 120, 300]));
        assert_eq!(body["limits"]["room_code_len"], 5);
        assert_eq!(body["limits"]["max_message_bytes"], 4096);
    }

    #[tokio::test]
    async fn unknown_route_is_a_json_404() {
        let (status, body) = get_json(app(&Config::default()), "/api/nope").await;
        assert_eq!(status, 404);
        assert_eq!(body["code"], "not_found");
    }

    #[tokio::test]
    async fn unknown_room_is_404_and_bad_code_too() {
        let (status, body) = get_json(app(&Config::default()), "/api/rooms/ABCDE").await;
        assert_eq!(status, 404);
        assert_eq!(body["code"], "room_not_found");
        let (status, _) = get_json(app(&Config::default()), "/api/rooms/!!").await;
        assert_eq!(status, 404);
    }

    /// The revealed view shows both armies; only a finished game may use it,
    /// and the core already returns it from the ordinary view at that point.
    /// So the server must never call it at all.
    #[test]
    fn server_never_asks_for_the_revealed_view() {
        let needle = concat!("view_", "revealed");
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                assert!(!text.contains(needle), "{} uses {needle}", path.display());
            }
        }
    }
}
