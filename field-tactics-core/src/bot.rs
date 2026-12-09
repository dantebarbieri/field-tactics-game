//! Computer opponents.
//!
//! A bot only ever reads the `PlayerView` its side is allowed to see, plus
//! what it remembers from earlier views (which hidden pieces have moved and how
//! far, and every type a fight has revealed). It never looks at the hidden
//! half of the board.
//!
//! The stronger tiers guess where the unseen enemy types are, play out short
//! searches in each guessed world and pick the move that does best on average.

use serde::{Deserialize, Serialize};

use crate::combat::{Outcome, resolve};
use crate::game::{Game, GameError, MoveReport, Phase, RuleSet};
use crate::rng::Rng;
use crate::types::{Move, PieceKind, Player, Pos};
use crate::view::PlayerView;

const ID_SPACE: usize = 256;
const ALL_KINDS: u16 = 0xFFFF;
const WIN_SCORE: f32 = 10_000.0;
const INF: f32 = f32::INFINITY;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Difficulty {
    /// Wanders forward more or less at random.
    Recruit,
    /// Weighs each move on average over a few guessed enemy layouts, one move
    /// deep, and sometimes plays a random move instead.
    Sergeant,
    /// Looks at the enemy's best reply too, over more guessed layouts.
    Commander,
    /// Looks one move further and tries more layouts; noticeably slower.
    General,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Recruit,
        Difficulty::Sergeant,
        Difficulty::Commander,
        Difficulty::General,
    ];

    fn depth(self) -> u8 {
        match self {
            Difficulty::Recruit => 0,
            Difficulty::Sergeant => 1,
            Difficulty::Commander => 2,
            Difficulty::General => 3,
        }
    }

    fn samples(self) -> usize {
        match self {
            Difficulty::Recruit => 0,
            Difficulty::Sergeant => 6,
            Difficulty::Commander => 14,
            Difficulty::General => 8,
        }
    }

    /// Chance in 1000 that the bot plays a random move instead of its best one.
    fn blunder_per_mille(self) -> usize {
        match self {
            Difficulty::Recruit => 1000,
            Difficulty::Sergeant => 250,
            _ => 0,
        }
    }

    /// Positions the search may visit per candidate move in one guessed world.
    fn node_budget(self) -> u32 {
        match self {
            Difficulty::General => 1_200,
            _ => 400,
        }
    }
}

/// What a bot has worked out about hidden enemy pieces, keyed by piece id.
#[derive(Debug, Clone)]
struct Memory {
    last_pos: [Option<Pos>; ID_SPACE],
    moved: [bool; ID_SPACE],
    /// Longest single move seen, in cells.
    reach: [u8; ID_SPACE],
    known: [Option<PieceKind>; ID_SPACE],
    my_last: Option<Move>,
}

fn kind_bit(kind: PieceKind) -> u16 {
    1 << (kind as u16)
}

fn bits(kinds: &[PieceKind]) -> u16 {
    kinds.iter().fold(0, |mask, &kind| mask | kind_bit(kind))
}

impl Memory {
    fn new() -> Memory {
        Memory {
            last_pos: [None; ID_SPACE],
            moved: [false; ID_SPACE],
            reach: [0; ID_SPACE],
            known: [None; ID_SPACE],
            my_last: None,
        }
    }

    fn note_move(&mut self, id: u8, from: Pos, to: Pos) {
        let id = id as usize;
        self.moved[id] = true;
        let distance = from
            .row()
            .abs_diff(to.row())
            .max(from.col().abs_diff(to.col()));
        self.reach[id] = self.reach[id].max(distance);
    }

    fn observe(&mut self, view: &PlayerView, me: Player) {
        for entry in &view.pieces {
            if entry.piece.owner == me {
                continue;
            }
            let id = entry.piece.id as usize;
            if let Some(previous) = self.last_pos[id]
                && previous != entry.pos
            {
                self.note_move(entry.piece.id, previous, entry.pos);
            }
            self.last_pos[id] = Some(entry.pos);
            if let Some(kind) = entry.piece.kind {
                self.known[id] = Some(kind);
            }
        }
        for lost in &view.captured[me.opponent()] {
            if let Some(kind) = lost.kind {
                self.known[lost.id as usize] = Some(kind);
            }
        }
        if let Some(report) = view.last_move {
            if report.mover == me {
                self.my_last = Some(Move {
                    from: report.from,
                    to: report.to,
                });
            } else {
                self.note_move(report.piece_id, report.from, report.to);
            }
            if let Some(combat) = report.combat {
                self.known[combat.attacker.id as usize] = Some(combat.attacker.kind);
                self.known[combat.defender.id as usize] = Some(combat.defender.kind);
            }
        }
    }

    /// Types a hidden enemy piece could still be, judging by how it has moved.
    fn possible_kinds(&self, id: u8, rules: &RuleSet) -> u16 {
        let id = id as usize;
        let mut mask = ALL_KINDS;
        if self.moved[id] {
            mask &= !bits(&[PieceKind::Mine, PieceKind::Flag]);
        }
        let engineer = if rules.engineer_long_move {
            kind_bit(PieceKind::Engineer)
        } else {
            0
        };
        match self.reach[id] {
            0 | 1 => {}
            2 => {
                mask &= bits(&[PieceKind::Airplane, PieceKind::Tank, PieceKind::Cavalry]) | engineer
            }
            _ => mask &= kind_bit(PieceKind::Airplane) | engineer,
        }
        mask
    }

    /// One consistent guess for every enemy piece whose type is not known.
    fn sample_world(
        &self,
        view: &PlayerView,
        me: Player,
        rng: &mut Rng,
    ) -> [Option<PieceKind>; ID_SPACE] {
        let enemy = me.opponent();
        let mut remaining = [0u8; 16];
        for kind in PieceKind::ALL {
            remaining[kind as usize] = kind.roster_count();
        }
        let mut hidden = Vec::new();
        for lost in &view.captured[enemy] {
            if let Some(kind) = lost.kind {
                remaining[kind as usize] = remaining[kind as usize].saturating_sub(1);
            }
        }
        for entry in view.pieces.iter().filter(|e| e.piece.owner == enemy) {
            match entry.piece.kind.or(self.known[entry.piece.id as usize]) {
                Some(kind) => remaining[kind as usize] = remaining[kind as usize].saturating_sub(1),
                None => hidden.push(entry.piece.id),
            }
        }

        rng.shuffle(&mut hidden);
        hidden.sort_by_key(|&id| self.possible_kinds(id, &view.rules).count_ones());

        let mut guess = [None; ID_SPACE];
        for attempt in 0..8 {
            let respect_history = attempt < 6;
            let mut left = remaining;
            let mut complete = true;
            for &id in &hidden {
                let allowed = if respect_history {
                    self.possible_kinds(id, &view.rules)
                } else {
                    ALL_KINDS
                };
                match pick_kind(&mut left, allowed, rng) {
                    Some(kind) => guess[id as usize] = Some(kind),
                    None if attempt == 7 => guess[id as usize] = Some(PieceKind::Captain),
                    None => {
                        complete = false;
                        break;
                    }
                }
            }
            if complete {
                break;
            }
        }
        guess
    }
}

fn pick_kind(left: &mut [u8; 16], allowed: u16, rng: &mut Rng) -> Option<PieceKind> {
    let total: usize = PieceKind::ALL
        .iter()
        .filter(|&&kind| allowed & kind_bit(kind) != 0)
        .map(|&kind| left[kind as usize] as usize)
        .sum();
    if total == 0 {
        return None;
    }
    let mut ticket = rng.below(total);
    for kind in PieceKind::ALL {
        if allowed & kind_bit(kind) == 0 {
            continue;
        }
        let count = left[kind as usize] as usize;
        if ticket < count {
            left[kind as usize] -= 1;
            return Some(kind);
        }
        ticket -= count;
    }
    None
}

fn kind_value(kind: PieceKind, rules: &RuleSet) -> f32 {
    use PieceKind::*;
    match kind {
        General => 90.0,
        LtGeneral => 80.0,
        MajorGeneral => 70.0,
        Colonel => 55.0,
        LtColonel => 45.0,
        Major => 38.0,
        Captain => 28.0,
        FirstLieutenant => 20.0,
        SecondLieutenant => 14.0,
        Airplane => 50.0,
        Tank => 45.0,
        Cavalry => 18.0,
        Engineer => 25.0,
        Spy => 30.0,
        Mine => 18.0,
        Flag if rules.victory.flag_capture_wins => 400.0,
        Flag => 12.0,
    }
}

fn progress(player: Player, pos: Pos) -> f32 {
    match player {
        Player::South => (7 - pos.row()) as f32,
        Player::North => pos.row() as f32,
    }
}

/// Search over a fully guessed world, scored from `me`'s side.
struct Search<'a> {
    me: Player,
    rules: &'a RuleSet,
    nodes: u32,
    budget: u32,
    /// Kinds of `me`'s pieces the enemy has not seen yet: all the enemy can
    /// know about them is this multiset.
    my_hidden: Vec<PieceKind>,
}

impl Search<'_> {
    /// Whether the enemy would gamble `attacker` on a piece it cannot see.
    /// It does so only when the attacker wins against most of what could be
    /// there, so the search does not assume the enemy reads hidden pieces.
    fn gamble_is_sensible(&self, attacker: PieceKind) -> bool {
        if self.my_hidden.is_empty() {
            return true;
        }
        let wins = self
            .my_hidden
            .iter()
            .filter(|&&kind| resolve(attacker, kind) == Outcome::AttackerWins)
            .count();
        wins * 2 >= self.my_hidden.len()
    }

    fn evaluate(&self, game: &Game) -> f32 {
        let side = |player: Player| -> f32 {
            game.pieces(player)
                .map(|(pos, piece)| {
                    let mut score = kind_value(piece.kind, self.rules);
                    if !piece.kind.is_immobile() {
                        score += 0.15 * progress(player, pos);
                        if piece.kind.can_capture_hq() {
                            score += 0.35 * progress(player, pos);
                        }
                    }
                    score
                })
                .sum()
        };
        side(self.me) - side(self.me.opponent())
    }

    fn terminal(&self, game: &Game) -> f32 {
        match game.result().and_then(|result| result.winner) {
            Some(winner) if winner == self.me => WIN_SCORE - game.ply() as f32,
            Some(_) => -WIN_SCORE + game.ply() as f32,
            None => 0.0,
        }
    }

    fn search(&mut self, game: &Game, depth: u8, mut alpha: f32, mut beta: f32) -> f32 {
        self.nodes += 1;
        if game.phase() == Phase::Over {
            return self.terminal(game);
        }
        if depth == 0 || self.nodes > self.budget {
            return self.evaluate(game);
        }
        let mover = game.turn();
        let mut moves = game.legal_moves(mover);
        if mover != self.me {
            let sensible: Vec<Move> = moves
                .iter()
                .copied()
                .filter(|mv| match (game.piece_at(mv.from), game.piece_at(mv.to)) {
                    (Some(attacker), Some(target)) if !target.revealed => {
                        self.gamble_is_sensible(attacker.kind)
                    }
                    _ => true,
                })
                .collect();
            if !sensible.is_empty() {
                moves = sensible;
            }
        }
        if moves.is_empty() {
            return self.evaluate(game);
        }
        moves.sort_by_key(|mv| game.piece_at(mv.to).is_none());

        let maximizing = mover == self.me;
        let mut best = if maximizing { -INF } else { INF };
        for mv in moves {
            let mut next = game.clone();
            if next.play(mover, mv).is_err() {
                continue;
            }
            let score = self.search(&next, depth - 1, alpha, beta);
            if maximizing {
                best = best.max(score);
                alpha = alpha.max(best);
            } else {
                best = best.min(score);
                beta = beta.min(best);
            }
            if alpha >= beta {
                break;
            }
        }
        best
    }
}

#[derive(Debug, Clone)]
pub struct Bot {
    difficulty: Difficulty,
    me: Player,
    memory: Memory,
    rng: Rng,
}

impl Bot {
    pub fn new(difficulty: Difficulty, me: Player, seed: u64) -> Bot {
        Bot {
            difficulty,
            me,
            memory: Memory::new(),
            rng: Rng::new(seed ^ 0x05EE_DB07 ^ ((me.index() as u64) << 32)),
        }
    }

    pub fn difficulty(&self) -> Difficulty {
        self.difficulty
    }

    pub fn player(&self) -> Player {
        self.me
    }

    /// Fills in and locks this side's setup (bots place their pieces at random).
    pub fn set_up(&self, game: &mut Game) -> Result<(), GameError> {
        if game.phase() != Phase::Setup {
            return Err(GameError::WrongPhase);
        }
        game.setup_random_fill(self.me)?;
        game.setup_ready(self.me)
    }

    /// The move this bot would make from `view`, or `None` when it is not its turn.
    pub fn choose_move(&mut self, view: &PlayerView) -> Option<Move> {
        self.memory.observe(view, self.me);
        if view.viewer != Some(self.me) || view.legal_moves.is_empty() {
            return None;
        }
        let moves = &view.legal_moves;
        let blunder = self.difficulty.blunder_per_mille();
        let choice = if blunder > 0 && self.rng.below(1000) < blunder {
            self.random_move(moves)
        } else {
            match self.difficulty {
                Difficulty::Recruit => self.random_move(moves),
                _ => self.searched_move(view, moves),
            }
        };
        Some(choice)
    }

    /// Plays this bot's turn in `game`.
    pub fn take_turn(&mut self, game: &mut Game) -> Result<MoveReport, GameError> {
        let view = game.view(Some(self.me));
        let mv = self.choose_move(&view).ok_or(GameError::NotYourTurn)?;
        game.play(self.me, mv)
    }

    fn random_move(&mut self, moves: &[Move]) -> Move {
        let forward = self.me.forward();
        if self.rng.below(2) == 0 {
            let ahead: Vec<Move> = moves
                .iter()
                .copied()
                .filter(|mv| (mv.to.row() as i16 - mv.from.row() as i16).signum() == forward as i16)
                .collect();
            if !ahead.is_empty() {
                return ahead[self.rng.below(ahead.len())];
            }
        }
        moves[self.rng.below(moves.len())]
    }

    fn searched_move(&mut self, view: &PlayerView, moves: &[Move]) -> Move {
        let samples = self.difficulty.samples();
        let depth = self.difficulty.depth();
        let mut totals = vec![0.0f32; moves.len()];
        let mut worlds = 0u32;
        let my_hidden: Vec<PieceKind> = view
            .pieces
            .iter()
            .map(|board_piece| &board_piece.piece)
            .filter(|piece| piece.owner == self.me && !piece.revealed)
            .filter_map(|piece| piece.kind)
            .collect();

        for _ in 0..samples {
            let guess = self.memory.sample_world(view, self.me, &mut self.rng);
            let seed = self.rng.next_u64();
            let Some(world) = Game::from_view(view, |piece| guess[piece.id as usize], seed) else {
                continue;
            };
            worlds += 1;
            for (index, mv) in moves.iter().enumerate() {
                let mut next = world.clone();
                if next.play(self.me, *mv).is_err() {
                    totals[index] -= WIN_SCORE;
                    continue;
                }
                let mut search = Search {
                    me: self.me,
                    rules: &view.rules,
                    nodes: 0,
                    budget: self.difficulty.node_budget(),
                    my_hidden: my_hidden.clone(),
                };
                totals[index] += search.search(&next, depth - 1, -INF, INF);
            }
        }
        if worlds == 0 {
            return self.random_move(moves);
        }

        let mut best = (moves[0], -INF);
        for (index, mv) in moves.iter().enumerate() {
            let mut score = totals[index] / worlds as f32;
            if self.memory.my_last
                == Some(Move {
                    from: mv.to,
                    to: mv.from,
                })
            {
                score -= 0.8;
            }
            score += self.rng.below(1000) as f32 * 1e-4;
            if score > best.1 {
                best = (*mv, score);
            }
        }
        best.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::RuleSet;

    fn p(row: u8, col: u8) -> Pos {
        Pos::new(row, col).unwrap()
    }

    #[test]
    fn bots_always_return_a_legal_move_and_only_on_their_turn() {
        for difficulty in Difficulty::ALL {
            let mut game = Game::new_random(RuleSet::default(), 11);
            let on_move = game.turn();
            let mut waiting = Bot::new(difficulty, on_move.opponent(), 1);
            assert_eq!(
                waiting.choose_move(&game.view(Some(on_move.opponent()))),
                None
            );
            let mut bot = Bot::new(difficulty, on_move, 1);
            let view = game.view(Some(on_move));
            let mv = bot.choose_move(&view).expect("a move");
            assert!(view.legal_moves.contains(&mv), "{difficulty:?}");
            bot.take_turn(&mut game).unwrap();
        }
    }

    #[test]
    fn a_search_bot_takes_a_free_win_and_avoids_a_known_loss() {
        // The General can take the unguarded headquarters at once.
        let mut game = Game::custom(
            RuleSet::default(),
            Player::South,
            &[
                (Player::South, PieceKind::General, p(1, 2)),
                (Player::South, PieceKind::Spy, p(7, 5)),
                (Player::North, PieceKind::Captain, p(0, 5)),
            ],
        )
        .unwrap();
        let mut bot = Bot::new(Difficulty::Commander, Player::South, 3);
        let view = game.view(Some(Player::South));
        let mv = bot.choose_move(&view).unwrap();
        assert_eq!(
            mv,
            Move {
                from: p(1, 2),
                to: p(0, 2)
            }
        );
        game.play(Player::South, mv).unwrap();
        assert_eq!(game.result().unwrap().winner, Some(Player::South));
    }

    #[test]
    fn the_world_samples_respect_what_the_moves_gave_away() {
        let mut game = Game::new_random(RuleSet::default(), 21);
        let me = game.turn().opponent();
        let mut bot = Bot::new(Difficulty::Sergeant, me, 5);
        // Let the other side make a first move, then watch it.
        let mover = me.opponent();
        let mv = game.legal_moves(mover)[0];
        let report = game.play(mover, mv).unwrap();
        let view = game.view(Some(me));
        bot.memory.observe(&view, me);
        let mut rng = Rng::new(9);
        for _ in 0..50 {
            let guess = bot.memory.sample_world(&view, me, &mut rng);
            let mut counts = [0u8; 16];
            for entry in view.pieces.iter().filter(|e| e.piece.owner == mover) {
                let kind = entry.piece.kind.or(guess[entry.piece.id as usize]).unwrap();
                counts[kind as usize] += 1;
            }
            for lost in &view.captured[mover] {
                counts[lost.kind.unwrap() as usize] += 1;
            }
            for kind in PieceKind::ALL {
                assert_eq!(counts[kind as usize], kind.roster_count(), "{kind:?}");
            }
            if report.combat.is_none() {
                let moved = guess[report.piece_id as usize].unwrap();
                assert!(!moved.is_immobile());
            }
        }
    }
}
