import { describe, expect, it } from 'vitest';
import { ROSTER } from './pieces';
import { inventory, kindsFor, previewState } from './preview';
import type { DsKind, Player } from './engine/types';

const SIDES: Player[] = ['south', 'north'];

describe('the army roster', () => {
	it('matches the DS inventory: 23 pieces, two Engineers', () => {
		expect(ROSTER).toEqual({
			general: 1,
			lt_general: 1,
			major_general: 1,
			colonel: 1,
			lt_colonel: 1,
			major: 1,
			captain: 2,
			first_lieutenant: 2,
			second_lieutenant: 2,
			airplane: 2,
			tank: 2,
			cavalry: 1,
			engineer: 2,
			spy: 1,
			mine: 2,
			flag: 1
		});
		expect(kindsFor()).toHaveLength(23);
	});
});

describe('the sample position', () => {
	it('never implies a different starting inventory than the roster', () => {
		for (let seed = 1; seed <= 200; seed++) {
			const state = previewState(seed);
			for (const side of SIDES) {
				const rows = inventory(state, side);
				for (const row of rows) {
					expect(row.onBoard + row.lost, `seed ${seed} ${side} ${row.kind}`).toBe(ROSTER[row.kind as DsKind]);
				}
				expect(rows.reduce((sum, row) => sum + row.onBoard + row.lost, 0)).toBe(23);
			}
		}
	});

	it('keeps every piece in exactly one place', () => {
		const state = previewState(7);
		const everyone = [...state.pieces, ...state.captured.south, ...state.captured.north];
		expect(new Set(everyone.map((piece) => piece.id)).size).toBe(46);
	});
});
