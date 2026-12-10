// Hand-written mirrors of the JSON the rules core produces. The Rust types are
// the source of truth; `engine.test.ts` exercises the real WASM build so any
// drift shows up as a failing test.

export type Player = 'south' | 'north';
export type Viewer = Player | 'spectator' | 'all';

export const PLAYERS: readonly Player[] = ['south', 'north'];

export function opponent(player: Player): Player {
	return player === 'south' ? 'north' : 'south';
}

/** The two games this page can play. Field Tactics is the original; Stratego is the separate classic 40-piece mode. */
export type Variant = 'field_tactics' | 'stratego';
export const VARIANTS: readonly Variant[] = ['field_tactics', 'stratego'];

export type DsKind =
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

/** Classic Stratego pieces. The `st_` prefix keeps them apart from Field Tactics kinds on the wire. */
export type StKind =
	| 'st_marshal'
	| 'st_general'
	| 'st_colonel'
	| 'st_major'
	| 'st_captain'
	| 'st_lieutenant'
	| 'st_sergeant'
	| 'st_miner'
	| 'st_scout'
	| 'st_spy'
	| 'st_bomb'
	| 'st_flag';

export type PieceKind = DsKind | StKind;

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
	'headquarters_entered' | 'no_pieces' | 'no_moves' | 'resigned' | 'timeout' | 'idle_limit' | 'mutual_annihilation' | 'flag_captured';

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

/** The only Stratego setting: after this many plies without a fight the game is a draw. Null, the default, means no automatic draw. */
export interface StrategoRuleSet {
	idle_plies_draw: number | null;
}

export type AnyRuleSet = RuleSet | StrategoRuleSet;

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

/** A piece whose rank a fight made public (Stratego only). Both ranks are named, whoever wins. */
export interface RevealedPiece {
	id: number;
	owner: Player;
	kind: PieceKind;
}

export interface MoveReport {
	mover: Player;
	piece_id: number;
	from: Pos;
	to: Pos;
	combat: CombatReport | null;
	/** Stratego only: the ranks this move made public. The pieces go back to being unknown afterwards. */
	revealed?: RevealedPiece[];
}

/** The kinds a hidden piece could still be, by the hint engine. One kind means it is worked out. */
export interface PieceHint {
	id: number;
	owner: Player;
	kinds: PieceKind[];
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
	variant: Variant;
	viewer: Player | null;
	phase: Phase;
	rules: AnyRuleSet;
	turn: Player | null;
	first: Player | null;
	ply: number;
	idle_plies: number;
	pieces: BoardPiece[];
	captured: PerPlayer<CapturedPiece[]>;
	legal_moves: Move[];
	/** Stratego only: moves barred just by the three-in-a-row rule. Empty unless it is your turn. */
	repeat_banned?: Move[];
	last_move: MoveReport | null;
	/** The move before `last_move`; how a player learns how their own last fight ended. */
	prior_move: MoveReport | null;
	/** Field Tactics only. Absent for spectators and once the Regiment is lost. */
	your_flag?: YourFlag | null;
	result: GameResult | null;
	setup: SetupView | null;
}

export type Action = { type: 'move'; player: Player; mv: Move } | { type: 'resign'; player: Player } | { type: 'timeout'; player: Player };

export interface LayoutEntry {
	id: number;
	pos: Pos;
	kind: PieceKind;
}

export interface GameRecord {
	/** Saved Field Tactics games from before the Stratego mode have no variant. */
	variant?: Variant;
	rules: AnyRuleSet;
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

export interface RosterEntry {
	kind: PieceKind;
	count: number;
	/** Stratego only: 10 is the Marshal, 1 the Spy. Bombs and the Flag have no rank. */
	rank?: number;
}

export interface CombatChart {
	variant: Variant;
	kinds: PieceKind[];
	/** Only movable pieces attack. A null result is the Field Tactics Regiment column, which depends on the layout. */
	rows: { attacker: PieceKind; results: (Outcome | null)[] }[];
	/** The starting army, in the order the pool lists it. */
	roster: RosterEntry[];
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
	| 'off_board'
	| 'unknown_piece'
	| 'repeated_move'
	| 'bad_input'
	| 'serialize';
