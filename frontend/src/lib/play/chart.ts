import type { CombatChart, Outcome, PieceKind } from '#lib/engine/types.ts';

/**
 * The Regiment fights as the piece directly behind it, so its chart column is not fixed: it
 * copies that piece's column. With nothing behind it (or an enemy there), it loses to anything.
 */
export function regimentColumn(chart: CombatChart, behind: PieceKind | null | undefined): Outcome[] | null {
	if (behind === undefined) return null;
	if (behind === null) return chart.rows.map(() => 'attacker_wins');
	const column = chart.kinds.indexOf(behind);
	if (column < 0) return null;
	return chart.rows.map((row) => row.results[column] ?? 'attacker_wins');
}

export const OUTCOME_TEXT: Record<Outcome, { symbol: string; label: string }> = {
	attacker_wins: { symbol: '●', label: 'Attacker wins' },
	defender_wins: { symbol: '✕', label: 'Attacker loses' },
	both_removed: { symbol: '◆', label: 'Both removed' }
};

/** One chart cell, with the Regiment column filled from the layout (see `regimentColumn`). */
export function chartCell(chart: CombatChart, regiment: Outcome[] | null, row: number, column: number): Outcome | null {
	if (chart.kinds[column] === 'flag') return regiment ? (regiment[row] ?? null) : null;
	return chart.rows[row]?.results[column] ?? null;
}

export interface Matchups {
	/** Kinds the piece beats when it attacks. */
	wins: PieceKind[];
	/** Kinds that beat it when it attacks them. */
	loses: PieceKind[];
	/** Kinds it trades with: both are removed. */
	ties: PieceKind[];
}

/**
 * How `kind` fares attacking each kind of piece, read off the chart. A Regiment never attacks, so it
 * has no row and gets empty lists. Kinds whose outcome depends on the layout (the Regiment as a
 * target, when none is known) are left out.
 */
export function matchupsFor(chart: CombatChart, kind: PieceKind, behind: PieceKind | null | undefined): Matchups {
	const out: Matchups = { wins: [], loses: [], ties: [] };
	const row = chart.rows.findIndex((entry) => entry.attacker === kind);
	if (row < 0) return out;
	const regiment = regimentColumn(chart, behind);
	chart.kinds.forEach((target, column) => {
		const outcome = chartCell(chart, regiment, row, column);
		if (outcome === 'attacker_wins') out.wins.push(target);
		else if (outcome === 'defender_wins') out.loses.push(target);
		else if (outcome === 'both_removed') out.ties.push(target);
	});
	return out;
}
