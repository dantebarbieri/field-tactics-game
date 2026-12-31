//! REST endpoints, JSON errors and the router.

use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use field_tactics_core::{BuildInfo, Variant};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tower_http::compression::CompressionLayer;
use tower_http::cors::{AllowOrigin, Any, CorsLayer};
use tower_http::set_header::SetResponseHeaderLayer;

use crate::config::Config;
use crate::protocol::{
    CreateRoomRequest, CreateRoomResponse, JoinResponse, MyRoom, NameRequest, PartyRequest,
    PartyResponse, RoomSummary, SpectateResponse,
};
use crate::state::AppState;
use crate::util::{self, CODE_LEN};
use crate::ws;

/// REST request bodies are tiny; anything bigger is refused.
const MAX_BODY_BYTES: usize = 16 * 1024;

/// An error answered as `{ "code", "message" }` with an HTTP status.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// The room a refused party link leads to, so the page can offer to watch.
    pub room_code: Option<String>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> ApiError {
        ApiError {
            status,
            code,
            message: message.into(),
            room_code: None,
        }
    }

    pub fn bad_request(code: &'static str, message: impl Into<String>) -> ApiError {
        ApiError::new(StatusCode::BAD_REQUEST, code, message)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "code": self.code, "message": self.message });
        if let Some(room_code) = self.room_code {
            body["room_code"] = room_code.into();
        }
        (self.status, Json(body)).into_response()
    }
}

type Shared = Arc<AppState>;

fn parse_body<T: DeserializeOwned>(body: Result<Bytes, BytesRejection>) -> Result<T, ApiError> {
    let bytes = body.map_err(|rejection| {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            ApiError::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "too_large",
                "the request body is too large",
            )
        } else {
            ApiError::bad_request("bad_request", "the request body could not be read")
        }
    })?;
    let bytes = if bytes.is_empty() {
        Bytes::from_static(b"{}")
    } else {
        bytes
    };
    serde_json::from_slice(&bytes)
        .map_err(|e| ApiError::bad_request("bad_request", format!("invalid JSON body: {e}")))
}

async fn health(State(state): State<Shared>) -> Json<Value> {
    Json(json!({
        "status": "ok",
        "rooms": state.room_count(),
        "connections": state.connection_count(),
    }))
}

#[derive(Debug, Serialize)]
struct Limits {
    room_code_len: usize,
    max_rooms: usize,
    max_spectators: usize,
    max_connections: usize,
    max_message_bytes: usize,
    max_name_chars: usize,
    rate_burst: u32,
    rate_per_sec: u32,
    ping_interval_secs: u64,
    idle_timeout_secs: u64,
    abandon_secs: u64,
    room_idle_secs: u64,
    room_empty_secs: u64,
    room_unclaimed_secs: u64,
}

#[derive(Debug, Serialize)]
struct Meta {
    #[serde(flatten)]
    build: BuildInfo,
    online: bool,
    variants: [Variant; 2],
    timer_options: Vec<u32>,
    limits: Limits,
    /// Present when sign-in is on: where browsers sign in.
    #[serde(skip_serializing_if = "Option::is_none")]
    accounts: Option<AccountsMeta>,
}

#[derive(Debug, Serialize)]
struct AccountsMeta {
    public_url: String,
}

async fn meta(State(state): State<Shared>) -> Json<Meta> {
    let c = &state.config;
    Json(Meta {
        build: field_tactics_core::build_info(),
        online: true,
        variants: Variant::ALL,
        timer_options: c.timer_options.clone(),
        limits: Limits {
            room_code_len: CODE_LEN,
            max_rooms: c.max_rooms,
            max_spectators: c.max_spectators,
            max_connections: c.max_connections,
            max_message_bytes: c.max_message_bytes,
            max_name_chars: c.max_name_chars,
            rate_burst: c.rate_burst,
            rate_per_sec: c.rate_per_sec,
            ping_interval_secs: c.ping_interval.as_secs(),
            idle_timeout_secs: c.idle_timeout.as_secs(),
            abandon_secs: c.abandon_after.as_secs(),
            room_idle_secs: c.room_idle.as_secs(),
            room_empty_secs: c.room_empty.as_secs(),
            room_unclaimed_secs: c.room_unclaimed.as_secs(),
        },
        accounts: state.accounts().map(|a| AccountsMeta {
            public_url: a.public_url().to_string(),
        }),
    })
}

/// The signed-in player, when accounts are on. Without accounts the
/// header is ignored and play stays anonymous.
fn signed_in(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<game_accounts::Player>, ApiError> {
    state
        .accounts()
        .map(|accounts| accounts.player(headers))
        .transpose()
}

/// Who takes a seat in a casual room: a signed-in player, or an anonymous
/// one when there is no `Authorization` header at all. A header that does
/// not check out is refused, never treated as anonymous.
fn seat_taker(
    state: &AppState,
    headers: &HeaderMap,
) -> Result<Option<game_accounts::Player>, ApiError> {
    if headers.contains_key(header::AUTHORIZATION) {
        signed_in(state, headers)
    } else {
        Ok(None)
    }
}

async fn create_room(
    State(state): State<Shared>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<(StatusCode, Json<CreateRoomResponse>), ApiError> {
    let player = seat_taker(&state, &headers)?;
    let request: CreateRoomRequest = parse_body(body)?;
    Ok((
        StatusCode::CREATED,
        Json(state.create_room(request, player.as_ref())?),
    ))
}

async fn join_room(
    State(state): State<Shared>,
    Path(code): Path<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<JoinResponse>, ApiError> {
    let player = seat_taker(&state, &headers)?;
    let request: NameRequest = parse_body(body)?;
    Ok(Json(state.join_room(
        &code,
        &request.name,
        player.as_ref(),
    )?))
}

/// Opens a party link: the first caller gets a new room, everyone after that
/// joins it.
async fn open_party(
    State(state): State<Shared>,
    Path(party): Path<String>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<PartyResponse>, ApiError> {
    let player = seat_taker(&state, &headers)?;
    let party = util::parse_party_id(&party)
        .ok_or_else(|| ApiError::bad_request("bad_party", "that is not a party id"))?;
    let request: PartyRequest = parse_body(body)?;
    Ok(Json(state.open_party(party, request, player.as_ref())?))
}

#[derive(Debug, Serialize)]
struct MyRooms {
    rooms: Vec<MyRoom>,
}

/// The rooms the signed-in player holds a seat in, so a game can be picked
/// up again from another tab or device.
async fn my_rooms(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<Json<MyRooms>, ApiError> {
    let Some(player) = signed_in(&state, &headers)? else {
        return Err(ApiError::new(
            StatusCode::NOT_FOUND,
            "not_found",
            "sign-in is not enabled on this server",
        ));
    };
    Ok(Json(MyRooms {
        rooms: state.rooms_for(player.id),
    }))
}

async fn spectate_room(
    State(state): State<Shared>,
    Path(code): Path<String>,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<SpectateResponse>, ApiError> {
    let request: NameRequest = parse_body(body)?;
    Ok(Json(state.spectate_room(&code, &request.name)?))
}

async fn get_room(
    State(state): State<Shared>,
    Path(code): Path<String>,
) -> Result<Json<RoomSummary>, ApiError> {
    Ok(Json(state.room_summary(&code)?))
}

/// A finished game's replay bundle. Live, unknown and abandoned games all
/// answer 404 so a replay never leaks a game in progress. A game with an
/// account seat needs a game token of one of its players (else 404 too, or 503
/// when the token cannot be checked now).
async fn get_replay(
    State(state): State<Shared>,
    Path(local_ref): Path<String>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let (viewer, unchecked) = match state.accounts().map(|a| a.player(&headers)) {
        Some(Ok(player)) => (Some(player.id), None),
        Some(Err(e)) if e.status == StatusCode::SERVICE_UNAVAILABLE => (None, Some(e)),
        _ => (None, None),
    };
    let lookup = tokio::task::spawn_blocking(move || state.replay(&local_ref, viewer)).await;
    match lookup {
        Ok(Ok(Some((bundle, restricted)))) => Ok((
            [
                (header::CONTENT_TYPE, "application/json"),
                (
                    header::CACHE_CONTROL,
                    if restricted {
                        "private, no-store"
                    } else {
                        "public, max-age=31536000, immutable"
                    },
                ),
            ],
            bundle,
        )
            .into_response()),
        Ok(Ok(None)) => Err(unchecked.unwrap_or_else(|| {
            ApiError::new(
                StatusCode::NOT_FOUND,
                "replay_not_found",
                "there is no finished game with that id",
            )
        })),
        Ok(Err(error)) => {
            tracing::error!(%error, "replay lookup failed");
            Err(storage_error())
        }
        Err(error) => {
            tracing::error!(%error, "replay lookup panicked");
            Err(storage_error())
        }
    }
}

fn storage_error() -> ApiError {
    ApiError::new(
        StatusCode::INTERNAL_SERVER_ERROR,
        "storage_failed",
        "the replay could not be read",
    )
}

async fn not_found() -> ApiError {
    ApiError::new(StatusCode::NOT_FOUND, "not_found", "no such endpoint")
}

fn cors_layer(origin: &str) -> Option<CorsLayer> {
    let layer = CorsLayer::new()
        .allow_methods(Any)
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION]);
    match origin {
        "" => None,
        "*" => Some(layer.allow_origin(Any)),
        origin => origin
            .parse::<HeaderValue>()
            .ok()
            .map(|value| layer.allow_origin(AllowOrigin::exact(value))),
    }
}

pub fn router(state: Shared, config: &Config) -> Router {
    // The socket route stays outside the compression layer: it only ever
    // upgrades, and wrapping the upgrade response buys nothing.
    let rest = Router::new()
        .route("/api/health", get(health))
        .route("/api/meta", get(meta))
        .route("/api/rooms", post(create_room))
        .route("/api/rooms/{code}", get(get_room))
        .route("/api/rooms/{code}/join", post(join_room))
        .route("/api/rooms/{code}/spectate", post(spectate_room))
        .route("/api/party/{party_id}", post(open_party))
        .route("/api/replays/{local_ref}", get(get_replay))
        .route("/api/me/rooms", get(my_rooms))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CompressionLayer::new());
    let local = Router::new()
        .route("/api/history/local", post(crate::local::handler))
        .layer(DefaultBodyLimit::max(crate::local::MAX_BODY_BYTES));
    let socket = Router::new().route("/api/rooms/{code}/ws", get(ws::upgrade));

    let mut router = rest
        .merge(local)
        .merge(socket)
        .fallback(not_found)
        .layer(SetResponseHeaderLayer::overriding(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(SetResponseHeaderLayer::overriding(
            header::X_CONTENT_TYPE_OPTIONS,
            HeaderValue::from_static("nosniff"),
        ))
        .with_state(state);
    if let Some(cors) = cors_layer(&config.cors_origin) {
        router = router.layer(cors);
    }
    router
}
