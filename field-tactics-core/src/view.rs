//! What one player (or a spectator) is allowed to see.

use serde::{Deserialize, Serialize};

use crate::game::{Game, GameResult, MoveReport, Phase, Piece, RuleSet};
use crate::types::{Move, PerPlayer, PieceKind, Player, Pos};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceView {
    pub id: u8,
    pub owner: Player,
    /// `None` while the piece is hidden from this viewer.
    pub kind: Option<PieceKind>,
    pub revealed: bool,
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
    pub kind: PieceKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PoolEntry {
    pub kind: PieceKind,
    pub remaining: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourSetup {
    pub placements: Vec<Placement>,
    pub pool: Vec<PoolEntry>,
    /// Cells where a Mine or Flag may not be placed.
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
    /// `None` for a spectator.
    pub viewer: Option<Player>,
    pub phase: Phase,
    pub rules: RuleSet,
    pub turn: Option<Player>,
    pub first: Option<Player>,
    pub ply: u32,
    pub idle_plies: u32,
    pub pieces: Vec<BoardPiece>,
    /// Pieces each side has lost, always face-up.
    pub captured: PerPlayer<Vec<PieceView>>,
    /// Empty unless it is the viewer's turn.
    pub legal_moves: Vec<Move>,
    pub last_move: Option<MoveReport>,
    pub result: Option<GameResult>,
    pub setup: Option<SetupView>,
}

impl Game {
    /// Rebuilds a game in progress from what a viewer knows, filling in each
    /// hidden piece with `guess`. Search bots use it to try out possible
    /// worlds. The result cannot be replayed from its record.
    pub fn from_view(
        view: &PlayerView,
        guess: impl Fn(&PieceView) -> Option<PieceKind>,
        seed: u64,
    ) -> Option<Game> {
        if view.phase != Phase::Play {
            return None;
        }
        let mut game = Game::new(view.rules, seed);
        for entry in &view.pieces {
            let kind = entry.piece.kind.or_else(|| guess(&entry.piece))?;
            game.board[entry.pos.slot()] = Some(Piece {
                id: entry.piece.id,
                owner: entry.piece.owner,
                kind,
                revealed: entry.piece.revealed,
            });
        }
        for player in Player::BOTH {
            for lost in &view.captured[player] {
                game.captured[player].push(Piece {
                    id: lost.id,
                    owner: lost.owner,
                    kind: lost.kind?,
                    revealed: true,
                });
            }
        }
        game.phase = Phase::Play;
        game.turn = view.turn?;
        game.first = view.first;
        game.ply = view.ply;
        game.idle_plies = view.idle_plies;
        game.last_move = view.last_move;
        Some(game)
    }

    /// The game as `viewer` may see it. Enemy piece types stay hidden until a
    /// fight reveals them or the game is over.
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
        let piece_view = |piece: &crate::game::Piece, always_show: bool| PieceView {
            id: piece.id,
            owner: piece.owner,
            kind: (always_show || over || piece.revealed || viewer == Some(piece.owner))
                .then_some(piece.kind),
            revealed: piece.revealed,
        };

        let pieces = self
            .occupied()
            .map(|(pos, piece)| BoardPiece {
                pos,
                piece: piece_view(piece, false),
            })
            .collect();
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
                    no_immovables: self.restricted_cells(player),
                }
            }),
        });

        let my_turn = self.phase == Phase::Play && viewer == Some(self.turn);
        PlayerView {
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
            last_move: self.last_move,
            result: self.result,
            setup,
        }
    }
}
