//! The wire types. docs/PROTOCOL.md is the authoritative description.

use field_tactics_core::{
    AnyRecord, AnyReport, AnyRules, AnyView, Difficulty, GameResult, PerPlayer, Player, Variant,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    South,
    North,
    Spectator,
}

impl From<Player> for Role {
    fn from(player: Player) -> Role {
        match player {
            Player::South => Role::South,
            Player::North => Role::North,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RoomPhase {
    Waiting,
    Setup,
    Play,
    Over,
}

#[derive(Debug, Clone, Serialize)]
pub struct AbandonInfo {
    pub player: Player,
    pub remaining_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RoomSummary {
    pub code: String,
    pub phase: RoomPhase,
    pub names: PerPlayer<Option<String>>,
    pub connected: PerPlayer<bool>,
    pub spectators: usize,
    /// Which game the room plays. Fixed for the room's lifetime.
    pub variant: Variant,
    /// The rules of that game, as the core serializes them (no tag; see `variant`).
    pub rules: AnyRules,
    pub timer_seconds: Option<u32>,
    pub rematch: PerPlayer<bool>,
    pub games: u32,
    pub abandon: Option<AbandonInfo>,
    /// Seats the server plays, and how strongly. Absent when there are none.
    #[serde(skip_serializing_if = "no_bots")]
    pub bots: PerPlayer<Option<Difficulty>>,
    /// The room shows each player the types a hidden piece could still be
    /// (beginner hints). Chosen when the room is made; such games are never
    /// rated. Absent when off.
    #[serde(skip_serializing_if = "is_false")]
    pub hints: bool,
}

fn is_false(on: &bool) -> bool {
    !*on
}

fn no_bots(bots: &PerPlayer<Option<Difficulty>>) -> bool {
    bots.south.is_none() && bots.north.is_none()
}

/// What decides whether a `room` frame is worth sending: everything in the
/// summary except the ever-shrinking countdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoomKey {
    phase: RoomPhase,
    names: PerPlayer<Option<String>>,
    connected: PerPlayer<bool>,
    spectators: usize,
    rematch: PerPlayer<bool>,
    games: u32,
    abandon: Option<Player>,
    bots: PerPlayer<Option<Difficulty>>,
}

impl RoomSummary {
    pub fn key(&self) -> RoomKey {
        RoomKey {
            phase: self.phase,
            names: self.names.clone(),
            connected: self.connected,
            spectators: self.spectators,
            rematch: self.rematch,
            games: self.games,
            abandon: self.abandon.as_ref().map(|a| a.player),
            bots: self.bots,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Deadline {
    pub player: Player,
    pub remaining_ms: u64,
}

/// Frames sent to a connection. Borrowed so a view is serialized straight from
/// the core's redacted `AnyView` with no extra copy that could drift.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage<'a> {
    Welcome {
        role: Role,
        room: &'a RoomSummary,
        view: &'a AnyView,
        /// The public report of every move of the current game so far, oldest
        /// first, so a client that (re)connects can show the move log.
        history: &'a [AnyReport],
        deadline: Option<Deadline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        record: Option<&'a AnyRecord>,
        /// The finished game's replay id (`GET /api/replays/{local_ref}`), when
        /// the server keeps replays.
        #[serde(skip_serializing_if = "Option::is_none")]
        local_ref: Option<&'a str>,
    },
    Room {
        room: &'a RoomSummary,
    },
    View {
        game: u32,
        view: &'a AnyView,
        report: Option<&'a AnyReport>,
        deadline: Option<Deadline>,
    },
    GameOver {
        game: u32,
        view: &'a AnyView,
        record: &'a AnyRecord,
        result: &'a GameResult,
        #[serde(skip_serializing_if = "Option::is_none")]
        local_ref: Option<&'a str>,
    },
    Error {
        code: &'a str,
        message: &'a str,
    },
    /// The server is quiesced for an update. Sent to everyone when it starts,
    /// on connecting while it lasts, and in place of handling any action; the
    /// refused action is echoed so the client can resend it after
    /// `retry_after_ms`.
    Paused {
        retry_after_ms: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        action: Option<&'a Value>,
    },
    Pong,
}

impl ServerMessage<'_> {
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            r#"{"type":"error","code":"internal","message":"could not encode a frame"}"#.to_string()
        })
    }
}

pub fn error_frame(code: &str, message: &str) -> String {
    ServerMessage::Error { code, message }.to_json()
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SetupAction {
    Place,
    Remove,
    Clear,
    RandomFill,
    Ready,
    Unready,
}

/// A cell as the client writes it. Wider integers than the board needs, so an
/// off-board number is a `bad_input` rather than a malformed message.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct RawCell {
    pub row: i64,
    pub col: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ClientMessage {
    Ping,
    Setup {
        action: SetupAction,
        /// A piece type's wire name (`mine`, `st_marshal`, ...). The room's
        /// variant decides whether the name exists.
        #[serde(default)]
        kind: Option<String>,
        #[serde(default)]
        row: Option<i64>,
        #[serde(default)]
        col: Option<i64>,
    },
    Move {
        from: RawCell,
        to: RawCell,
    },
    Resign,
    Rematch {
        #[serde(default)]
        vote: Option<bool>,
    },
}

#[derive(Debug, Default, Deserialize)]
pub struct CreateRoomRequest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub seat: Option<String>,
    /// `field_tactics` (default) or `stratego`.
    #[serde(default)]
    pub variant: Option<String>,
    #[serde(default)]
    pub rules: Option<Value>,
    #[serde(default)]
    pub timer_seconds: Option<u32>,
    /// Play the server's bot instead of waiting for a second player:
    /// `recruit`, `sergeant`, `commander` or `general`. The bot takes the
    /// seat the creator did not.
    #[serde(default)]
    pub bot: Option<String>,
    /// Always refused (`bad_rated`): private rooms and games against bots
    /// are never rated. Rated games come only from the accounts queue.
    #[serde(default)]
    pub rated: bool,
    /// Show beginner hints (the types each hidden piece could still be) to
    /// both players. Fixed for the room's lifetime; the room is never rated.
    #[serde(default)]
    pub hints: bool,
    /// The party link the room is made for. Never read from the request.
    #[serde(skip)]
    pub party: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
pub struct NameRequest {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct PartyRequest {
    #[serde(default)]
    pub player_name: String,
    /// Which game to play, if this call creates the room; ignored otherwise.
    #[serde(default)]
    pub variant: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CreateRoomResponse {
    pub code: String,
    /// Absent for a signed-in player, who signs in on the socket instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub seat: Player,
    pub room: RoomSummary,
}

#[derive(Debug, Serialize)]
pub struct JoinResponse {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub seat: Player,
    pub room: RoomSummary,
}

#[derive(Debug, Serialize)]
pub struct PartyResponse {
    #[serde(flatten)]
    pub joined: JoinResponse,
    pub room_code: String,
    /// Whether this call made the room.
    pub created: bool,
}

/// A room the signed-in player holds a seat in.
#[derive(Debug, Serialize)]
pub struct MyRoom {
    pub seat: Player,
    pub room: RoomSummary,
}

#[derive(Debug, Serialize)]
pub struct SpectateResponse {
    pub token: String,
    pub room: RoomSummary,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_messages_parse() {
        let m: ClientMessage = serde_json::from_str(r#"{"type":"ping"}"#).unwrap();
        assert!(matches!(m, ClientMessage::Ping));
        let m: ClientMessage = serde_json::from_str(
            r#"{"type":"setup","action":"place","kind":"mine","row":5,"col":1}"#,
        )
        .unwrap();
        assert!(matches!(
            m,
            ClientMessage::Setup {
                action: SetupAction::Place,
                kind: Some(ref kind),
                row: Some(5),
                col: Some(1)
            } if kind == "mine"
        ));
        let m: ClientMessage = serde_json::from_str(
            r#"{"type":"move","from":{"row":5,"col":1},"to":{"row":4,"col":1},"extra":1}"#,
        )
        .unwrap();
        assert!(matches!(m, ClientMessage::Move { .. }));
        let m: ClientMessage = serde_json::from_str(r#"{"type":"rematch"}"#).unwrap();
        assert!(matches!(m, ClientMessage::Rematch { vote: None }));
    }

    #[test]
    fn bad_client_messages_are_rejected() {
        for text in [
            "not json",
            "[]",
            r#"{"type":"nope"}"#,
            r#"{"type":"setup","action":"explode"}"#,
            r#"{"type":"move","from":"a","to":{"row":1,"col":1}}"#,
            r#"{"type":"setup","action":"place","kind":7,"row":5,"col":1}"#,
        ] {
            assert!(
                serde_json::from_str::<ClientMessage>(text).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn a_kind_name_the_room_does_not_know_is_not_a_malformed_message() {
        let m: ClientMessage = serde_json::from_str(
            r#"{"type":"setup","action":"place","kind":"dragon","row":5,"col":1}"#,
        )
        .unwrap();
        assert!(matches!(
            m,
            ClientMessage::Setup { kind: Some(ref kind), .. } if kind == "dragon"
        ));
    }

    #[test]
    fn server_frames_are_tagged() {
        assert_eq!(ServerMessage::Pong.to_json(), r#"{"type":"pong"}"#);
        let frame: Value = serde_json::from_str(&error_frame("x", "y")).unwrap();
        assert_eq!(frame["type"], "error");
        assert_eq!(frame["code"], "x");
    }
}
