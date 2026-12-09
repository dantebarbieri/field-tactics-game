// Hand-written mirrors of the JSON the rules core produces. The Rust types are
// the source of truth; `engine.test.ts` exercises the real WASM build so any
// drift shows up as a failing test.

export type Player = 'south' | 'north';
export type Viewer = Player | 'spectator' | 'all';

export const PLAYERS: readonly Player[] = ['south', 'north'];

export function opponent(player: Player): Player {
	return player === 'south' ? 'north' : 'south';
}

export type PieceKind =
	| 'general'
	| 'lt_general'
	| 'major_general'
	| 'colonel'
	| 'lt_colonel'
	| 'major'
	| 'captain'
	| 'first_lieutenant'
	| 'second_lieutenant'
	| 'airplane'
	| 'tank'
	| 'cavalry'
	| 'engineer'
	| 'spy'
	| 'mine'
	/** The Regiment. Its id stays `flag` in the engine and in saved games; players only ever see "Regiment". */
	| 'flag';

export interface Pos {
	row: number;
	col: number;
}

export interface Move {
	from: Pos;
	to: Pos;
}

export type Phase = 'setup' | 'play' | 'over';

export type EndReason =
	| 'headquarters_entered'
	| 'no_pieces'
	| 'no_moves'
	| 'resigned'
	| 'timeout'
	| 'idle_limit'
	| 'mutual_annihilation';

export type HqEntry = 'off' | 'top_six_officers' | 'any_movable_piece';

export interface VictoryRules {
	hq_entry: HqEntry;
}

export type LateralMovement = 'one_space' | 'unlimited';

export interface RuleSet {
	engineer_long_move: boolean;
	/** How far an Airplane may fly left or right (the DS "Lateral Movement" setting). */
	lateral_movement: LateralMovement;
	/** Show captured pieces face-up in the capture banks. On, as in the DS. */
	captured_enemy_visible: boolean;
	victory: VictoryRules;
	idle_plies_draw: number | null;
	immovables_may_start_on_bridge_fronts: boolean;
}

export interface GameResult {
	winner: Player | null;
	reason: EndReason;
}

export type Outcome = 'attacker_wins' | 'defender_wins' | 'both_removed';

/** A piece named in a public report. Identities stay hidden during play, so there is no kind. */
export interface PieceRef {
	id: number;
	owner: Player;
}

export interface CombatReport {
	attacker: PieceRef;
	defender: PieceRef;
	outcome: Outcome;
}

export interface MoveReport {
	mover: Player;
	piece_id: number;
	from: Pos;
	to: Pos;
	combat: CombatReport | null;
}

export interface BoardPiece {
	pos: Pos;
	id: number;
	owner: Player;
	/** Null while the piece is hidden from the viewer: only your own pieces show until the game ends. */
	kind: PieceKind | null;
}

export interface CapturedPiece {
	id: number;
	owner: Player;
	kind: PieceKind | null;
}

export interface PerPlayer<T> {
	south: T;
	north: T;
}

export interface Placement {
	pos: Pos;
	kind: PieceKind;
}

export interface PoolEntry {
	kind: PieceKind;
	remaining: number;
}

export interface YourSetup {
	placements: Placement[];
	pool: PoolEntry[];
	no_immovables: Pos[];
}

export interface SetupView {
	ready: PerPlayer<boolean>;
	placed: PerPlayer<number>;
	yours: YourSetup | null;
}

/** The viewer's own Regiment (`your_flag` on the wire). It fights as the piece directly behind it, so the chart's Regiment column comes from `behind`. */
export interface YourFlag {
	pos: Pos;
	/** Null means nothing stands behind the Regiment, so it loses any fight. */
	behind: PieceKind | null;
}

export interface PlayerView {
	viewer: Player | null;
	phase: Phase;
	rules: RuleSet;
	turn: Player | null;
	first: Player | null;
	ply: number;
	idle_plies: number;
	pieces: BoardPiece[];
	captured: PerPlayer<CapturedPiece[]>;
	legal_moves: Move[];
	last_move: MoveReport | null;
	/** The move before `last_move`; how a player learns how their own last fight ended. */
	prior_move: MoveReport | null;
	/** Absent for spectators and once the Regiment is lost. */
	your_flag: YourFlag | null;
	result: GameResult | null;
	setup: SetupView | null;
}

export type Action =
	| { type: 'move'; player: Player; mv: Move }
	| { type: 'resign'; player: Player }
	| { type: 'timeout'; player: Player };

export interface LayoutEntry {
	id: number;
	pos: Pos;
	kind: PieceKind;
}

export interface GameRecord {
	rules: RuleSet;
	first: Player;
	layouts: PerPlayer<LayoutEntry[]>;
	actions: Action[];
}

export type Difficulty = 'recruit' | 'sergeant' | 'commander' | 'general';
export const DIFFICULTIES: readonly Difficulty[] = ['recruit', 'sergeant', 'commander', 'general'];

export type RulesStatus = 'unconfirmed' | 'confirmed';

export interface BuildInfo {
	name: string;
	version: string;
	rules_status: RulesStatus;
}

export interface CombatChart {
	kinds: PieceKind[];
	/** Only movable pieces attack. A null result is the Regiment column, which depends on the layout. */
	rows: { attacker: PieceKind; results: (Outcome | null)[] }[];
}

export interface MatchStats {
	games: number;
	a_wins: number;
	b_wins: number;
	draws: number;
	average_plies: number;
	first_player_wins: number;
	reasons: Partial<Record<EndReason | 'ply_cap', number>>;
}

export type EngineErrorCode =
	| 'wrong_phase'
	| 'not_your_turn'
	| 'already_ready'
	| 'outside_your_half'
	| 'cell_occupied'
	| 'pool_empty'
	| 'immovable_on_bridge_front'
	| 'needs_mobile_piece'
	| 'setup_incomplete'
	| 'no_piece_there'
	| 'not_your_piece'
	| 'illegal_move'
	| 'invalid_layout'
	| 'bad_input'
	| 'serialize';
