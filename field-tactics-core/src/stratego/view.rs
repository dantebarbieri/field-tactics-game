//! What one Stratego player (or a spectator) is allowed to see.

use serde::{Deserialize, Serialize};

use super::game::{Game, MoveReport, Piece, RuleSet};
use super::{Kind, Move, Pos};
use crate::game::{GameResult, Phase};
use crate::types::{PerPlayer, Player};
use crate::variant::Variant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceView {
    pub id: u8,
    pub owner: Player,
    /// `None` while the piece is hidden from this viewer: every enemy piece
    /// until the game is over. A fight shows both ranks through the move
    /// report instead, and the piece goes back to being unknown.
    pub kind: Option<Kind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardPiece {
    pub pos: Pos,
    #[serde(flatten)]
    pub piece: PieceView,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub pos: Pos,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolEntry {
    pub kind: Kind,
    pub remaining: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourSetup {
    pub placements: Vec<Placement>,
    pub pool: Vec<PoolEntry>,
    /// Always empty here: every piece may go on any square of your four rows.
    /// Kept so setup screens read the same in both modes.
    pub no_immovables: Vec<Pos>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetupView {
    pub ready: PerPlayer<bool>,
    pub placed: PerPlayer<u8>,
    /// Only present for a player, never for a spectator.
    pub yours: Option<YourSetup>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    #[serde(default = "stratego")]
    pub variant: Variant,
    /// `None` for a spectator.
    pub viewer: Option<Player>,
    pub phase: Phase,
    pub rules: RuleSet,
    pub turn: Option<Player>,
    /// Red, always `south`, once play starts.
    pub first: Option<Player>,
    pub ply: u32,
    pub idle_plies: u32,
    pub pieces: Vec<BoardPiece>,
    /// Pieces each side has lost, face-up for everyone.
    pub captured: PerPlayer<Vec<PieceView>>,
    /// Empty unless it is the viewer's turn.
    pub legal_moves: Vec<Move>,
    /// Moves barred only by the three-in-a-row rule. Empty unless it is the
    /// viewer's turn.
    pub repeat_banned: Vec<Move>,
    pub last_move: Option<MoveReport>,
    /// The move before `last_move`, so a player also sees how their own fight ended.
    pub prior_move: Option<MoveReport>,
    pub result: Option<GameResult>,
    pub setup: Option<SetupView>,
}

fn stratego() -> Variant {
    Variant::Stratego
}

impl Game {
    /// The game as `viewer` may see it. Enemy piece types stay hidden until
    /// the game is over.
    pub fn view(&self, viewer: Option<Player>) -> PlayerView {
        self.build_view(viewer, false)
    }

    /// A spectator's view with every piece type shown, for replays and
    /// post-game review. Never send this to a player mid-game.
    pub fn view_revealed(&self) -> PlayerView {
        self.build_view(None, true)
    }

    fn build_view(&self, viewer: Option<Player>, reveal_all: bool) -> PlayerView {
        let over = self.phase == Phase::Over || reveal_all;
        let piece_view = |piece: &Piece, public: bool| PieceView {
            id: piece.id,
            owner: piece.owner,
            kind: (over || public || viewer == Some(piece.owner)).then_some(piece.kind),
        };

        let pieces = self
            .occupied()
            .map(|(pos, piece)| BoardPiece {
                pos,
                piece: piece_view(piece, false),
            })
            .collect();
        // A captured piece is turned face-up in the bank.
        let bank = |player: Player| {
            self.captured[player]
                .iter()
                .map(|p| piece_view(p, true))
                .collect()
        };

        let setup = (self.phase == Phase::Setup).then(|| SetupView {
            ready: PerPlayer {
                south: self.setup[Player::South].ready,
                north: self.setup[Player::North].ready,
            },
            placed: PerPlayer {
                south: self.setup[Player::South].placed.len() as u8,
                north: self.setup[Player::North].placed.len() as u8,
            },
            yours: viewer.map(|player| {
                let side = &self.setup[player];
                YourSetup {
                    placements: side
                        .placed
                        .iter()
                        .map(|&(pos, kind)| Placement { pos, kind })
                        .collect(),
                    pool: side
                        .pool()
                        .into_iter()
                        .map(|(kind, remaining)| PoolEntry { kind, remaining })
                        .collect(),
                    no_immovables: Vec::new(),
                }
            }),
        });

        let my_turn = self.phase == Phase::Play && viewer == Some(self.turn);
        PlayerView {
            variant: Variant::Stratego,
            viewer,
            phase: self.phase,
            rules: self.rules,
            turn: (self.phase == Phase::Play).then_some(self.turn),
            first: self.first,
            ply: self.ply,
            idle_plies: self.idle_plies,
            pieces,
            captured: PerPlayer {
                south: bank(Player::South),
                north: bank(Player::North),
            },
            legal_moves: if my_turn {
                self.legal_moves(self.turn)
            } else {
                Vec::new()
            },
            repeat_banned: if my_turn {
                self.repeat_banned(self.turn)
            } else {
                Vec::new()
            },
            last_move: self.last_move.clone(),
            prior_move: self.prior_move.clone(),
            result: self.result,
            setup,
        }
    }
}
