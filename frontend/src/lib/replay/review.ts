import type { AccountsClient } from '@danteb/accounts-client';
import type { Outcome, PieceKind, Player, Variant } from '../engine/types';
import { pieceName } from '../pieces';
import { geometryFor } from '../geometry';

interface Candidate {
	rank: PieceKind | null;
	reply_cost: number;
	from: [number, number];
	to: [number, number];
	score: number;
	fight: [number, number, number] | null;
	safety_gain: number | null;
}

export interface Decision {
	step: number;
	player: Player;
	choices: number;
	played: Candidate;
	alternative: Candidate;
	quality: number;
	outcome: Outcome | null;
}

export function describe(move: Candidate, variant: Variant, player: Player) {
	const { cellName } = geometryFor(variant);
	const cell = ([row, col]: [number, number]) => cellName({ row, col });
	const path = `${pieceName(move.rank)} ${cell(move.from)} → ${cell(move.to)}`;
	const gain = Math.round(100 * (move.safety_gain ?? 0));
	const progress = (move.to[0] - move.from[0]) * (player === 'south' ? -1 : 1);
	let reason = progress > 0 ? 'advances' : progress < 0 ? 'retreats' : 'moves sideways';
	if (gain) reason = `${gain > 0 ? 'cuts' : 'raises'} adjacent capture risk by ${Math.abs(gain)} percentage points`;
	if (move.fight) {
		const [win, trade, loss] = move.fight.map(p => Math.round(p * 100));
		reason = `attacks · ${win}% win, ${trade}% exchange, ${loss}% loss`;
	}
	if (move.reply_cost >= 0.1) reason += `; a capture reply costs ${move.reply_cost.toFixed(1)} points on average`;
	return `${path} ${reason} (${move.score.toFixed(1)} points)`;
}

const outcomes = {
	attacker_wins: [0, 'attacker won'], both_removed: [1, 'both removed'], defender_wins: [2, 'defender won']
} as const;

export function surprise(row: Decision) {
	if (!row.played.fight || !row.outcome) return null;
	const [index, result] = outcomes[row.outcome];
	if (row.played.fight[index] >= 0.99999) return null;
	return { result, probability: row.played.fight[index] };
}

export function verdict(row: Decision) {
	const gap = row.alternative.score - row.played.score;
	if (gap <= 0) return 'Top choice';
	if (gap < 1) return 'Close call';
	return `Missed ${gap.toFixed(1)} points`;
}

export interface Estimate { rating: number; lower: number; upper: number }

// Mean game quality, calibrated bot Elo, between-game standard deviation.
// Reproduce with field-tactics-core/examples/review_calibration.rs.
const scale: Record<Variant, [number, number, number][]> = {
	stratego: [[0.80818, 1244, 0.04170], [0.94379, 1500, 0.01277], [0.99542, 1635, 0.00173]],
	field_tactics: [[0.46632, 1240, 0.11688], [0.67676, 1395, 0.08420], [0.76168, 1500, 0.09457], [0.80215, 1518, 0.08039]]
};

export function estimate(variant: Variant, rows: Pick<Decision, 'quality'>[]): Estimate | null {
	const anchors = scale[variant];
	if (rows.length < 15 || anchors.length < 2) return null;
	const mean = rows.reduce((sum, r) => sum + r.quality, 0) / rows.length;
	const first = anchors[0];
	const last = anchors[anchors.length - 1];
	if (!Number.isFinite(mean) || mean < first[0] - 2 * first[2] || mean > last[0] + 2 * last[2]) return null;
	const hi = anchors.findIndex(a => a[0] >= mean);
	const i = hi < 0 ? anchors.length - 1 : Math.max(1, hi);
	const [x, low, sd] = anchors[i - 1];
	const [y, high, nextSd] = anchors[i];
	const slope = (high - low) / (y - x);
	const rating = Math.round(Math.max(low, Math.min(high, low + slope * (mean - x))));
	// A sensitivity band, not a confidence interval. Allow extra scatter for short games.
	const spread = Math.max(sd, nextSd, Math.sqrt(rows.reduce((sum, r) => sum + (r.quality - mean) ** 2, 0) / (rows.length * (rows.length - 1))));
	const margin = Math.ceil(Math.max(100, 2 * slope * spread) + 300 / Math.sqrt(rows.length));
	return { rating, lower: rating - margin, upper: rating + margin };
}

/** Only a server-backed match id and the authenticated player's summary cross this boundary. */
export async function saveReview(client: Pick<AccountsClient, 'api'>, ref: string, owner: Player, decisions: number, estimate: Estimate) {
	const match = /^([\da-f]{8})([\da-f]{4})([\da-f]{4})([\da-f]{4})([\da-f]{12})$/i.exec(ref);
	const id = match ? match.slice(1).join('-') : ref;
	if (!/^[\da-f]{8}(-[\da-f]{4}){3}-[\da-f]{12}$/i.test(id) || decisions < 15) return;
	const body = JSON.stringify({ seat: owner === 'south' ? 0 : 1, version: 'stratego.1', decisions, ...estimate });
	try {
		// This path is relative to the accounts API, which supplies its own base.
		await client.api(`/v1/me/reviews/stratego/${id}`, { method: 'PUT', body });
	} catch { /* Reviews also work offline and with older accounts servers. */ }
}
