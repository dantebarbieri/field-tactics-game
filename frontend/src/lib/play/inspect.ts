import type { PieceKind, Player, PlayerView, Pos } from '#lib/engine/types.ts';
import { geometryFor, samePos } from '#lib/geometry.ts';
import { movementText, pieceName, rosterFor, roleText } from '#lib/pieces.ts';
import { describePiece } from './frames';

export interface CellInfo {
	pos: Pos;
	/** Where the cell is, for a screen reader moving a cursor across the board (`c4`, `North base camp`). */
	place: string;
	id: number | null;
	owner: Player | null;
	/** The viewer's own piece. */
	mine: boolean;
	/** An identity the view actually shows: your own piece, or any piece once the game is over. */
	kind: PieceKind | null;
	/** The viewer's private guess on a hidden enemy piece. It never counts as an identity. */
	stamp: PieceKind | null;
	/** What a tooltip says. Names an identity only when `kind` is known. */
	title: string;
	/** One or two sentences for the info card. */
	detail: string;
}

const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** What the viewer may be told about one cell, built from the view and their own stamps only. */
export function inspectCell(view: PlayerView, stamps: Record<number, PieceKind>, at: Pos): CellInfo {
	const geometry = geometryFor(view.variant);
	const pos = geometry.canonical(at);
	const place = geometry.cellName(pos);
	const piece = view.pieces.find((entry) => samePos(entry.pos, pos));
	if (!piece) {
		return { pos, place, id: null, owner: null, mine: false, kind: null, stamp: null, title: 'Empty cell', detail: '' };
	}

	const viewer = view.viewer;
	const mine = viewer !== null && piece.owner === viewer;
	const kind = piece.kind;
	const stamp = !kind && !mine ? (stamps[piece.id] ?? null) : null;

	if (kind) {
		const who = sentence(describePiece(viewer, piece.owner, kind, view.variant));
		let detail = `${roleText(kind)} ${movementText(kind, view.rules)}`;
		if (kind === 'flag' && mine && view.your_flag) {
			const behind = view.your_flag.behind;
			detail += ` Right now it fights as ${behind ? `your ${pieceName(behind)}` : 'nothing, so it loses to anything'}.`;
		}
		return { pos, place, id: piece.id, owner: piece.owner, mine, kind, stamp: null, title: who, detail };
	}

	const base = sentence(describePiece(viewer, piece.owner, null, view.variant));
	if (stamp) {
		return {
			pos,
			place,
			id: piece.id,
			owner: piece.owner,
			mine,
			kind: null,
			stamp,
			title: `${base}, stamped ${pieceName(stamp)} (your guess)`,
			detail: 'Its identity is still hidden. The stamp is your private note: it changes nothing in the game and the other player never sees it.'
		};
	}
	return {
		pos,
		place,
		id: piece.id,
		owner: piece.owner,
		mine,
		kind: null,
		stamp: null,
		title: `${base}, identity hidden`,
		detail: 'Its rank stays hidden until the game ends. You can stamp it with a guess.'
	};
}

/**
 * How many of each rank the enemy still has, by the starting roster less what you have seen
 * captured. Pieces taken while captured pieces are hidden are not counted, so this is an upper bound then.
 */
export function enemyLeft(view: PlayerView, viewer: Player | null): Partial<Record<PieceKind, number>> {
	const left: Partial<Record<PieceKind, number>> = { ...rosterFor(view.variant) };
	if (viewer === null) return left;
	const enemy: Player = viewer === 'south' ? 'north' : 'south';
	for (const piece of view.captured[enemy]) {
		if (piece.kind) left[piece.kind] = Math.max(0, (left[piece.kind] ?? 0) - 1);
	}
	return left;
}

/** How many hidden enemy pieces carry each stamp. */
export function stampCounts(stamps: Record<number, PieceKind>, view: PlayerView): Partial<Record<PieceKind, number>> {
	const live = new Set(view.pieces.filter((piece) => piece.kind === null).map((piece) => piece.id));
	const counts: Partial<Record<PieceKind, number>> = {};
	for (const [id, kind] of Object.entries(stamps)) {
		if (!live.has(Number(id))) continue;
		counts[kind] = (counts[kind] ?? 0) + 1;
	}
	return counts;
}
