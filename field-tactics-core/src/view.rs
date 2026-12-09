//! What one player (or a spectator) is allowed to see.

use serde::{Deserialize, Serialize};

use crate::board::vertical_step;
use crate::game::{Game, GameResult, MoveReport, Phase, Piece, RuleSet};
use crate::types::{Move, PerPlayer, PieceKind, Player, Pos};
use crate::variant::Variant;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceView {
    pub id: u8,
    pub owner: Player,
    /// `None` while the piece is hidden from this viewer. Identities stay
    /// hidden until the game is over, so only a player's own pieces show.
    pub kind: Option<PieceKind>,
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

/// The viewer's own Flag. It fights as the piece directly behind it, so the
/// strength chart's Flag column depends on this (and changes as pieces move).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct YourFlag {
    pub pos: Pos,
    /// The piece directly behind the Flag; `None` means the Flag loses any fight.
    pub behind: Option<PieceKind>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlayerView {
    #[serde(default)]
    pub variant: Variant,
    /// `None` for a spectator.
    pub viewer: Option<Player>,
    pub phase: Phase,
    pub rules: RuleSet,
    pub turn: Option<Player>,
    pub first: Option<Player>,
    pub ply: u32,
    pub idle_plies: u32,
    pub pieces: Vec<BoardPiece>,
    /// Pieces each side has lost, face-up for everyone (the DS turns a captured
    /// piece over in the bank). With `captured_enemy_visible` off, the enemy's
    /// stay hidden until the game ends.
    pub captured: PerPlayer<Vec<PieceView>>,
    /// Empty unless it is the viewer's turn.
    pub legal_moves: Vec<Move>,
    pub last_move: Option<MoveReport>,
    /// The move before `last_move`. A player's own move is `last_move` for
    /// the opponent only, so this is how they learn how their fight ended.
    pub prior_move: Option<MoveReport>,
    /// Absent for spectators and once the Flag is lost.
    pub your_flag: Option<YourFlag>,
    pub result: Option<GameResult>,
    pub setup: Option<SetupView>,
}

impl Game {
    /// Rebuilds a game in progress from what a viewer knows, filling in each
    /// hidden board piece with `guess`. Search bots use it to try out possible
    /// worlds. The result cannot be replayed from its record. Captured pieces
    /// whose type is hidden get a stand-in type, since the capture bank does
    /// not affect play.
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
            });
        }
        for player in Player::BOTH {
            for lost in &view.captured[player] {
                game.captured[player].push(Piece {
                    id: lost.id,
                    owner: lost.owner,
                    kind: lost.kind.unwrap_or(PieceKind::SecondLieutenant),
                });
            }
        }
        game.phase = Phase::Play;
        game.turn = view.turn?;
        game.first = view.first;
        game.ply = view.ply;
        game.idle_plies = view.idle_plies;
        game.last_move = view.last_move;
        game.prior_move = view.prior_move;
        Some(game)
    }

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

    fn your_flag(&self, viewer: Player) -> Option<YourFlag> {
        let behind_of = |pos: Pos| vertical_step(pos.col(), pos.row(), -viewer.forward());
        if self.phase == Phase::Setup {
            let side = &self.setup[viewer];
            let (pos, _) = side.placed.iter().find(|(_, k)| *k == PieceKind::Flag)?;
            let behind = behind_of(*pos).and_then(|cell| {
                side.placed
                    .iter()
                    .find(|(p, _)| *p == cell)
                    .map(|(_, kind)| *kind)
            });
            return Some(YourFlag { pos: *pos, behind });
        }
        let (pos, _) = self
            .pieces(viewer)
            .find(|(_, piece)| piece.kind == PieceKind::Flag)?;
        let behind = self.piece_behind(pos, viewer).map(|piece| piece.kind);
        Some(YourFlag { pos, behind })
    }

    fn build_view(&self, viewer: Option<Player>, reveal_all: bool) -> PlayerView {
        let over = self.phase == Phase::Over || reveal_all;
        let piece_view = |piece: &crate::game::Piece, show: bool| PieceView {
            id: piece.id,
            owner: piece.owner,
            kind: (over || show || viewer == Some(piece.owner)).then_some(piece.kind),
        };

        let pieces = self
            .occupied()
            .map(|(pos, piece)| BoardPiece {
                pos,
                piece: piece_view(piece, false),
            })
            .collect();
        let show_captured = self.rules.captured_enemy_visible;
        let bank = |player: Player| {
            self.captured[player]
                .iter()
                .map(|p| piece_view(p, show_captured))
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
            variant: Variant::FieldTactics,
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
            prior_move: self.prior_move,
            your_flag: viewer.and_then(|player| self.your_flag(player)),
            result: self.result,
            setup,
        }
    }
}
