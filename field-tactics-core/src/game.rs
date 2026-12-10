//! Game state, setup, turns and end-of-game detection.

use std::collections::HashSet;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::board::{bridge_front_cells, vertical_step};
use crate::combat::{Outcome, resolve, resolve_flag};
use crate::movegen::{LateralMovement, MoveOptions, destinations};
use crate::rng::Rng;
use crate::types::{Move, PerPlayer, PieceKind, Player, Pos, SLOTS, roster_total};
use crate::variant::Variant;

/// Which pieces win the game by reaching the enemy headquarters (the DS "base camp").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HqEntry {
    /// Entering the headquarters has no special effect.
    Off,
    /// General through Major, when they survive on the cell. The DS rule.
    TopSixOfficers,
    /// Any piece that can move. A house variant, not in the DS game.
    AnyMovablePiece,
}

/// Victory conditions. Capturing the Flag never wins (DS rule); running out of
/// pieces or of legal moves always loses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VictoryRules {
    pub hq_entry: HqEntry,
}

impl Default for VictoryRules {
    fn default() -> Self {
        VictoryRules {
            hq_entry: HqEntry::TopSixOfficers,
        }
    }
}

/// Every rule variation the engine supports. Defaults are the DS rules; each
/// option that is not a DS rule or not fully confirmed is listed in
/// docs/RULES-DECISIONS.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RuleSet {
    /// Engineers slide any distance along open lines (DS rule); off limits them to one step.
    pub engineer_long_move: bool,
    /// How far an Airplane may fly left or right: the DS "Lateral Movement"
    /// setting, "1 Space" or "Unlimited". It only affects Airplanes.
    pub lateral_movement: LateralMovement,
    /// Show the kinds of captured pieces in the capture banks while the game
    /// is on. The DS does: a captured piece is turned face-up in the bank.
    pub captured_enemy_visible: bool,
    pub victory: VictoryRules,
    /// Draw after this many consecutive plies without a fight. A safety net, not a DS rule.
    pub idle_plies_draw: Option<u32>,
    /// Allow Mines and Flags on the four cells beside the bridges. Off follows
    /// the DS rule and keeps the opening position from leaving the first
    /// player without a move.
    pub immovables_may_start_on_bridge_fronts: bool,
}

impl Default for RuleSet {
    fn default() -> Self {
        RuleSet {
            engineer_long_move: true,
            lateral_movement: LateralMovement::OneSpace,
            captured_enemy_visible: true,
            victory: VictoryRules::default(),
            idle_plies_draw: Some(200),
            immovables_may_start_on_bridge_fronts: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Setup,
    Play,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    HeadquartersEntered,
    NoPieces,
    NoMoves,
    Resigned,
    Timeout,
    IdleLimit,
    MutualAnnihilation,
    /// Stratego only: a piece attacked the Flag.
    FlagCaptured,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameResult {
    /// `None` for a draw.
    pub winner: Option<Player>,
    pub reason: EndReason,
}

impl GameResult {
    /// Whether this result goes down as a loss for `player` in a win/loss
    /// tally. A mutual annihilation is a draw in which both sides lose.
    pub fn is_loss_for(&self, player: Player) -> bool {
        match self.winner {
            Some(winner) => winner != player,
            None => self.reason == EndReason::MutualAnnihilation,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub id: u8,
    pub owner: Player,
    pub kind: PieceKind,
}

/// A piece named in a public report. Identities stay hidden during play, so
/// no kind is included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceRef {
    pub id: u8,
    pub owner: Player,
}

impl From<&Piece> for PieceRef {
    fn from(piece: &Piece) -> PieceRef {
        PieceRef {
            id: piece.id,
            owner: piece.owner,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombatReport {
    pub attacker: PieceRef,
    pub defender: PieceRef,
    pub outcome: Outcome,
}

/// Public record of a move: who moved where and how a fight ended. It never
/// names a piece type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MoveReport {
    pub mover: Player,
    pub piece_id: u8,
    pub from: Pos,
    pub to: Pos,
    pub combat: Option<CombatReport>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutEntry {
    pub id: u8,
    pub pos: Pos,
    pub kind: PieceKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move { player: Player, mv: Move },
    Resign { player: Player },
    Timeout { player: Player },
}

/// Everything needed to replay a game that has started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    /// Records saved before the Stratego mode existed have no variant.
    #[serde(default)]
    pub variant: Variant,
    pub rules: RuleSet,
    pub first: Player,
    pub layouts: PerPlayer<Vec<LayoutEntry>>,
    pub actions: Vec<Action>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GameError {
    WrongPhase,
    NotYourTurn,
    AlreadyReady,
    OutsideYourHalf,
    CellOccupied,
    PoolEmpty,
    ImmovableOnBridgeFront,
    NeedsMobilePiece,
    SetupIncomplete,
    NoPieceThere,
    NotYourPiece,
    IllegalMove,
    InvalidLayout(String),
    /// Stratego: the same piece may not shuffle between two squares three turns in a row.
    RepeatedMove,
    /// A row/column pair that is not on this mode's board.
    OffBoard,
    /// A piece type name this mode does not have.
    UnknownPiece,
}

impl fmt::Display for GameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            GameError::WrongPhase => "that action is not available in this phase",
            GameError::NotYourTurn => "it is not your turn",
            GameError::AlreadyReady => "you are already ready; undo ready to change your setup",
            GameError::OutsideYourHalf => "pieces can only be placed in your own half",
            GameError::CellOccupied => "that cell already holds a piece",
            GameError::PoolEmpty => "you have no more pieces of that type to place",
            GameError::ImmovableOnBridgeFront => {
                "Mines and the Regiment cannot start beside a bridge"
            }
            GameError::NeedsMobilePiece => "keep a movable piece for each cell beside a bridge",
            GameError::SetupIncomplete => "place every piece before getting ready",
            GameError::NoPieceThere => "there is no piece there",
            GameError::NotYourPiece => "that piece is not yours",
            GameError::IllegalMove => "that piece cannot move there",
            GameError::RepeatedMove => {
                "a piece cannot move back and forth between the same two squares three turns in a row"
            }
            GameError::OffBoard => "that cell is off the board",
            GameError::UnknownPiece => "there is no such piece type in this game",
            GameError::InvalidLayout(why) => return write!(f, "invalid layout: {why}"),
        };
        f.write_str(text)
    }
}

impl std::error::Error for GameError {}

#[derive(Debug, Clone, Default)]
pub(crate) struct SideSetup {
    pub placed: Vec<(Pos, PieceKind)>,
    pub ready: bool,
}

impl SideSetup {
    fn count(&self, kind: PieceKind) -> u8 {
        self.placed.iter().filter(|(_, k)| *k == kind).count() as u8
    }

    pub(crate) fn pool(&self) -> Vec<(PieceKind, u8)> {
        PieceKind::ALL
            .iter()
            .map(|&kind| (kind, kind.roster_count() - self.count(kind)))
            .collect()
    }

    fn occupied(&self, pos: Pos) -> bool {
        self.placed.iter().any(|(p, _)| *p == pos)
    }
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
    /// The move before `last_move`; a player never sees the outcome of their
    /// own move any other way once identities stay hidden.
    pub(crate) prior_move: Option<MoveReport>,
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
            turn: Player::South,
            first: None,
            ply: 0,
            idle_plies: 0,
            result: None,
            last_move: None,
            prior_move: None,
            layouts: PerPlayer::default(),
            actions: Vec::new(),
        }
    }

    /// A game whose two setups were both filled in at random.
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

    /// Starts a game from explicit positions, skipping setup. Used by replays,
    /// tests and tutorials. Positions need not follow the roster.
    pub fn from_layouts(
        rules: RuleSet,
        first: Player,
        layouts: PerPlayer<Vec<LayoutEntry>>,
    ) -> Result<Game, GameError> {
        let mut game = Game::new(rules, 0);
        let mut ids = HashSet::new();
        for player in Player::BOTH {
            for entry in &layouts[player] {
                let slot = entry.pos.slot();
                if game.board[slot].is_some() {
                    return Err(GameError::InvalidLayout("two pieces share a cell".into()));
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
        game.evaluate_end(first.opponent(), false);
        Ok(game)
    }

    /// Like `from_layouts` with ids assigned in the order given.
    pub fn custom(
        rules: RuleSet,
        first: Player,
        pieces: &[(Player, PieceKind, Pos)],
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

    /// The replayable record; `None` until both setups are locked in.
    pub fn record(&self) -> Option<GameRecord> {
        Some(GameRecord {
            variant: Variant::FieldTactics,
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

    /// The cells beside the bridges on `player`'s half that may not hold a Mine or Flag.
    pub(crate) fn restricted_cells(&self, player: Player) -> Vec<Pos> {
        if self.rules.immovables_may_start_on_bridge_fronts {
            return Vec::new();
        }
        bridge_front_cells()
            .into_iter()
            .filter(|cell| player.owns_row(cell.row()))
            .collect()
    }

    /// Enough movable pieces must stay in the pool to fill every empty restricted cell.
    fn bridge_cells_fillable(&self, player: Player, placed: &[(Pos, PieceKind)]) -> bool {
        let mobile_in_pool: usize = PieceKind::ALL
            .iter()
            .filter(|k| !k.is_immobile())
            .map(|k| k.roster_count() as usize - placed.iter().filter(|(_, p)| p == k).count())
            .sum();
        let empty_restricted = self
            .restricted_cells(player)
            .into_iter()
            .filter(|cell| !placed.iter().any(|(p, _)| p == cell))
            .count();
        mobile_in_pool >= empty_restricted
    }

    pub fn setup_place(
        &mut self,
        player: Player,
        kind: PieceKind,
        pos: Pos,
    ) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        if !player.owns_row(pos.row()) {
            return Err(GameError::OutsideYourHalf);
        }
        let side = &self.setup[player];
        if side.occupied(pos) {
            return Err(GameError::CellOccupied);
        }
        if side.count(kind) >= kind.roster_count() {
            return Err(GameError::PoolEmpty);
        }
        if kind.is_immobile() && self.restricted_cells(player).contains(&pos) {
            return Err(GameError::ImmovableOnBridgeFront);
        }
        let mut placed = side.placed.clone();
        placed.push((pos, kind));
        if !self.bridge_cells_fillable(player, &placed) {
            return Err(GameError::NeedsMobilePiece);
        }
        self.setup[player].placed = placed;
        Ok(())
    }

    pub fn setup_remove(&mut self, player: Player, pos: Pos) -> Result<PieceKind, GameError> {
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

    /// Places every remaining piece on the remaining cells of the player's half.
    pub fn setup_random_fill(&mut self, player: Player) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        let mut pool: Vec<PieceKind> = self.setup[player]
            .pool()
            .into_iter()
            .flat_map(|(kind, left)| std::iter::repeat_n(kind, left as usize))
            .collect();
        let mut cells: Vec<Pos> = Pos::all()
            .into_iter()
            .filter(|cell| player.owns_row(cell.row()) && !self.setup[player].occupied(*cell))
            .collect();
        self.rng.shuffle(&mut cells);
        self.rng.shuffle(&mut pool);
        // Mines and the Flag pick their cells first so the restriction can always be met.
        let restricted = self.restricted_cells(player);
        let (immovable, mobile): (Vec<_>, Vec<_>) = pool.into_iter().partition(|k| k.is_immobile());
        let mut placements = Vec::new();
        for kind in immovable {
            let index = cells
                .iter()
                .position(|cell| !restricted.contains(cell))
                .ok_or(GameError::NeedsMobilePiece)?;
            placements.push((cells.remove(index), kind));
        }
        if mobile.len() != cells.len() {
            return Err(GameError::NeedsMobilePiece);
        }
        placements.extend(cells.into_iter().zip(mobile));
        self.setup[player].placed.extend(placements);
        Ok(())
    }

    pub fn setup_ready(&mut self, player: Player) -> Result<(), GameError> {
        self.require_open_setup(player)?;
        if self.setup[player].placed.len() != roster_total() as usize {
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
        let first = if self.rng.below(2) == 0 {
            Player::South
        } else {
            Player::North
        };
        for (i, player) in Player::BOTH.into_iter().enumerate() {
            let mut placed = self.setup[player].placed.clone();
            placed.sort();
            // Shuffled ids so an id never hints at a piece's type.
            let base = (i * roster_total() as usize) as u8;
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
        self.first = Some(first);
        self.turn = first;
        self.phase = Phase::Play;
        self.evaluate_end(first.opponent(), false);
    }

    // ---- play --------------------------------------------------------

    fn move_options(&self) -> MoveOptions {
        MoveOptions {
            engineer_long_move: self.rules.engineer_long_move,
            lateral_movement: self.rules.lateral_movement,
        }
    }

    fn destinations_of(&self, from: Pos, piece: &Piece) -> Vec<Pos> {
        let owner_at = |p: Pos| self.board[p.slot()].map(|piece| piece.owner);
        destinations(
            from,
            piece.kind,
            piece.owner,
            self.move_options(),
            &owner_at,
        )
    }

    /// Every legal move for `player`, whoever's turn it is.
    pub fn legal_moves(&self, player: Player) -> Vec<Move> {
        let mut moves = Vec::new();
        for (from, piece) in self.pieces(player) {
            moves.extend(
                self.destinations_of(from, piece)
                    .into_iter()
                    .map(|to| Move { from, to }),
            );
        }
        moves
    }

    /// The Flag owner's piece on the cell directly behind `pos`, one step
    /// toward `owner`'s back row. An enemy piece there does not count.
    pub(crate) fn piece_behind(&self, pos: Pos, owner: Player) -> Option<&Piece> {
        let behind = vertical_step(pos.col(), pos.row(), -owner.forward())?;
        self.piece_at(behind).filter(|piece| piece.owner == owner)
    }

    /// A Flag fights as the piece behind it and loses when nothing stands there.
    fn fight(&self, attacker: &Piece, defender_pos: Pos, defender: &Piece) -> Outcome {
        if defender.kind == PieceKind::Flag {
            let behind = self
                .piece_behind(defender_pos, defender.owner)
                .map(|piece| piece.kind);
            return resolve_flag(attacker.kind, behind);
        }
        resolve(attacker.kind, defender.kind)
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
        if !self.destinations_of(mv.from, &piece).contains(&mv.to) {
            return Err(GameError::IllegalMove);
        }

        self.board[mv.from.slot()] = None;
        let mut combat = None;
        match self.board[mv.to.slot()].take() {
            None => {
                self.board[mv.to.slot()] = Some(piece);
                self.idle_plies += 1;
            }
            Some(defender) => {
                let outcome = self.fight(&piece, mv.to, &defender);
                combat = Some(CombatReport {
                    attacker: PieceRef::from(&piece),
                    defender: PieceRef::from(&defender),
                    outcome,
                });
                match outcome {
                    Outcome::AttackerWins => {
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
            }
        }

        let report = MoveReport {
            mover: player,
            piece_id: piece.id,
            from: mv.from,
            to: mv.to,
            combat,
        };
        self.prior_move = self.last_move;
        self.last_move = Some(report);
        self.actions.push(Action::Move { player, mv });
        self.ply += 1;
        self.turn = player.opponent();

        let entered = self.board[mv.to.slot()]
            .filter(|p| p.owner == player && mv.to == player.opponent().hq());
        let hq_win = entered.is_some_and(|p| match self.rules.victory.hq_entry {
            HqEntry::Off => false,
            HqEntry::TopSixOfficers => p.kind.can_capture_hq(),
            HqEntry::AnyMovablePiece => !p.kind.is_immobile(),
        });
        self.evaluate_end(player, hq_win);
        Ok(report)
    }

    fn finish(&mut self, winner: Option<Player>, reason: EndReason) {
        self.result = Some(GameResult { winner, reason });
        self.phase = Phase::Over;
    }

    /// Checks the end conditions after `mover` completed a ply (or, at the
    /// start of play, after the player who is not on the move).
    fn evaluate_end(&mut self, mover: Player, hq_win: bool) {
        if hq_win {
            self.finish(Some(mover), EndReason::HeadquartersEntered);
            return;
        }
        let other = mover.opponent();
        let mover_has = self.pieces(mover).next().is_some();
        let other_has = self.pieces(other).next().is_some();
        match (mover_has, other_has) {
            (false, false) => return self.finish(None, EndReason::MutualAnnihilation),
            (true, false) => return self.finish(Some(mover), EndReason::NoPieces),
            (false, true) => return self.finish(Some(other), EndReason::NoPieces),
            (true, true) => {}
        }
        if self.legal_moves(other).is_empty() {
            let winner = if self.legal_moves(mover).is_empty() {
                None
            } else {
                Some(mover)
            };
            return self.finish(winner, EndReason::NoMoves);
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
