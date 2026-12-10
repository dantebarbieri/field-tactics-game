// Your stamps, looked at again after the game: which guesses the facts at the time allowed, and
// which were right. Pure functions; the replay page supplies the hints and the true ranks.

import type { PieceKind } from '#lib/engine/types.ts';
import type { StampEvent } from '#lib/play/types.ts';

/**
 * - `right`: the stamp named the piece's true rank.
 * - `possible`: wrong, but nothing you could see at the time ruled it out.
 * - `ruled`: what you had already seen showed it could not be that rank.
 */
export type Verdict = 'right' | 'possible' | 'ruled';

/** The stamps in place once `ply` moves had been played, by piece id. */
export function stampsAt(log: readonly StampEvent[], ply: number): Record<number, PieceKind> {
	const out: Record<number, PieceKind> = {};
	for (const event of log) {
		if (event.ply > ply) break;
		if (event.kind) out[event.id] = event.kind;
		else delete out[event.id];
	}
	return out;
}

/** `possible` is what the hints allowed for the piece then; `undefined` when they said nothing. */
export function judge(kind: PieceKind, truth: PieceKind | undefined, possible: readonly PieceKind[] | undefined): Verdict {
	if (truth === kind) return 'right';
	if (possible && !possible.includes(kind)) return 'ruled';
	return 'possible';
}

export interface Accuracy {
	/** Stamps put on (or changed to a new rank), each judged when it was put on. */
	placed: number;
	right: number;
	possible: number;
	ruled: number;
}

/** Judges every stamp as it was put on, with the hints for the position then. */
export function accuracy(
	log: readonly StampEvent[],
	truth: ReadonlyMap<number, PieceKind>,
	hintsAt: (ply: number) => Readonly<Record<number, readonly PieceKind[]>>
): Accuracy {
	const out: Accuracy = { placed: 0, right: 0, possible: 0, ruled: 0 };
	for (const event of log) {
		if (!event.kind) continue;
		out.placed++;
		out[judge(event.kind, truth.get(event.id), hintsAt(event.ply)[event.id])]++;
	}
	return out;
}

export const VERDICT_TEXT: Record<Verdict, string> = {
	right: 'Right',
	possible: 'Possible, but wrong',
	ruled: 'Already ruled out'
};
