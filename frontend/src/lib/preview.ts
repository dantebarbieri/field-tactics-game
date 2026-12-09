import { ROSTER } from './pieces';
import { geometryFor, posKey } from './geometry';
import type { DsKind, Pos, Player, PieceKind } from './engine/types';

// The theme preview shows a Field Tactics position; Stratego has no preview fixture.
const ds = geometryFor('field_tactics');
const ROWS = ds.rows;

export interface PreviewPiece {
	id: number;
	owner: Player;
	kind: PieceKind;
	pos: Pos;
}

export interface PreviewState {
	pieces: PreviewPiece[];
	/** Pieces taken off the board, by the side that lost them. */
	captured: Record<Player, PreviewPiece[]>;
	lastMove: { from: Pos; to: Pos; mover: number; outcome: 'attacker_wins' | 'defender_wins' | 'both_removed' };
}

/** Small deterministic generator so every screenshot shows the same layout. */
export function mulberry32(seed: number): () => number {
	let a = seed >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = a;
		t = Math.imul(t ^ (t >>> 15), t | 1);
		t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

function shuffle<T>(items: T[], rand: () => number): T[] {
	const copy = [...items];
	for (let i = copy.length - 1; i > 0; i--) {
		const j = Math.floor(rand() * (i + 1));
		[copy[i], copy[j]] = [copy[j], copy[i]];
	}
	return copy;
}

/** The cells of one side's four rows. The headquarters counts once, so there are 23. */
export function halfBoard(player: Player): Pos[] {
	return ds.allCells().filter((pos) => ds.ownsRow(player, pos.row));
}

/** Mines and the Flag may not start on the two cells in front of the bridges. */
function isBridgeFront(pos: Pos, player: Player): boolean {
	const frontRow = player === 'south' ? ROWS / 2 : ROWS / 2 - 1;
	return pos.row === frontRow && (pos.col === 1 || pos.col === 4);
}

export function kindsFor(): PieceKind[] {
	return (Object.keys(ROSTER) as DsKind[]).flatMap((kind) => Array<PieceKind>(ROSTER[kind]).fill(kind));
}

/** A random full setup for one side that respects the bridge-front restriction. */
export function randomSetup(player: Player, rand: () => number, firstId: number): PreviewPiece[] {
	const cells = shuffle(halfBoard(player), rand);
	const immovable = kindsFor().filter((kind) => kind === 'mine' || kind === 'flag');
	const movable = shuffle(
		kindsFor().filter((kind) => kind !== 'mine' && kind !== 'flag'),
		rand
	);
	const pieces: PreviewPiece[] = [];
	let id = firstId;
	for (const kind of immovable) {
		const index = cells.findIndex((pos) => !isBridgeFront(pos, player));
		pieces.push({ id: id++, owner: player, kind, pos: cells.splice(index, 1)[0] });
	}
	for (const kind of movable) {
		pieces.push({ id: id++, owner: player, kind, pos: cells.shift()! });
	}
	return pieces;
}

/** One line of a side's army sheet: how many it started with and where they are now. */
export interface InventoryRow {
	kind: PieceKind;
	start: number;
	onBoard: number;
	lost: number;
}

/**
 * Reconciles a position against the starting roster, so on-board plus lost
 * always add up to what each side began with.
 */
export function inventory(state: PreviewState, player: Player): InventoryRow[] {
	return (Object.keys(ROSTER) as DsKind[]).map((kind) => ({
		kind,
		start: ROSTER[kind],
		onBoard: state.pieces.filter((piece) => piece.owner === player && piece.kind === kind).length,
		lost: state.captured[player].filter((piece) => piece.kind === kind).length
	}));
}

/**
 * A believable mid-game snapshot: both armies are dealt at random, a few pieces
 * have been lost on each side, and South's last move captured a North piece.
 * Every piece is either on the board or in `captured`, never both and never neither.
 */
export function previewState(seed = 7): PreviewState {
	const rand = mulberry32(seed);
	const south = randomSetup('south', rand, 0);
	const north = randomSetup('north', rand, 100);
	const at = (pieces: PreviewPiece[], row: number, col: number) =>
		pieces.find((piece) => posKey(piece.pos) === posKey({ row, col }))!;

	// South's piece on b4 crossed the bridge and took North's piece on b5.
	const mover = at(south, 4, 1);
	const victim = at(north, 3, 1);
	const from = { ...mover.pos };
	const to = { ...victim.pos };
	mover.pos = { ...to };

	const lostSouth = shuffle(
		south.filter((piece) => piece !== mover && piece.kind !== 'flag' && piece.pos.row !== 4),
		rand
	).slice(0, 2);
	const lostNorth = [
		victim,
		...shuffle(
			north.filter((piece) => piece !== victim && piece.kind !== 'flag' && piece.pos.row !== 3),
			rand
		).slice(0, 3)
	];
	const gone = new Set([...lostSouth, ...lostNorth]);

	return {
		pieces: [...south, ...north].filter((piece) => !gone.has(piece)),
		captured: { south: lostSouth, north: lostNorth },
		lastMove: { from, to: ds.canonical(to), mover: mover.id, outcome: 'attacker_wins' }
	};
}
