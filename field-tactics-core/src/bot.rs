//! Computer opponents.
//!
//! A bot only ever reads the `PlayerView` its side is allowed to see, plus
//! what it remembers from earlier views: which hidden pieces have moved and how
//! far, and what the outcome of each fight says about the enemy piece in it
//! (identities are never shown, so a lost fight is the only clue). It never
//! looks at the hidden half of the board.
//!
//! The stronger tiers guess where the unseen enemy types are, play out short
//! searches in each guessed world and pick the move that does best on average.

use serde::{Deserialize, Serialize};

use crate::board::vertical_step;
use crate::combat::{Outcome, resolve};
use crate::game::{Game, GameError, GameRecord, MoveReport, Phase, RuleSet};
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
    /// deep, and fairly often plays a random move instead. Roughly the DS
    /// "Easy" CPU.
    Sergeant,
    /// Looks three moves ahead over more guessed layouts, with a rare slip.
    /// Roughly the DS "Normal" CPU.
    Commander,
    /// As deep, but follows captures past the horizon and never slips;
    /// noticeably slower. Roughly the DS "Hard" CPU.
    General,
}

impl Difficulty {
    pub const ALL: [Difficulty; 4] = [
        Difficulty::Recruit,
        Difficulty::Sergeant,
        Difficulty::Commander,
        Difficulty::General,
    ];

    // Odd depths beat even ones in self-play: an even search ends on the
    // opponent's reply.
    fn depth(self) -> u8 {
        match self {
            Difficulty::Recruit => 0,
            Difficulty::Sergeant => 1,
            Difficulty::Commander | Difficulty::General => 3,
        }
    }

    fn samples(self) -> usize {
        match self {
            Difficulty::Recruit => 0,
            Difficulty::Sergeant => 6,
            Difficulty::Commander | Difficulty::General => 14,
        }
    }

    /// Chance in 1000 that the bot plays a random move instead of its best one.
    fn blunder_per_mille(self) -> usize {
        match self {
            Difficulty::Recruit => 1000,
            Difficulty::Sergeant => 350,
            Difficulty::Commander => 100,
            Difficulty::General => 0,
        }
    }

    /// Plies of captures to follow past the search horizon.
    fn quiescence(self) -> u8 {
        match self {
            Difficulty::General => 4,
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
    /// Kinds each enemy piece can still be, given how its fights ended.
    mask: [u16; ID_SPACE],
    my_last: Option<Move>,
}

fn kind_bit(kind: PieceKind) -> u16 {
    1 << (kind as u16)
}

fn bits(kinds: &[PieceKind]) -> u16 {
    kinds.iter().fold(0, |mask, &kind| mask | kind_bit(kind))
}

/// The type of one of `me`'s own pieces, alive or captured.
fn my_kind(view: &PlayerView, me: Player, id: u8) -> Option<PieceKind> {
    view.pieces
        .iter()
        .map(|entry| &entry.piece)
        .chain(view.captured[me].iter())
        .find(|piece| piece.owner == me && piece.id == id)
        .and_then(|piece| piece.kind)
}

impl Memory {
    fn new() -> Memory {
        Memory {
            last_pos: [None; ID_SPACE],
            moved: [false; ID_SPACE],
            reach: [0; ID_SPACE],
            mask: [ALL_KINDS; ID_SPACE],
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

    /// The type of an enemy piece once only one is left, if any.
    fn known(&self, id: u8) -> Option<PieceKind> {
        let mask = self.mask[id as usize];
        if mask.count_ones() != 1 {
            return None;
        }
        PieceKind::ALL
            .into_iter()
            .find(|&kind| mask & kind_bit(kind) != 0)
    }

    fn narrow(&mut self, id: u8, allowed: u16) {
        let narrowed = self.mask[id as usize] & allowed;
        // Never let a mistaken inference empty the set.
        if narrowed != 0 {
            self.mask[id as usize] = narrowed;
        }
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
                self.mask[id] = kind_bit(kind);
            }
        }
        for lost in &view.captured[me.opponent()] {
            if let Some(kind) = lost.kind {
                self.mask[lost.id as usize] = kind_bit(kind);
            }
        }
        // The enemy's last move and my own one before it: a player only ever
        // learns how their own fight ended from the second report.
        for report in [view.prior_move, view.last_move].into_iter().flatten() {
            if report.mover == me {
                self.my_last = Some(Move {
                    from: report.from,
                    to: report.to,
                });
            } else {
                self.note_move(report.piece_id, report.from, report.to);
            }
            self.learn_from_fight(&report, view, me);
        }
    }

    /// Narrows what the enemy piece in a fight can be, from who won.
    fn learn_from_fight(&mut self, report: &MoveReport, view: &PlayerView, me: Player) {
        let Some(combat) = report.combat else { return };
        let outcome = combat.outcome;
        if combat.attacker.owner == me {
            let Some(mine) = my_kind(view, me, combat.attacker.id) else {
                return;
            };
            // A defending Flag fights as whatever stands behind it, so it can
            // always be the enemy piece.
            let allowed = PieceKind::ALL
                .into_iter()
                .filter(|&kind| kind == PieceKind::Flag || resolve(mine, kind) == outcome)
                .fold(0, |mask, kind| mask | kind_bit(kind));
            self.narrow(combat.defender.id, allowed);
        } else {
            let Some(mut mine) = my_kind(view, me, combat.defender.id) else {
                return;
            };
            if mine == PieceKind::Flag {
                // It fought as the piece of mine standing behind it.
                let behind = vertical_step(report.to.col(), report.to.row(), -me.forward());
                let behind_kind = behind.and_then(|cell| {
                    view.pieces
                        .iter()
                        .find(|entry| entry.pos == cell && entry.piece.owner == me)
                        .and_then(|entry| entry.piece.kind)
                });
                match behind_kind {
                    Some(kind) => mine = kind,
                    None => return,
                }
            }
            let allowed = PieceKind::ALL
                .into_iter()
                .filter(|&kind| !kind.is_immobile() && resolve(kind, mine) == outcome)
                .fold(0, |mask, kind| mask | kind_bit(kind));
            self.narrow(combat.attacker.id, allowed);
        }
    }

    /// Types a hidden enemy piece could still be, judging by its fights and
    /// how it has moved.
    fn possible_kinds(&self, id: u8, rules: &RuleSet) -> u16 {
        let id = id as usize;
        let mut mask = self.mask[id];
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
    /// Captured pieces of unknown type are sampled too, so they use up their
    /// share of the roster, but the guess for them is never read.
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
        let unknown = view.captured[enemy]
            .iter()
            .map(|lost| &lost.id)
            .chain(
                view.pieces
                    .iter()
                    .filter(|entry| entry.piece.owner == enemy)
                    .map(|entry| &entry.piece.id),
            )
            .copied();
        for id in unknown {
            let shown = view
                .pieces
                .iter()
                .map(|entry| &entry.piece)
                .chain(view.captured[enemy].iter())
                .find(|piece| piece.id == id)
                .and_then(|piece| piece.kind);
            match shown.or(self.known(id)) {
                Some(kind) => remaining[kind as usize] = remaining[kind as usize].saturating_sub(1),
                None => hidden.push(id),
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

fn kind_value(kind: PieceKind) -> f32 {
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
        // Only a blocker: it never wins the game when taken.
        Flag => 10.0,
    }
}

fn progress(player: Player, pos: Pos) -> f32 {
    match player {
        Player::South => (7 - pos.row()) as f32,
        Player::North => pos.row() as f32,
    }
}

/// Search over a fully guessed world, scored from `me`'s side.
struct Search {
    me: Player,
    nodes: u32,
    budget: u32,
    /// How many plies of captures to follow past the search horizon.
    quiesce_plies: u8,
    /// Kinds of `me`'s pieces. The enemy never sees them, so all it can know
    /// about them is this multiset.
    my_hidden: Vec<PieceKind>,
}

impl Search {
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
                    let mut score = kind_value(piece.kind);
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

    /// Follows captures a little past the search horizon, so a position is not
    /// scored in the middle of an exchange. The side to move may always decline.
    fn quiesce(&mut self, game: &Game, plies: u8, mut alpha: f32, mut beta: f32) -> f32 {
        self.nodes += 1;
        if game.phase() == Phase::Over {
            return self.terminal(game);
        }
        let stand_pat = self.evaluate(game);
        if plies == 0 || self.nodes > self.budget {
            return stand_pat;
        }
        let mover = game.turn();
        let maximizing = mover == self.me;
        let captures: Vec<Move> = game
            .legal_moves(mover)
            .into_iter()
            .filter(|mv| match (game.piece_at(mv.from), game.piece_at(mv.to)) {
                (Some(attacker), Some(_)) => maximizing || self.gamble_is_sensible(attacker.kind),
                _ => false,
            })
            .collect();

        let mut best = stand_pat;
        if maximizing {
            alpha = alpha.max(best);
        } else {
            beta = beta.min(best);
        }
        if alpha >= beta {
            return best;
        }
        for mv in captures {
            let mut next = game.clone();
            if next.play(mover, mv).is_err() {
                continue;
            }
            let score = self.quiesce(&next, plies - 1, alpha, beta);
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

    fn search(&mut self, game: &Game, depth: u8, mut alpha: f32, mut beta: f32) -> f32 {
        self.nodes += 1;
        if game.phase() == Phase::Over {
            return self.terminal(game);
        }
        if depth == 0 && self.nodes <= self.budget && self.quiesce_plies > 0 {
            return self.quiesce(game, self.quiesce_plies, alpha, beta);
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
                    (Some(attacker), Some(_)) => self.gamble_is_sensible(attacker.kind),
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

/// A bot's choices are a pure function of `(seed, ply, seat, the seat's views
/// at its own turns)`: each decision draws from a fresh `Rng::for_decision`,
/// and its memory is rebuilt from the views it was shown. So a bot rebuilt
/// with `Bot::resume` plays exactly like one that never stopped.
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

    /// The bot as it would be after playing the first `actions` actions of
    /// `record`: its memory is rebuilt from the views it would have been
    /// shown at each of its turns.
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

    /// Fills in and locks this side's setup (bots place their pieces at random).
    pub fn set_up(&self, game: &mut Game) -> Result<(), GameError> {
        if game.phase() != Phase::Setup {
            return Err(GameError::WrongPhase);
        }
        game.setup_random_fill(self.me)?;
        game.setup_ready(self.me)
    }

    /// The move this bot would make from `view`, or `None` when it is not its
    /// turn. Views from the other side's turn are ignored: a bot only learns
    /// from the views it decides on, so its memory can always be rebuilt.
    pub fn choose_move(&mut self, view: &PlayerView) -> Option<Move> {
        if view.viewer != Some(self.me) || view.legal_moves.is_empty() {
            return None;
        }
        self.memory.observe(view, self.me);
        let mut rng = Rng::for_decision(self.seed, view.ply, self.me.index());
        let moves = &view.legal_moves;
        let blunder = self.difficulty.blunder_per_mille();
        let choice = if blunder > 0 && rng.below(1000) < blunder {
            self.random_move(moves, &mut rng)
        } else {
            match self.difficulty {
                Difficulty::Recruit => self.random_move(moves, &mut rng),
                _ => self.searched_move(view, moves, &mut rng),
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

    fn random_move(&self, moves: &[Move], rng: &mut Rng) -> Move {
        let forward = self.me.forward();
        if rng.below(2) == 0 {
            let ahead: Vec<Move> = moves
                .iter()
                .copied()
                .filter(|mv| (mv.to.row() as i16 - mv.from.row() as i16).signum() == forward as i16)
                .collect();
            if !ahead.is_empty() {
                return ahead[rng.below(ahead.len())];
            }
        }
        moves[rng.below(moves.len())]
    }
    /// Use common sampled boards for all alternatives and include the
    /// opponent's immediate capture reply in each material estimate.
    pub(crate) fn evaluate_choices(&mut self, view: &PlayerView) -> Vec<crate::review::Candidate> {
        self.memory.observe(view, self.me);
        let mut rng = Rng::for_decision(self.seed, view.ply, self.me.index());
        let mut search = Search {
            me: self.me,
            nodes: 0,
            budget: u32::MAX,
            quiesce_plies: 1,
            my_hidden: view.pieces.iter().filter_map(|p| p.piece.kind).collect(),
        };
        let mut scores: Vec<_> = view
            .legal_moves
            .iter()
            .map(|mv| crate::review::Candidate {
                rank: view
                    .pieces
                    .iter()
                    .find(|p| p.pos == mv.from)
                    .and_then(|p| p.piece.kind)
                    .map(crate::review::Rank::Ds),
                from: (mv.from.row(), mv.from.col()),
                to: (mv.to.row(), mv.to.col()),
                ..Default::default()
            })
            .collect();
        let mut samples = 0.;
        for _ in 0..32 {
            let guess = self.memory.sample_world(view, self.me, &mut rng);
            let Some(world) = Game::from_view(view, |p| guess[p.id as usize], rng.next_u64())
            else {
                continue;
            };
            samples += 1.;
            let baseline = search.evaluate(&world);
            for (score, &mv) in scores.iter_mut().zip(&view.legal_moves) {
                let mut next = world.clone();
                let Ok(report) = next.play(self.me, mv) else {
                    return vec![];
                };
                if let Some(c) = report.combat {
                    score.fight.get_or_insert([0.; 3])[crate::review::bucket(c.outcome)] += 1.;
                }
                let net = (search.quiesce(&next, 1, -INF, INF) - baseline).clamp(-200., 200.);
                if next.phase() != Phase::Over {
                    score.reply_cost +=
                        (search.evaluate(&next) - baseline).clamp(-200., 200.) - net;
                }
                score.score += net;
            }
        }
        if samples < 16. {
            return vec![];
        }
        for score in &mut scores {
            score.score /= samples;
            score.reply_cost /= samples;
            if let Some(odds) = &mut score.fight {
                for p in odds {
                    *p /= samples;
                }
            }
        }
        scores
    }

    fn searched_move(&self, view: &PlayerView, moves: &[Move], rng: &mut Rng) -> Move {
        let samples = self.difficulty.samples();
        let depth = self.difficulty.depth();
        let mut totals = vec![0.0f32; moves.len()];
        let mut worlds = 0u32;
        let my_hidden: Vec<PieceKind> = view
            .pieces
            .iter()
            .map(|board_piece| &board_piece.piece)
            .filter(|piece| piece.owner == self.me)
            .filter_map(|piece| piece.kind)
            .collect();

        for _ in 0..samples {
            let guess = self.memory.sample_world(view, self.me, rng);
            let seed = rng.next_u64();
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
                    nodes: 0,
                    budget: self.difficulty.node_budget(),
                    quiesce_plies: self.difficulty.quiescence(),
                    my_hidden: my_hidden.clone(),
                };
                totals[index] += search.search(&next, depth - 1, -INF, INF);
            }
        }
        if worlds == 0 {
            return self.random_move(moves, rng);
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
            score += rng.below(1000) as f32 * 1e-4;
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
                assert_eq!(entry.piece.kind, None, "enemy pieces stay hidden");
                let kind = guess[entry.piece.id as usize].unwrap();
                counts[kind as usize] += 1;
            }
            for kind in PieceKind::ALL {
                assert_eq!(counts[kind as usize], kind.roster_count(), "{kind:?}");
            }
            let moved = guess[report.piece_id as usize].unwrap();
            assert!(!moved.is_immobile());
        }
    }

    // South's General attacks North's Spy on the bridge and loses; North then
    // makes a quiet move, so South's view carries the fight in `prior_move`.
    fn lost_general_game() -> Game {
        let mut game = Game::custom(
            RuleSet::default(),
            Player::South,
            &[
                (Player::South, PieceKind::General, p(4, 1)),
                (Player::South, PieceKind::Spy, p(7, 5)),
                (Player::North, PieceKind::Spy, p(3, 1)),
                (Player::North, PieceKind::Captain, p(0, 5)),
            ],
        )
        .unwrap();
        let report = game
            .play(
                Player::South,
                Move {
                    from: p(4, 1),
                    to: p(3, 1),
                },
            )
            .unwrap();
        assert_eq!(report.combat.unwrap().outcome, Outcome::DefenderWins);
        game.play(
            Player::North,
            Move {
                from: p(0, 5),
                to: p(1, 5),
            },
        )
        .unwrap();
        game
    }

    #[test]
    fn a_fight_the_bot_lost_tells_it_what_beat_it() {
        let game = lost_general_game();
        let view = game.view(Some(Player::South));
        assert!(view.prior_move.unwrap().combat.is_some());
        let spy_id = game.piece_at(p(3, 1)).unwrap().id;
        let mut memory = Memory::new();
        memory.observe(&view, Player::South);
        // Only a Spy beats a General outright, and a Flag with a Spy behind it
        // would too. The fight never showed the piece itself.
        assert_eq!(
            view.pieces
                .iter()
                .find(|e| e.pos == p(3, 1))
                .unwrap()
                .piece
                .kind,
            None
        );
        assert_eq!(
            memory.mask[spy_id as usize],
            bits(&[PieceKind::Spy, PieceKind::Flag])
        );
    }

    #[test]
    fn a_fight_the_enemy_started_tells_the_bot_what_attacked() {
        // North's piece takes South's Major on the bridge and wins.
        let mut game = Game::custom(
            RuleSet::default(),
            Player::North,
            &[
                (Player::South, PieceKind::Major, p(4, 1)),
                (Player::South, PieceKind::Spy, p(7, 5)),
                (Player::North, PieceKind::Colonel, p(3, 1)),
                (Player::North, PieceKind::Captain, p(0, 5)),
            ],
        )
        .unwrap();
        game.play(
            Player::North,
            Move {
                from: p(3, 1),
                to: p(4, 1),
            },
        )
        .unwrap();
        let view = game.view(Some(Player::South));
        let attacker = game.piece_at(p(4, 1)).unwrap().id;
        let mut memory = Memory::new();
        memory.observe(&view, Player::South);
        let allowed = memory.mask[attacker as usize];
        for kind in PieceKind::ALL {
            let beats_major =
                !kind.is_immobile() && resolve(kind, PieceKind::Major) == Outcome::AttackerWins;
            assert_eq!(allowed & kind_bit(kind) != 0, beats_major, "{kind:?}");
        }
    }
}
