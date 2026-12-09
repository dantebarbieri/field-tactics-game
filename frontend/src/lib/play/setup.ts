import type { PieceKind, Placement, Player, Pos } from '#lib/engine/types.ts';
import { geometryFor, posKey, samePos } from '#lib/geometry.ts';
import { gameOfKind, immovableFor } from '#lib/pieces.ts';

export type SetupStep = { op: 'remove'; pos: Pos } | { op: 'place'; kind: PieceKind; pos: Pos };

export type SetupPlan = { ok: true; steps: SetupStep[] } | { ok: false; reason: string };

export const isImmovable = (kind: PieceKind) => immovableFor(gameOfKind(kind)).includes(kind);

function pieceAt(placements: readonly Placement[], pos: Pos): Placement | undefined {
	return placements.find((placement) => samePos(placement.pos, pos));
}

/** Cells on `player`'s half where a piece of `kind` may be put down right now. */
export function placeableCells(
	player: Player,
	placements: readonly Placement[],
	restricted: readonly Pos[],
	kind: PieceKind
): Pos[] {
	const geometry = geometryFor(gameOfKind(kind));
	const blocked = new Set(restricted.map(posKey));
	return geometry
		.allCells()
		.filter(
			(cell) =>
				geometry.ownsRow(player, cell.row) &&
				!pieceAt(placements, cell) &&
				!(isImmovable(kind) && blocked.has(posKey(cell)))
		);
}

/**
 * Moving a piece during setup, or swapping two. The engine only has place and remove, so a
 * rearrangement is a short list of steps, checked here first so the player gets a reason
 * instead of a half-applied change.
 */
export function planRearrange(
	player: Player,
	placements: readonly Placement[],
	restricted: readonly Pos[],
	from: Pos,
	to: Pos
): SetupPlan {
	const moving = pieceAt(placements, from);
	if (!moving) return { ok: false, reason: 'There is no piece there to move.' };
	if (samePos(from, to)) return { ok: false, reason: 'That piece is already there.' };
	const geometry = geometryFor(gameOfKind(moving.kind));
	if (!geometry.ownsRow(player, to.row)) return { ok: false, reason: 'Pieces start on your own half of the board.' };

	const blocked = new Set(restricted.map(posKey));
	const mayStand = (kind: PieceKind, cell: Pos) => !(isImmovable(kind) && blocked.has(posKey(cell)));
	const other = pieceAt(placements, to);

	if (!mayStand(moving.kind, to)) {
		return { ok: false, reason: 'Mines and the Regiment cannot start on the cells in front of a bridge.' };
	}
	if (!other) {
		return {
			ok: true,
			steps: [
				{ op: 'remove', pos: from },
				{ op: 'place', kind: moving.kind, pos: to }
			]
		};
	}
	if (!mayStand(other.kind, from)) {
		return { ok: false, reason: 'That swap would put a Mine or the Regiment in front of a bridge.' };
	}
	return {
		ok: true,
		steps: [
			{ op: 'remove', pos: from },
			{ op: 'remove', pos: to },
			{ op: 'place', kind: moving.kind, pos: to },
			{ op: 'place', kind: other.kind, pos: from }
		]
	};
}

/** The steps that put the board back as it was, given the steps already applied. */
export function undoSteps(before: readonly Placement[], applied: readonly SetupStep[]): SetupStep[] {
	const touched = new Map<string, Pos>();
	for (const step of applied) touched.set(posKey(step.pos), step.pos);
	const steps: SetupStep[] = [];
	for (const pos of touched.values()) steps.push({ op: 'remove', pos });
	for (const pos of touched.values()) {
		const original = pieceAt(before, pos);
		if (original) steps.push({ op: 'place', kind: original.kind, pos });
	}
	return steps;
}
