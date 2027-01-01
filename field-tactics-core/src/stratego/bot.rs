//! The Stratego computer opponent.
//!
//! A light heuristic player rather than a search. It remembers every enemy
//! piece it has seen shown or seen move, estimates an unknown piece from the
//! pieces still unaccounted for, and scores each legal move on expected
//! material, safety and progress. It plays from its own redacted view only,
//! reuses the four difficulty names of the Field Tactics bots, and shares none
//! of that mode's evaluator.

use super::game::{GameRecord, MoveReport};
use super::view::PlayerView;
use super::{Game, Kind, Move, Pos, SLOTS, resolve};
use crate::bot::Difficulty;
use crate::combat::Outcome;
use crate::game::{GameError, Phase};
use crate::rng::Rng;
use crate::types::Player;

const ID_SPACE: usize = 256;
const KINDS: usize = Kind::ALL.len();
const DIRECTIONS: [(i8, i8); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
/// How much worse losing a piece feels than winning one of the same worth.
const LOSS_WEIGHT: f32 = 1.2;
/// Chance an adjacent enemy that could win the fight actually attacks.
const ATTACK_WILLINGNESS: f32 = 0.6;

#[derive(Debug, Clone, Copy)]
struct Tier {
    blunder_per_mille: usize,
    noise: f32,
    caution: f32,
    probe: f32,
}

fn tier(difficulty: Difficulty) -> Tier {
    match difficulty {
        Difficulty::Recruit => Tier {
            blunder_per_mille: 1000,
            noise: 0.0,
            caution: 0.0,
            probe: 0.0,
        },
        Difficulty::Sergeant => Tier {
            blunder_per_mille: 350,
            noise: 4.0,
            caution: 0.4,
            probe: 0.0,
        },
        Difficulty::Commander => Tier {
            blunder_per_mille: 100,
            noise: 1.5,
            caution: 0.8,
            probe: 6.0,
        },
        Difficulty::General => Tier {
            blunder_per_mille: 0,
            noise: 0.5,
            caution: 1.0,
            probe: 9.0,
        },
    }
}

fn index(kind: Kind) -> usize {
    Kind::ALL.iter().position(|&k| k == kind).unwrap_or(0)
}

/// What a piece is worth to its owner.
fn value(kind: Kind) -> f32 {
    match kind {
        Kind::Marshal => 90.0,
        Kind::General => 70.0,
        Kind::Colonel => 50.0,
        Kind::Major => 35.0,
        Kind::Captain => 25.0,
        Kind::Lieutenant => 18.0,
        Kind::Sergeant => 14.0,
        Kind::Miner => 22.0,
        Kind::Scout => 8.0,
        Kind::Spy => 30.0,
        Kind::Bomb => 12.0,
        Kind::Flag => 300.0,
    }
}

type Dist = [f32; KINDS];

fn one_hot(kind: Kind) -> Dist {
    let mut dist = [0.0; KINDS];
    dist[index(kind)] = 1.0;
    dist
}

fn normalize(mut dist: Dist) -> Dist {
    let mut sum: f32 = dist.iter().sum();
    if sum <= 0.0 {
        // The book-keeping disagrees with itself; fall back to any movable piece.
        for kind in Kind::ALL {
            dist[index(kind)] = if kind.is_immobile() { 0.0 } else { 1.0 };
        }
        sum = dist.iter().sum();
    }
    for weight in &mut dist {
        *weight /= sum;
    }
    dist
}

#[derive(Debug, Clone, Copy)]
struct Cell {
    owner: Player,
    id: u8,
    kind: Option<Kind>,
}

struct Belief {
    moved: Dist,
    unmoved: Dist,
    unmoved_back: Dist,
}

#[derive(Debug, Clone)]
struct Memory {
    known: [Option<Kind>; ID_SPACE],
    moved: [bool; ID_SPACE],
}

impl Memory {
    fn new() -> Memory {
        Memory {
            known: [None; ID_SPACE],
            moved: [false; ID_SPACE],
        }
    }

    /// Folds in what the last two plies made public.
    fn observe(&mut self, view: &PlayerView, me: Player) {
        for report in [&view.prior_move, &view.last_move].into_iter().flatten() {
            self.learn(report, me);
        }
    }

    fn learn(&mut self, report: &MoveReport, me: Player) {
        for shown in &report.revealed {
            self.known[shown.id as usize] = Some(shown.kind);
        }
        if report.mover != me {
            self.moved[report.piece_id as usize] = true;
        }
    }

    /// Which kinds an unidentified enemy piece can still be, given the pieces
    /// already lost or identified. A piece that has moved is never a Bomb or Flag.
    fn belief(&self, view: &PlayerView, me: Player) -> Belief {
        let enemy = me.opponent();
        let mut left = [0.0f32; KINDS];
        for kind in Kind::ALL {
            left[index(kind)] = kind.roster_count() as f32;
        }
        for lost in &view.captured[enemy] {
            if let Some(kind) = lost.kind {
                left[index(kind)] -= 1.0;
            }
        }
        let mut unknown_moved = 0.0f32;
        for board_piece in &view.pieces {
            let piece = &board_piece.piece;
            if piece.owner != enemy {
                continue;
            }
            match self.known[piece.id as usize] {
                Some(kind) => left[index(kind)] -= 1.0,
                None if self.moved[piece.id as usize] => unknown_moved += 1.0,
                None => {}
            }
        }
        for weight in &mut left {
            *weight = weight.max(0.0);
        }
        let mobile_left: f32 = Kind::ALL
            .iter()
            .filter(|kind| !kind.is_immobile())
            .map(|&kind| left[index(kind)])
            .sum();
        // Every unidentified mover is among the pieces that have moved, so the
        // unmoved pool holds the rest of the movable pieces plus all Bombs and the Flag.
        let share = if mobile_left > 0.0 {
            ((mobile_left - unknown_moved) / mobile_left).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut moved = [0.0; KINDS];
        let mut unmoved = [0.0; KINDS];
        for kind in Kind::ALL {
            let i = index(kind);
            if kind.is_immobile() {
                unmoved[i] = left[i];
            } else {
                moved[i] = left[i];
                unmoved[i] = left[i] * share;
            }
        }
        let mut unmoved_back = unmoved;
        unmoved_back[index(Kind::Flag)] *= 3.0;
        unmoved_back[index(Kind::Bomb)] *= 1.5;
        Belief {
            moved: normalize(moved),
            unmoved: normalize(unmoved),
            unmoved_back: normalize(unmoved_back),
        }
    }
}

/// Everything a move is scored against, built once per turn.
struct Context<'a> {
    me: Player,
    grid: [Option<Cell>; SLOTS],
    belief: Belief,
    memory: &'a Memory,
    tier: Tier,
}

impl Context<'_> {
    fn guess(&self, cell: Cell, pos: Pos) -> Dist {
        if let Some(kind) = cell.kind.or(self.memory.known[cell.id as usize]) {
            return one_hot(kind);
        }
        if self.memory.moved[cell.id as usize] {
            return self.belief.moved;
        }
        let depth = match cell.owner {
            Player::South => 9 - pos.row(),
            Player::North => pos.row(),
        };
        if depth <= 1 {
            self.belief.unmoved_back
        } else {
            self.belief.unmoved
        }
    }

    fn enemies_near(&self, pos: Pos) -> impl Iterator<Item = (Pos, Cell)> + '_ {
        DIRECTIONS.iter().filter_map(move |&(d_row, d_col)| {
            let next = pos.step(d_row, d_col)?;
            let cell = self.grid[next.slot()]?;
            (cell.owner != self.me).then_some((next, cell))
        })
    }

    /// Chance that an adjacent enemy takes `mine` standing on `pos`.
    fn risk(&self, pos: Pos, mine: Kind) -> f32 {
        let mut safe = 1.0f32;
        for (next, cell) in self.enemies_near(pos) {
            let dist = self.guess(cell, next);
            let beats: f32 = Kind::ALL
                .iter()
                .filter(|kind| !kind.is_immobile())
                .filter(|&&kind| resolve(kind, mine) == Outcome::AttackerWins)
                .map(|&kind| dist[index(kind)])
                .sum();
            safe *= 1.0 - beats * ATTACK_WILLINGNESS;
        }
        1.0 - safe
    }

    /// Expected material from `mine` attacking something distributed as `dist`.
    fn attack_value(mine: Kind, dist: &Dist) -> f32 {
        Kind::ALL
            .iter()
            .map(|&kind| {
                let weight = dist[index(kind)];
                if weight <= 0.0 {
                    return 0.0;
                }
                weight
                    * match resolve(mine, kind) {
                        Outcome::AttackerWins => value(kind),
                        Outcome::DefenderWins => -LOSS_WEIGHT * value(mine),
                        Outcome::BothRemoved => value(kind) - value(mine),
                    }
            })
            .sum()
    }

    fn score(&self, mv: Move) -> f32 {
        let Some(cell) = self.grid[mv.from.slot()] else {
            return f32::NEG_INFINITY;
        };
        let Some(mine) = cell.kind else {
            return f32::NEG_INFINITY;
        };
        let tier = self.tier;
        if let Some(target) = self.grid[mv.to.slot()] {
            let dist = self.guess(target, mv.to);
            let mut score = Self::attack_value(mine, &dist);
            let identified =
                target.kind.is_some() || self.memory.known[target.id as usize].is_some();
            if !identified {
                // Finding out what a piece is has value of its own, most for a Scout.
                let share = if mine == Kind::Scout { 1.5 } else { 0.25 };
                score += tier.probe * share;
            }
            return score;
        }

        let forward = self.me.forward() as i16;
        let rows = (mv.to.row() as i16 - mv.from.row() as i16) * forward;
        let mut score = if rows > 0 {
            0.7 * rows.min(3) as f32
        } else {
            -0.4 * rows.unsigned_abs().min(3) as f32
        };
        if mine == Kind::Scout && moved_far(mv) {
            // A long move shows the Scout to everyone.
            score -= 3.0 * tier.caution;
        }
        score += tier.caution * value(mine) * (self.risk(mv.from, mine) - self.risk(mv.to, mine));
        score + self.pursuit(mine, mv)
    }

    /// Reward for closing on, or standing next to, an enemy this piece is
    /// known to beat.
    fn pursuit(&self, mine: Kind, mv: Move) -> f32 {
        let mut best = 0.0f32;
        for slot in 0..SLOTS {
            let Some(cell) = self.grid[slot] else {
                continue;
            };
            if cell.owner == self.me {
                continue;
            }
            let Some(kind) = cell.kind.or(self.memory.known[cell.id as usize]) else {
                continue;
            };
            if resolve(mine, kind) != Outcome::AttackerWins
                || kind.is_immobile() && mine != Kind::Miner
            {
                continue;
            }
            let Some(there) = Pos::from_slot(slot) else {
                continue;
            };
            let before = mv.from.row().abs_diff(there.row()) + mv.from.col().abs_diff(there.col());
            let after = mv.to.row().abs_diff(there.row()) + mv.to.col().abs_diff(there.col());
            if after < before && before <= 8 {
                best = best.max(value(kind) / 25.0 * (before - after) as f32);
            }
        }
        best
    }
}

fn moved_far(mv: Move) -> bool {
    mv.from.row().abs_diff(mv.to.row()) + mv.from.col().abs_diff(mv.to.col()) > 1
}

/// Like the Field Tactics bot, a decision is a pure function of the seed, the
/// ply, the seat and the views shown at its own turns (see `crate::bot::Bot`).
#[derive(Debug, Clone)]
pub struct Bot {
    difficulty: Difficulty,
    me: Player,
    seed: u64,
    memory: Memory,
}

impl Bot {
    pub fn new(difficulty: Difficulty, me: Player, seed: u64) -> Bot {
        Bot {
            difficulty,
            me,
            seed,
            memory: Memory::new(),
        }
    }

    /// The bot as it would be after the first `actions` actions of `record`,
    /// its memory rebuilt from the views it would have decided on.
    pub fn resume(
        difficulty: Difficulty,
        me: Player,
        seed: u64,
        record: &GameRecord,
        actions: usize,
    ) -> Result<Bot, GameError> {
        let mut bot = Bot::new(difficulty, me, seed);
        let mut game = Game::from_layouts(record.rules, record.first, record.layouts.clone())?;
        for action in record.actions.iter().take(actions) {
            if game.phase() == Phase::Play && game.turn() == me {
                bot.memory.observe(&game.view(Some(me)), me);
            }
            game.apply(*action)?;
        }
        Ok(bot)
    }

    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    pub fn player(&self) -> Player {
        self.me
    }

    /// Fills in and locks this side's setup; bots place their army at random.
    pub fn set_up(&self, game: &mut Game) -> Result<(), GameError> {
        if game.phase() != Phase::Setup {
            return Err(GameError::WrongPhase);
        }
        game.setup_random_fill(self.me)?;
        game.setup_ready(self.me)
    }

    /// The move this bot would make from `view`, or `None` when it is not its
    /// turn. Each view on its turn shows the last two plies, so it sees every
    /// reveal without watching the other side's turns.
    pub fn choose_move(&mut self, view: &PlayerView) -> Option<Move> {
        if view.viewer != Some(self.me) || view.legal_moves.is_empty() {
            return None;
        }
        self.memory.observe(view, self.me);
        let mut rng = Rng::for_decision(self.seed, view.ply, self.me.index());
        let tier = tier(self.difficulty);
        let moves = &view.legal_moves;
        if tier.blunder_per_mille > 0 && rng.below(1000) < tier.blunder_per_mille {
            return Some(self.random_move(moves, &mut rng));
        }
        let context = self.context(view, tier);
        let mut best = moves[0];
        let mut best_score = f32::NEG_INFINITY;
        for &mv in moves {
            let jitter = (rng.below(2001) as f32 / 1000.0 - 1.0) * tier.noise;
            let score = context.score(mv) + jitter;
            if score > best_score {
                best_score = score;
                best = mv;
            }
        }
        Some(best)
    }

    fn context(&self, view: &PlayerView, tier: Tier) -> Context<'_> {
        let mut grid = [None; SLOTS];
        for board_piece in &view.pieces {
            grid[board_piece.pos.slot()] = Some(Cell {
                owner: board_piece.piece.owner,
                id: board_piece.piece.id,
                kind: board_piece.piece.kind,
            });
        }
        Context {
            me: self.me,
            grid,
            belief: self.memory.belief(view, self.me),
            memory: &self.memory,
            tier,
        }
    }

    pub(crate) fn evaluate_choices(&mut self, view: &PlayerView) -> Vec<crate::review::Candidate> {
        self.memory.observe(view, self.me);
        let ctx = self.context(view, tier(Difficulty::General));
        view.legal_moves
            .iter()
            .map(|&mv| {
                let mine = ctx.grid[mv.from.slot()].unwrap().kind.unwrap();
                let fight = ctx.grid[mv.to.slot()].map(|target| {
                    let dist = ctx.guess(target, mv.to);
                    let mut odds = [0.; 3];
                    for kind in Kind::ALL {
                        odds[crate::review::bucket(resolve(mine, kind))] += dist[index(kind)];
                    }
                    odds
                });
                crate::review::Candidate {
                    rank: Some(crate::review::Rank::Stratego(mine)),
                    reply_cost: 0.,
                    from: (mv.from.row(), mv.from.col()),
                    to: (mv.to.row(), mv.to.col()),
                    score: ctx.score(mv),
                    fight,
                    safety_gain: fight
                        .is_none()
                        .then(|| ctx.risk(mv.from, mine) - ctx.risk(mv.to, mine)),
                }
            })
            .collect()
    }

    /// Plays this bot's turn in `game`.
    pub fn take_turn(&mut self, game: &mut Game) -> Result<MoveReport, GameError> {
        let view = game.view(Some(self.me));
        let mv = self.choose_move(&view).ok_or(GameError::NotYourTurn)?;
        game.play(self.me, mv)
    }

    fn random_move(&self, moves: &[Move], rng: &mut Rng) -> Move {
        let forward = self.me.forward() as i16;
        if rng.below(2) == 0 {
            let ahead: Vec<Move> = moves
                .iter()
                .copied()
                .filter(|mv| (mv.to.row() as i16 - mv.from.row() as i16).signum() == forward)
                .collect();
            if !ahead.is_empty() {
                return ahead[rng.below(ahead.len())];
            }
        }
        moves[rng.below(moves.len())]
    }
}
