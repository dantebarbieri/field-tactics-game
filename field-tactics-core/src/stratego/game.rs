//! Stratego game state: setup, turns, fights and the end of the game.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{ARMY_SIZE, Kind, Move, Pos, SLOTS, owns_row, resolve, roster_total};
use crate::combat::Outcome;
use crate::game::{CombatReport, EndReason, GameError, GameResult, Phase, PieceRef};
use crate::rng::Rng;
use crate::types::{PerPlayer, Player};
use crate::variant::Variant;

/// Red, who moves first, is always `South`; Blue is `North`.
pub const FIRST: Player = Player::South;

/// Optional stall guard, off by default: Hasbro's 1999 instructions have no
/// rule that draws a game after a number of plies without a fight, so Classic
/// Stratego never ends that way unless a caller explicitly asks for it. The
/// edition's own anti-shuffle rule is the repetition restriction (S12).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct RuleSet {
    pub idle_plies_draw: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub id: u8,
    pub owner: Player,
    pub kind: Kind,
}

/// A piece whose type both players have just been shown: both fighters of a
/// battle, or a Scout that moved more than one square.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revealed {
    pub id: u8,
    pub owner: Player,
    pub kind: Kind,
}

impl From<&Piece> for Revealed {
    fn from(piece: &Piece) -> Revealed {
        Revealed {
            id: piece.id,
            owner: piece.owner,
            kind: piece.kind,
        }
    }
}

/// Public record of a move. Unlike the DS mode it names the piece types the
/// move made public (`revealed`), because Stratego shows both ranks in a fight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveReport {
    pub mover: Player,
    pub piece_id: u8,
    pub from: Pos,
    pub to: Pos,
    pub combat: Option<CombatReport>,
    #[serde(default)]
    pub revealed: Vec<Revealed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutEntry {
    pub id: u8,
    pub pos: Pos,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move { player: Player, mv: Move },
    Resign { player: Player },
    Timeout { player: Player },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    #[serde(default = "stratego_variant")]
    pub variant: Variant,
    pub rules: RuleSet,
    pub first: Player,
    pub layouts: PerPlayer<Vec<LayoutEntry>>,
    pub actions: Vec<Action>,
}

fn stratego_variant() -> Variant {
    Variant::Stratego
}

#[derive(Debug, Clone, Default)]
pub(crate) struct SideSetup {
    pub placed: Vec<(Pos, Kind)>,
    pub ready: bool,
}

impl SideSetup {
    fn count(&self, kind: Kind) -> u8 {
        self.placed.iter().filter(|(_, k)| *k == kind).count() as u8
    }

    pub(crate) fn pool(&self) -> Vec<(Kind, u8)> {
        Kind::ALL
            .iter()
            .map(|&kind| (kind, kind.roster_count() - self.count(kind)))
            .collect()
    }

    fn occupied(&self, pos: Pos) -> bool {
        self.placed.iter().any(|(p, _)| *p == pos)
    }
}

/// One plain (non-fighting) move, remembered for the three-in-a-row rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Step {
    id: u8,
    from: Pos,
    to: Pos,
}

fn distance(from: Pos, to: Pos) -> u8 {
    from.row().abs_diff(to.row()) + from.col().abs_diff(to.col())
}

#[derive(Debug, Clone)]
pub struct Game {
    pub(crate) rules: RuleSet,
    pub(crate) phase: Phase,
    rng: Rng,
    pub(crate) setup: PerPlayer<SideSetup>,
    pub(crate) board: [Option<Piece>; SLOTS],
    pub(crate) captured: PerPlayer<Vec<Piece>>,
    pub(crate) turn: Player,
    pub(crate) first: Option<Player>,
    pub(crate) ply: u32,
    pub(crate) idle_plies: u32,
    pub(crate) result: Option<GameResult>,
    pub(crate) last_move: Option<MoveReport>,
    pub(crate) prior_move: Option<MoveReport>,
    /// Each side's last two plain moves, oldest first; a fight clears it.
    recent: PerPlayer<Vec<Step>>,
    layouts: PerPlayer<Vec<LayoutEntry>>,
    actions: Vec<Action>,
}

impl Game {
    /// A new game in the setup phase. `seed` drives every random choice.
    pub fn new(rules: RuleSet, seed: u64) -> Game {
        Game {
            rules,
            phase: Phase::Setup,
            rng: Rng::new(seed),
            setup: PerPlayer::default(),
            board: [None; SLOTS],
            captured: PerPlayer::default(),
            turn: FIRST,
            first: None,
            ply: 0,
            idle_plies: 0,
            result: None,
            last_move: None,
            prior_move: None,
            recent: PerPlayer::default(),
            layouts: PerPlayer::default(),
            actions: Vec::new(),
        }
    }

    /// A game whose two armies were both set up at random.
    pub fn new_random(rules: RuleSet, seed: u64) -> Game {
        let mut game = Game::new(rules, seed);
        for player in Player::BOTH {
            game.setup_random_fill(player)
                .expect("a fresh setup can always be filled");
            game.setup_ready(player)
                .expect("a filled setup is complete");
        }
        game
    }

    /// Starts from explicit positions, skipping setup. Used by replays and
    /// tests; positions need not follow the roster.
    pub fn from_layouts(
        rules: RuleSet,
        first: Player,
        layouts: PerPlayer<Vec<LayoutEntry>>,
    ) -> Result<Game, GameError> {
        let mut game = Game::new(rules, 0);
        let mut ids = HashSet::new();
        for player in Player::BOTH {
            for entry in &layouts[player] {
                if entry.pos.is_lake() {
                    return Err(GameError::InvalidLayout("a piece stands in a lake".into()));
                }
                let slot = entry.pos.slot();
                if game.board[slot].is_some() {
                    return Err(GameError::InvalidLayout("two pieces share a square".into()));
                }
                if !ids.insert(entry.id) {
                    return Err(GameError::InvalidLayout("two pieces share an id".into()));
                }
                game.board[slot] = Some(Piece {
                    id: entry.id,
                    owner: player,
                    kind: entry.kind,
                });
            }
        }
        game.layouts = layouts;
        game.first = Some(first);
        game.turn = first;
        game.phase = Phase::Play;
        game.evaluate_end(first.opponent());
        Ok(game)
    }

    /// Like `from_layouts` with ids assigned in the order given.
    pub fn custom(
        rules: RuleSet,
        first: Player,
        pieces: &[(Player, Kind, Pos)],
    ) -> Result<Game, GameError> {
        let mut layouts: PerPlayer<Vec<LayoutEntry>> = PerPlayer::default();
        for (i, &(player, kind, pos)) in pieces.iter().enumerate() {
            let id =
                u8::try_from(i).map_err(|_| GameError::InvalidLayout("too many pieces".into()))?;
            layouts[player].push(LayoutEntry { id, pos, kind });
        }
        Game::from_layouts(rules, first, layouts)
    }

    pub fn from_record(record: &GameRecord) -> Result<Game, GameError> {
        Game::from_record_until(record, record.actions.len())
    }

    /// Replays only the first `actions` actions of a record.
    pub fn from_record_until(record: &GameRecord, actions: usize) -> Result<Game, GameError> {
        let mut game = Game::from_layouts(record.rules, record.first, record.layouts.clone())?;
        for action in record.actions.iter().take(actions) {
            game.apply(*action)?;
        }
        Ok(game)
    }

    /// Applies one recorded action.
    pub fn apply(&mut self, action: Action) -> Result<(), GameError> {
        match action {
            Action::Move { player, mv } => self.play(player, mv).map(|_| ()),
            Action::Resign { player } => self.resign(player),
            Action::Timeout { player } => self.end_by_timeout(player),
        }
    }

    /// The replayable record; `None` until both armies are locked in.
    pub fn record(&self) -> Option<GameRecord> {
        Some(GameRecord {
            variant: Variant::Stratego,
            rules: self.rules,
            first: self.first?,
            layouts: self.layouts.clone(),
            actions: self.actions.clone(),
        })
    }

    pub fn rules(&self) -> &RuleSet {
        &self.rules
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn turn(&self) -> Player {
        self.turn
    }

    pub fn first(&self) -> Option<Player> {
        self.first
    }

    pub fn ply(&self) -> u32 {
        self.ply
    }

    pub fn result(&self) -> Option<GameResult> {
        self.result
    }

    pub fn piece_at(&self, pos: Pos) -> Option<&Piece> {
        self.board[pos.slot()].as_ref()
    }

    pub fn captured(&self, player: Player) -> &[Piece] {
        &self.captured[player]
    }

    pub fn pieces(&self, player: Player) -> impl Iterator<Item = (Pos, &Piece)> + '_ {
        self.occupied()
            .filter(move |(_, piece)| piece.owner == player)
    }

    pub(crate) fn occupied(&self) -> impl Iterator<Item = (Pos, &Piece)> + '_ {
        self.board
            .iter()
            .enumerate()
            .filter_map(|(slot, piece)| Some((Pos::from_slot(slot)?, piece.as_ref()?)))
    }

    // ---- setup -------------------------------------------------------

    fn require_open_setup(&self, player: Player) -> Result<(), GameError> {
        if self.phase != Phase::Setup {
            return Err(GameError::WrongPhase);
        }
        if self.setup[player].ready {
            return Err(GameError::AlreadyReady);
        }
        Ok(())
    }

    pub fn setup_place(&mut self, player: Player, kind: Kind, pos: Pos) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        if !owns_row(player, pos.row()) {
            return Err(GameError::OutsideYourHalf);
        }
        let side = &mut self.setup[player];
        if side.occupied(pos) {
            return Err(GameError::CellOccupied);
        }
        if side.count(kind) >= kind.roster_count() {
            return Err(GameError::PoolEmpty);
        }
        side.placed.push((pos, kind));
        Ok(())
    }

    pub fn setup_remove(&mut self, player: Player, pos: Pos) -> Result<Kind, GameError> {
        self.require_open_setup(player)?;
        let side = &mut self.setup[player];
        let index = side
            .placed
            .iter()
            .position(|(p, _)| *p == pos)
            .ok_or(GameError::NoPieceThere)?;
        Ok(side.placed.remove(index).1)
    }

    pub fn setup_clear(&mut self, player: Player) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        self.setup[player].placed.clear();
        Ok(())
    }

    /// Places every remaining piece on the remaining squares of the player's
    /// four rows. The Flag goes on the back row, Bombs gather around it and
    /// along the back, and everything else is shuffled: a sensible army, not
    /// a uniformly random one.
    pub fn setup_random_fill(&mut self, player: Player) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        let side = &self.setup[player];
        let mut pool: Vec<Kind> = side
            .pool()
            .into_iter()
            .flat_map(|(kind, left)| std::iter::repeat_n(kind, left as usize))
            .collect();
        let mut cells: Vec<Pos> = Pos::playable()
            .into_iter()
            .filter(|cell| owns_row(player, cell.row()) && !side.occupied(*cell))
            .collect();
        if pool.len() != cells.len() {
            return Err(GameError::InvalidLayout(
                "the remaining pieces do not match the free squares".into(),
            ));
        }
        self.rng.shuffle(&mut cells);
        self.rng.shuffle(&mut pool);

        let back_row = if player == Player::South {
            super::ROWS - 1
        } else {
            0
        };
        let mut flag_at = side
            .placed
            .iter()
            .find(|(_, kind)| *kind == Kind::Flag)
            .map(|(pos, _)| *pos);
        let mut placements: Vec<(Pos, Kind)> = Vec::new();

        if let Some(index) = pool.iter().position(|kind| *kind == Kind::Flag) {
            pool.remove(index);
            let cell = cells
                .iter()
                .position(|cell| cell.row() == back_row)
                .unwrap_or(0);
            let pos = cells.remove(cell);
            flag_at = Some(pos);
            placements.push((pos, Kind::Flag));
        }

        let depth_of = |cell: &Pos| back_row.abs_diff(cell.row());
        let guards = |cell: &Pos| {
            flag_at.is_some_and(|flag| {
                flag.row().abs_diff(cell.row()) + flag.col().abs_diff(cell.col()) == 1
            })
        };
        // Bombs first take the squares beside the Flag, then the back rows.
        cells.sort_by_key(|cell| {
            if guards(cell) {
                0
            } else if depth_of(cell) <= 1 {
                1
            } else {
                2
            }
        });
        let (bombs, others): (Vec<Kind>, Vec<Kind>) =
            pool.into_iter().partition(|kind| *kind == Kind::Bomb);
        for kind in bombs {
            placements.push((cells.remove(0), kind));
        }
        self.rng.shuffle(&mut cells);
        placements.extend(cells.into_iter().zip(others));
        self.setup[player].placed.extend(placements);
        Ok(())
    }

    pub fn setup_ready(&mut self, player: Player) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        if self.setup[player].placed.len() != roster_total() {
            return Err(GameError::SetupIncomplete);
        }
        self.setup[player].ready = true;
        if Player::BOTH.iter().all(|p| self.setup[*p].ready) {
            self.start_play();
        }
        Ok(())
    }

    pub fn setup_unready(&mut self, player: Player) -> Result<(), GameError> {
        if self.phase != Phase::Setup {
            return Err(GameError::WrongPhase);
        }
        self.setup[player].ready = false;
        Ok(())
    }

    fn start_play(&mut self) {
        for (i, player) in Player::BOTH.into_iter().enumerate() {
            let mut placed = self.setup[player].placed.clone();
            placed.sort();
            // Shuffled ids so an id never hints at a piece's type.
            let base = (i * ARMY_SIZE) as u8;
            let mut ids: Vec<u8> = (base..base + placed.len() as u8).collect();
            self.rng.shuffle(&mut ids);
            for ((pos, kind), id) in placed.into_iter().zip(ids) {
                self.board[pos.slot()] = Some(Piece {
                    id,
                    owner: player,
                    kind,
                });
                self.layouts[player].push(LayoutEntry { id, pos, kind });
            }
        }
        self.first = Some(FIRST);
        self.turn = FIRST;
        self.phase = Phase::Play;
        self.evaluate_end(FIRST.opponent());
    }

    // ---- play --------------------------------------------------------

    /// Squares `piece` could reach or attack from `from`, before the
    /// repetition rule: one orthogonal step, or for a Scout any distance
    /// along an open line (ending on the first enemy piece it meets).
    fn reach(&self, from: Pos, piece: &Piece) -> Vec<Pos> {
        if piece.kind.is_immobile() {
            return Vec::new();
        }
        let slides = piece.kind == Kind::Scout;
        let mut out = Vec::new();
        for (d_row, d_col) in [(-1i8, 0i8), (1, 0), (0, -1), (0, 1)] {
            let mut at = from;
            while let Some(next) = at.step(d_row, d_col) {
                if next.is_lake() {
                    break;
                }
                match self.board[next.slot()] {
                    None => {
                        out.push(next);
                        if !slides {
                            break;
                        }
                        at = next;
                    }
                    Some(other) => {
                        if other.owner != piece.owner {
                            out.push(next);
                        }
                        break;
                    }
                }
            }
        }
        out
    }

    /// The third move of A-B, B-A, A-B by one piece is not allowed. Attacking
    /// is never a repeat: a fight changes the position.
    fn is_repeat(&self, player: Player, id: u8, from: Pos, to: Pos) -> bool {
        if self.board[to.slot()].is_some() {
            return false;
        }
        match self.recent[player].as_slice() {
            [older, newer] => {
                older.id == id
                    && newer.id == id
                    && (older.from, older.to) == (from, to)
                    && (newer.from, newer.to) == (to, from)
            }
            _ => false,
        }
    }

    /// Every legal move for `player`, whoever's turn it is.
    pub fn legal_moves(&self, player: Player) -> Vec<Move> {
        let mut moves = Vec::new();
        for (from, piece) in self.pieces(player) {
            for to in self.reach(from, piece) {
                if !self.is_repeat(player, piece.id, from, to) {
                    moves.push(Move { from, to });
                }
            }
        }
        moves
    }

    /// Moves that would otherwise be legal but are barred by the
    /// three-in-a-row rule, so the UI can say why a square is off limits.
    pub fn repeat_banned(&self, player: Player) -> Vec<Move> {
        let mut moves = Vec::new();
        for (from, piece) in self.pieces(player) {
            for to in self.reach(from, piece) {
                if self.is_repeat(player, piece.id, from, to) {
                    moves.push(Move { from, to });
                }
            }
        }
        moves
    }

    pub fn play(&mut self, player: Player, mv: Move) -> Result<MoveReport, GameError> {
        if self.phase != Phase::Play {
            return Err(GameError::WrongPhase);
        }
        if player != self.turn {
            return Err(GameError::NotYourTurn);
        }
        let piece = self.board[mv.from.slot()].ok_or(GameError::NoPieceThere)?;
        if piece.owner != player {
            return Err(GameError::NotYourPiece);
        }
        if !self.reach(mv.from, &piece).contains(&mv.to) {
            return Err(GameError::IllegalMove);
        }
        if self.is_repeat(player, piece.id, mv.from, mv.to) {
            return Err(GameError::RepeatedMove);
        }

        self.board[mv.from.slot()] = None;
        let mut combat = None;
        let mut revealed = Vec::new();
        let mut flag_taken = false;
        match self.board[mv.to.slot()].take() {
            None => {
                self.board[mv.to.slot()] = Some(piece);
                if piece.kind == Kind::Scout && distance(mv.from, mv.to) > 1 {
                    revealed.push(Revealed::from(&piece));
                }
                self.idle_plies += 1;
                let recent = &mut self.recent[player];
                recent.push(Step {
                    id: piece.id,
                    from: mv.from,
                    to: mv.to,
                });
                if recent.len() > 2 {
                    recent.remove(0);
                }
            }
            Some(defender) => {
                let outcome = resolve(piece.kind, defender.kind);
                revealed.push(Revealed::from(&piece));
                revealed.push(Revealed::from(&defender));
                combat = Some(CombatReport {
                    attacker: PieceRef {
                        id: piece.id,
                        owner: piece.owner,
                    },
                    defender: PieceRef {
                        id: defender.id,
                        owner: defender.owner,
                    },
                    outcome,
                });
                match outcome {
                    Outcome::AttackerWins => {
                        flag_taken = defender.kind == Kind::Flag;
                        self.captured[defender.owner].push(defender);
                        self.board[mv.to.slot()] = Some(piece);
                    }
                    Outcome::DefenderWins => {
                        self.captured[piece.owner].push(piece);
                        self.board[mv.to.slot()] = Some(defender);
                    }
                    Outcome::BothRemoved => {
                        self.captured[defender.owner].push(defender);
                        self.captured[piece.owner].push(piece);
                    }
                }
                self.idle_plies = 0;
                self.recent[player].clear();
            }
        }

        let report = MoveReport {
            mover: player,
            piece_id: piece.id,
            from: mv.from,
            to: mv.to,
            combat,
            revealed,
        };
        self.prior_move = self.last_move.take();
        self.last_move = Some(report.clone());
        self.actions.push(Action::Move { player, mv });
        self.ply += 1;
        self.turn = player.opponent();

        if flag_taken {
            self.finish(Some(player), EndReason::FlagCaptured);
        } else {
            self.evaluate_end(player);
        }
        Ok(report)
    }

    fn finish(&mut self, winner: Option<Player>, reason: EndReason) {
        self.result = Some(GameResult { winner, reason });
        self.phase = Phase::Over;
    }

    /// Checks the end conditions after `mover` completed a ply (or, at the
    /// start of play, after the player who is not on the move). A player who
    /// can neither move nor attack loses.
    fn evaluate_end(&mut self, mover: Player) {
        if self.legal_moves(mover.opponent()).is_empty() {
            self.finish(Some(mover), EndReason::NoMoves);
            return;
        }
        if self
            .rules
            .idle_plies_draw
            .is_some_and(|limit| self.idle_plies >= limit)
        {
            self.finish(None, EndReason::IdleLimit);
        }
    }

    pub fn resign(&mut self, player: Player) -> Result<(), GameError> {
        if self.phase != Phase::Play {
            return Err(GameError::WrongPhase);
        }
        self.actions.push(Action::Resign { player });
        self.finish(Some(player.opponent()), EndReason::Resigned);
        Ok(())
    }

    /// For servers enforcing a turn timer: `player` ran out of time.
    pub fn end_by_timeout(&mut self, player: Player) -> Result<(), GameError> {
        if self.phase != Phase::Play {
            return Err(GameError::WrongPhase);
        }
        self.actions.push(Action::Timeout { player });
        self.finish(Some(player.opponent()), EndReason::Timeout);
        Ok(())
    }
}
