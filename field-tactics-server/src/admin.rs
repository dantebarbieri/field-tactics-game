//! The admin listener: the quiesce barrier deploys use around a snapshot.
//!
//! It is served on its own socket bound to 127.0.0.1 inside the container and
//! never published; a deploy reaches it with
//! `docker exec <service> game-admin quiesce|release`.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::body::Bytes;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post};
use serde::Deserialize;

use crate::http::ApiError;
use crate::state::{AppState, MAX_QUIESCE, QuiesceStatus};

/// What `game-admin quiesce` asks for when it is not told.
pub const DEFAULT_QUIESCE_SECS: u64 = 60;

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuiesceRequest {
    ttl_secs: Option<u64>,
}

pub fn router(state: Arc<AppState>) -> Router {
    Router::new()
        .route("/admin/quiesce", post(quiesce))
        .route("/admin/release", post(release))
        .route("/admin/status", get(status))
        .with_state(state)
}

/// Returns once every write that was under way has finished.
async fn quiesce(
    State(state): State<Arc<AppState>>,
    body: Bytes,
) -> Result<Json<QuiesceStatus>, ApiError> {
    let request = if body.iter().all(u8::is_ascii_whitespace) {
        QuiesceRequest::default()
    } else {
        serde_json::from_slice::<QuiesceRequest>(&body)
            .map_err(|e| ApiError::bad_request("bad_input", format!("invalid body: {e}")))?
    };
    let ttl_secs = request.ttl_secs.unwrap_or(DEFAULT_QUIESCE_SECS);
    if ttl_secs == 0 || ttl_secs > MAX_QUIESCE.as_secs() {
        return Err(ApiError::bad_request(
            "bad_ttl",
            format!("ttl_secs must be from 1 to {}", MAX_QUIESCE.as_secs()),
        ));
    }
    // Waiting for room locks blocks, so keep it off the async workers.
    let status = tokio::task::spawn_blocking(move || state.quiesce(Duration::from_secs(ttl_secs)))
        .await
        .map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "quiesce failed",
            )
        })?;
    Ok(Json(status))
}

async fn release(State(state): State<Arc<AppState>>) -> Result<Json<QuiesceStatus>, ApiError> {
    tokio::task::spawn_blocking(move || state.release())
        .await
        .map(Json)
        .map_err(|_| {
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal",
                "release failed",
            )
        })
}

async fn status(State(state): State<Arc<AppState>>) -> Json<QuiesceStatus> {
    Json(state.quiesce_status())
}
