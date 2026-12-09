import type { EndReason, GameResult, Player } from '#lib/engine/types.ts';
import type { SessionNames } from './types';

export interface ResultText {
	/** "You won", "Computer won", "Draw". */
	headline: string;
	/** Why the game ended, in a sentence. */
	reason: string;
	/** Whether the person at the screen won, lost or drew; `null` for a spectator or pass-and-play. */
	outcome: 'win' | 'loss' | 'draw' | null;
}

const WHY: Record<EndReason, (winner: string, loser: string) => string> = {
	headquarters_entered: (winner) => `${winner} moved a senior officer into the base camp.`,
	flag_captured: (winner, loser) => `${winner} captured ${loser}'s Flag.`,
	no_pieces: (winner, loser) => `${winner} captured every piece ${loser} had.`,
	no_moves: (_winner, loser) => `${loser} had no piece left that could move.`,
	resigned: (_winner, loser) => `${loser} resigned.`,
	timeout: (_winner, loser) => `${loser} ran out of time.`,
	idle_limit: () => 'No piece was taken for too many moves in a row, so the game is a draw.',
	mutual_annihilation: () => 'Both sides lost their last pieces together. It is a draw and counts as a loss for both.'
};

/** Words for a finished game, from the point of view of whoever is at the screen. */
export function resultText(
	result: GameResult,
	viewer: Player | null,
	names: SessionNames,
	pairing: 'bot' | 'hotseat' | 'online'
): ResultText {
	const winner = result.winner;
	const loser: Player | null = winner === null ? null : winner === 'south' ? 'north' : 'south';
	const personal = pairing !== 'hotseat' && viewer !== null;
	const call = (seat: Player) => (personal && seat === viewer ? 'You' : names[seat]);
	const why = WHY[result.reason](winner ? call(winner) : '', loser ? call(loser) : '');
	if (winner === null) return { headline: 'Draw', reason: why, outcome: 'draw' };
	return {
		headline: `${call(winner)} won`,
		reason: why,
		outcome: personal ? (winner === viewer ? 'win' : 'loss') : null
	};
}
