//! The wire types. docs/PROTOCOL.md is the authoritative description.

use field_tactics_core::{
    GameRecord, GameResult, MoveReport, PerPlayer, PieceKind, Player, PlayerView, RuleSet,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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
    pub rules: RuleSet,
    pub timer_seconds: Option<u32>,
    pub rematch: PerPlayer<bool>,
    pub games: u32,
    pub abandon: Option<AbandonInfo>,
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
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Deadline {
    pub player: Player,
    pub remaining_ms: u64,
}

/// Frames sent to a connection. Borrowed so a view is serialized straight from
/// the core's redacted `PlayerView` with no extra copy that could drift.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ServerMessage<'a> {
    Welcome {
        role: Role,
        room: &'a RoomSummary,
        view: &'a PlayerView,
        deadline: Option<Deadline>,
        #[serde(skip_serializing_if = "Option::is_none")]
        record: Option<&'a GameRecord>,
    },
    Room {
        room: &'a RoomSummary,
    },
    View {
        game: u32,
        view: &'a PlayerView,
        report: Option<&'a MoveReport>,
        deadline: Option<Deadline>,
    },
    GameOver {
        game: u32,
        view: &'a PlayerView,
        record: &'a GameRecord,
        result: &'a GameResult,
    },
    Error {
        code: &'a str,
        message: &'a str,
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
        #[serde(default)]
        kind: Option<PieceKind>,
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

#[derive(Debug, Deserialize)]
pub struct CreateRoomRequest {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub seat: Option<String>,
    #[serde(default)]
    pub rules: Option<Value>,
    #[serde(default)]
    pub timer_seconds: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct NameRequest {
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Serialize)]
pub struct CreateRoomResponse {
    pub code: String,
    pub token: String,
    pub seat: Player,
    pub room: RoomSummary,
}

#[derive(Debug, Serialize)]
pub struct JoinResponse {
    pub token: String,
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
                kind: Some(PieceKind::Mine),
                row: Some(5),
                col: Some(1)
            }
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
            r#"{"type":"setup","action":"place","kind":"dragon","row":5,"col":1}"#,
        ] {
            assert!(
                serde_json::from_str::<ClientMessage>(text).is_err(),
                "{text}"
            );
        }
    }

    #[test]
    fn server_frames_are_tagged() {
        assert_eq!(ServerMessage::Pong.to_json(), r#"{"type":"pong"}"#);
        let frame: Value = serde_json::from_str(&error_frame("x", "y")).unwrap();
        assert_eq!(frame["type"], "error");
        assert_eq!(frame["code"], "x");
    }
}
