import type { CombatChart, Outcome, PieceKind } from '$lib/engine/types';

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
