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
	| 'flag_captured'
	| 'headquarters_entered'
	| 'no_pieces'
	| 'no_moves'
	| 'resigned'
	| 'timeout'
	| 'idle_limit'
	| 'mutual_annihilation';

export type HqEntry = 'off' | 'top_six_officers' | 'any_movable_piece';

export interface VictoryRules {
	flag_capture_wins: boolean;
	hq_entry: HqEntry;
}

export interface RuleSet {
	engineer_long_move: boolean;
	flag_copies_piece_behind: boolean;
	winner_stays_revealed: boolean;
	victory: VictoryRules;
	idle_plies_draw: number | null;
	immovables_may_start_on_bridge_fronts: boolean;
}

export interface GameResult {
	winner: Player | null;
	reason: EndReason;
}

export type Outcome = 'attacker_wins' | 'defender_wins' | 'both_removed';

export interface PieceRef {
	id: number;
	owner: Player;
	kind: PieceKind;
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
	/** Absent while the piece is hidden from the viewer. */
	kind: PieceKind | null;
	revealed: boolean;
}

export interface CapturedPiece {
	id: number;
	owner: Player;
	kind: PieceKind | null;
	revealed: boolean;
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
	rows: { attacker: PieceKind; results: Outcome[] }[];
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
