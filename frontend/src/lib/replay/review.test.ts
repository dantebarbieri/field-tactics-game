import { describe, expect, it, vi } from 'vitest';
import { describe as explain, estimate, saveReview, surprise, verdict, type Decision } from './review';

const decision: Decision = {
	step: 3, player: 'north', choices: 5, outcome: 'defender_wins', quality: 1,
	played: { rank: 'st_miner', reply_cost: 0, from: [2, 3], to: [3, 3], score: 25, fight: [0.8, 0.1, 0.1], safety_gain: null },
	alternative: { rank: 'st_spy', reply_cost: 0, from: [3, 1], to: [4, 1], score: 8, fight: null, safety_gain: 0.2 }
};

describe('review', () => {
	it('distinguishes a sound attack with a surprising loss from a poor choice', () => {
		expect(surprise(decision)).toEqual({ result: 'defender won', probability: 0.1 });
		expect(verdict(decision)).toBe('Top choice');
		expect(verdict({ ...decision, played: decision.alternative, alternative: decision.played })).toContain('Missed 17');
		expect(explain(decision.played, 'stratego', 'north')).toContain('80% win');
		expect(explain(decision.alternative, 'stratego', 'north')).toContain('cuts adjacent capture risk by 20');
		expect(surprise({ ...decision, played: { ...decision.played, fight: [0, 0, 1] } })).toBeNull();
	});

	it('abstains on short or out-of-scale games; reports uncertainty around calibrated decisions', () => {
		const sample = Array(15).fill({ quality: 0.94379 });
		expect(estimate('stratego', sample.slice(1))).toBeNull();
		expect(estimate('stratego', Array(45).fill({ quality: 0.1 }))).toBeNull();
		const short = estimate('stratego', sample)!;
		expect(short.rating).toBe(1500);
		expect(short.lower).toBeLessThan(1500);
		expect(short.upper).toBeGreaterThan(estimate('stratego', [...sample, ...sample])!.upper);
		expect(estimate('field_tactics', Array(30).fill({ quality: 0.67676 }))?.rating).toBe(1395);
		expect(estimate('field_tactics', Array(30).fill({ quality: 0.781915 }))?.rating).toBe(1509);
	});

	it('sends only versioned summary fields to private history and tolerates unavailable service', async () => {
		const api = vi.fn().mockRejectedValue(new Error('offline'));
		const score = { rating: 1400, lower: 1200, upper: 1600 };
		await saveReview({ api }, 'device', 'north', 19, score);
		await saveReview({ api }, 'a'.repeat(32), 'north', 14, score);
		expect(api).not.toHaveBeenCalled();
		await saveReview({ api }, 'a'.repeat(32), 'north', 19, score);
		expect(api).toHaveBeenCalledWith('/v1/me/reviews/stratego/aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', {
			method: 'PUT', body: JSON.stringify({ seat: 1, version: 'stratego.1', decisions: 19, ...score })
		});
	});
});
