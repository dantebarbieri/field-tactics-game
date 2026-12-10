import { describe, expect, it } from 'vitest';
import type { PieceKind } from '#lib/engine/types.ts';
import type { StampEvent } from '#lib/play/types.ts';
import { accuracy, judge, stampsAt } from './stamps';

const log: StampEvent[] = [
	{ ply: 0, id: 1, kind: 'flag' },
	{ ply: 3, id: 2, kind: 'mine' },
	{ ply: 5, id: 1, kind: null },
	{ ply: 6, id: 2, kind: 'spy' }
];

describe('stamps in a replay', () => {
	it('shows the stamps in place at each point', () => {
		expect(stampsAt(log, 0)).toEqual({ 1: 'flag' });
		expect(stampsAt(log, 4)).toEqual({ 1: 'flag', 2: 'mine' });
		expect(stampsAt(log, 5)).toEqual({ 2: 'mine' });
		expect(stampsAt(log, 99)).toEqual({ 2: 'spy' });
		expect(stampsAt([], 3)).toEqual({});
	});

	it('judges a stamp against the truth and what was known', () => {
		expect(judge('flag', 'flag', ['mine'])).toBe('right');
		expect(judge('flag', 'mine', ['flag', 'mine'])).toBe('possible');
		expect(judge('flag', 'mine', undefined)).toBe('possible');
		expect(judge('flag', 'mine', ['mine', 'spy'])).toBe('ruled');
	});

	it('sums up a game, judging each stamp when it went on', () => {
		const truth = new Map([
			[1, 'flag' as const],
			[2, 'spy' as const]
		]);
		const hintsAt = (ply: number): Record<number, PieceKind[]> => (ply >= 3 ? { 2: ['spy' as const, 'general' as const] } : {});
		expect(accuracy(log, truth, hintsAt)).toEqual({ placed: 3, right: 2, possible: 0, ruled: 1 });
	});
});
