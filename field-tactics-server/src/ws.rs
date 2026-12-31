//! The WebSocket endpoint: one task per connection that forwards frames from
//! the room to the socket and messages from the socket to the room.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::extract::ws::{CloseFrame, Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::response::Response;
use futures_util::{Sink, SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::Value;
use tokio::sync::mpsc;
use tokio::time::MissedTickBehavior;

use crate::accounts::{UNAVAILABLE, is_unchecked};
use crate::protocol::{ClientMessage, ServerMessage, error_frame};
use crate::room::{Conn, Outgoing};
use crate::state::{AppState, AttachFailure};

/// A peer that will not read for this long is dropped instead of waited on.
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
/// Consecutive rate-limited messages after which the socket is closed.
const MAX_RATE_VIOLATIONS: u32 = 50;
/// Malformed messages tolerated on one connection before it is closed.
const MAX_BAD_MESSAGES: u32 = 5;

/// A token bucket: `burst` messages at once, refilled at `per_sec`.
#[derive(Debug)]
pub struct RateLimiter {
    capacity: f64,
    per_sec: f64,
    tokens: f64,
    last: Instant,
}

impl RateLimiter {
    pub fn new(burst: u32, per_sec: u32, now: Instant) -> RateLimiter {
        let capacity = f64::from(burst.max(1));
        RateLimiter {
            capacity,
            per_sec: f64::from(per_sec),
            tokens: capacity,
            last: now,
        }
    }

    pub fn allow(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last).as_secs_f64();
        self.last = now;
        self.tokens = (self.tokens + elapsed * self.per_sec).min(self.capacity);
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct WsQuery {
    token: Option<String>,
}

/// Always upgrades: bad tokens and unknown rooms are reported over the socket
/// (an `error` frame and a close code), which a browser can actually observe.
pub async fn upgrade(
    State(state): State<Arc<AppState>>,
    Path(code): Path<String>,
    Query(query): Query<WsQuery>,
    ws: WebSocketUpgrade,
) -> Response {
    // Larger than the application limit so an oversized message can be
    // answered with `too_large` instead of a bare transport error.
    let transport_limit = state.config.max_message_bytes.saturating_mul(4).max(1024);
    ws.max_message_size(transport_limit)
        .max_frame_size(transport_limit)
        .on_upgrade(move |socket| run_socket(state, code, query.token, socket))
}

fn close_message(code: u16, reason: &'static str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.into(),
    }))
}

async fn send<S>(sink: &mut S, message: Message) -> bool
where
    S: Sink<Message> + Unpin,
{
    matches!(
        tokio::time::timeout(SEND_TIMEOUT, sink.send(message)).await,
        Ok(Ok(()))
    )
}

async fn refuse(
    socket: &mut WebSocket,
    error: Option<(&str, &str)>,
    code: u16,
    reason: &'static str,
) {
    if let Some((error_code, message)) = error {
        let frame = Message::Text(error_frame(error_code, message).into());
        let _ = tokio::time::timeout(SEND_TIMEOUT, socket.send(frame)).await;
    }
    let _ = tokio::time::timeout(SEND_TIMEOUT, socket.send(close_message(code, reason))).await;
}

async fn run_socket(
    state: Arc<AppState>,
    code: String,
    token: Option<String>,
    mut socket: WebSocket,
) {
    let Some(_slot) = state.acquire_connection() else {
        refuse(
            &mut socket,
            Some((
                "server_full",
                "the server has as many connections as it allows",
            )),
            4503,
            "server full",
        )
        .await;
        return;
    };

    let cfg = state.config.clone();
    let (tx, mut rx) = mpsc::channel(cfg.outbox_capacity.max(8));
    let conn_id = state.next_conn_id();
    let conn = Conn { id: conn_id, tx };
    let attached = match (token.filter(|t| !t.is_empty()), state.accounts().cloned()) {
        // No room token and sign-in on: the first frame must be
        // `{"type":"Hello","token":"<access token>"}`, within five seconds.
        (None, Some(accounts)) => {
            let mut hello = game_accounts::auth::HelloAuth::new(Instant::now());
            let mut frame = None;
            let first = async {
                loop {
                    match socket.recv().await {
                        Some(Ok(Message::Text(text))) => {
                            frame = Some(text.to_string());
                            return frame.clone();
                        }
                        Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                        _ => return None,
                    }
                }
            };
            let signed_in = hello
                .wait(
                    first,
                    accounts.client().verifier(),
                    game_accounts::client::unix_now(),
                )
                .await;
            match signed_in {
                Ok(player) => state.attach_account(&code, &player, conn),
                Err(error) if is_unchecked(&error) => {
                    // Asking the client, unlike its verifier, has it fetch a missing key.
                    let hello = frame.and_then(|f| serde_json::from_str::<Value>(&f).ok());
                    if let Some(token) = hello.as_ref().and_then(|h| h["token"].as_str()) {
                        let _ = accounts.client().verify(token);
                    }
                    refuse(
                        &mut socket,
                        Some(UNAVAILABLE),
                        1013,
                        "accounts is reconnecting",
                    )
                    .await;
                    return;
                }
                Err(error) => {
                    tracing::debug!(room = %code, %error, "socket sign-in failed");
                    refuse(
                        &mut socket,
                        Some(("sign_in_required", "sign in to play online")),
                        game_accounts::auth::REVOKED_CLOSE_CODE,
                        "sign in required",
                    )
                    .await;
                    return;
                }
            }
        }
        (token, _) => state.attach(&code, token.as_deref().unwrap_or(""), conn),
    };
    let who = match attached {
        Ok(who) => who,
        Err(AttachFailure::NotFound) => {
            refuse(
                &mut socket,
                Some(("room_not_found", "there is no room with that code")),
                4404,
                "no such room",
            )
            .await;
            return;
        }
        Err(AttachFailure::BadToken) => {
            refuse(
                &mut socket,
                Some(("bad_token", "that token does not belong to this room")),
                4401,
                "bad token",
            )
            .await;
            return;
        }
        Err(AttachFailure::Unrecoverable) => {
            refuse(
                &mut socket,
                Some(("game_unrecoverable", crate::state::UNRECOVERABLE_MESSAGE)),
                4410,
                "game unrecoverable",
            )
            .await;
            return;
        }
        Err(AttachFailure::ShuttingDown) if state.has_store() => {
            refuse(
                &mut socket,
                Some(("server_updating", crate::state::UPDATING_MESSAGE)),
                1012,
                "server updating",
            )
            .await;
            return;
        }
        Err(AttachFailure::ShuttingDown) => {
            refuse(&mut socket, None, 1001, "server shutting down").await;
            return;
        }
    };
    tracing::debug!(room = %code, ?who, conn = conn_id, "socket attached");

    let (mut sink, mut stream) = socket.split();
    let mut limiter = RateLimiter::new(cfg.rate_burst, cfg.rate_per_sec, Instant::now());
    let mut ping_timer = tokio::time::interval(cfg.ping_interval.max(Duration::from_millis(1)));
    ping_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping_timer.tick().await;
    let mut last_seen = tokio::time::Instant::now();
    let mut violations = 0u32;
    let mut bad_messages = 0u32;

    loop {
        tokio::select! {
            outgoing = rx.recv() => match outgoing {
                Some(Outgoing::Text(text)) => {
                    if !send(&mut sink, Message::Text((&*text).into())).await {
                        break;
                    }
                }
                Some(Outgoing::Close { code, reason }) => {
                    send(&mut sink, close_message(code, reason)).await;
                    break;
                }
                None => {
                    send(&mut sink, close_message(1013, "could not keep up")).await;
                    break;
                }
            },
            incoming = stream.next() => {
                let Some(Ok(message)) = incoming else { break };
                last_seen = tokio::time::Instant::now();
                match message {
                    Message::Text(text) => {
                        if text.len() > cfg.max_message_bytes {
                            let frame = error_frame("too_large", "that message is too large");
                            send(&mut sink, Message::Text(frame.into())).await;
                            send(&mut sink, close_message(1009, "message too large")).await;
                            break;
                        }
                        if !limiter.allow(Instant::now()) {
                            violations += 1;
                            if violations >= MAX_RATE_VIOLATIONS {
                                send(&mut sink, close_message(1008, "too many messages")).await;
                                break;
                            }
                            let frame = error_frame("rate_limited", "slow down: too many messages");
                            if !send(&mut sink, Message::Text(frame.into())).await {
                                break;
                            }
                            continue;
                        }
                        violations = 0;
                        match serde_json::from_str::<ClientMessage>(&text) {
                            Err(_) => {
                                bad_messages += 1;
                                if bad_messages >= MAX_BAD_MESSAGES {
                                    send(&mut sink, close_message(4400, "malformed messages")).await;
                                    break;
                                }
                                let frame = error_frame(
                                    "bad_message",
                                    "that message is not a valid Field Tactics message",
                                );
                                if !send(&mut sink, Message::Text(frame.into())).await {
                                    break;
                                }
                            }
                            Ok(ClientMessage::Ping) => {
                                let frame = ServerMessage::Pong.to_json();
                                if !send(&mut sink, Message::Text(frame.into())).await {
                                    break;
                                }
                            }
                            Ok(message) => {
                                if let Err(error) = state.handle(&code, who, message) {
                                    let frame = match error.retry_after_ms {
                                        Some(retry_after_ms) => {
                                            let action = serde_json::from_str::<serde_json::Value>(&text).ok();
                                            ServerMessage::Paused { retry_after_ms, action: action.as_ref() }.to_json()
                                        }
                                        None => error_frame(&error.code, &error.message),
                                    };
                                    if !send(&mut sink, Message::Text(frame.into())).await {
                                        break;
                                    }
                                }
                            }
                        }
                    }
                    Message::Binary(_) => {
                        let frame = error_frame("bad_message", "binary frames are not supported");
                        send(&mut sink, Message::Text(frame.into())).await;
                        send(&mut sink, close_message(1003, "text frames only")).await;
                        break;
                    }
                    Message::Ping(_) | Message::Pong(_) => {}
                    Message::Close(_) => break,
                }
            }
            _ = ping_timer.tick() => {
                if !send(&mut sink, Message::Ping(Vec::new().into())).await {
                    break;
                }
            }
            _ = tokio::time::sleep_until(last_seen + cfg.idle_timeout) => {
                send(&mut sink, close_message(4408, "idle timeout")).await;
                break;
            }
        }
    }

    state.detach(&code, who, conn_id);
    tracing::debug!(room = %code, ?who, conn = conn_id, "socket closed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bucket_allows_a_burst_then_refills() {
        let start = Instant::now();
        let mut limiter = RateLimiter::new(3, 2, start);
        assert!(limiter.allow(start));
        assert!(limiter.allow(start));
        assert!(limiter.allow(start));
        assert!(!limiter.allow(start));
        // Half a second at 2 per second is one token.
        let later = start + Duration::from_millis(500);
        assert!(limiter.allow(later));
        assert!(!limiter.allow(later));
    }

    #[test]
    fn bucket_never_exceeds_its_burst() {
        let start = Instant::now();
        let mut limiter = RateLimiter::new(2, 10, start);
        let later = start + Duration::from_secs(60);
        assert!(limiter.allow(later));
        assert!(limiter.allow(later));
        assert!(!limiter.allow(later));
    }

    #[test]
    fn zero_burst_still_allows_one_message() {
        let start = Instant::now();
        let mut limiter = RateLimiter::new(0, 0, start);
        assert!(limiter.allow(start));
        assert!(!limiter.allow(start));
    }
}
