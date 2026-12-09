import { describe, expect, it } from 'vitest';
import { colourName, isColourMode, paintFor, paintName } from './colours';
import type { Player } from './engine/types';

const SEATS: Player[] = ['south', 'north'];

describe('army colours', () => {
	it('paints the viewer red and the opponent blue whoever the viewer is', () => {
		for (const viewer of SEATS) {
			const opponent: Player = viewer === 'south' ? 'north' : 'south';
			expect(colourName(viewer, viewer, 'viewer')).toBe('Red');
			expect(colourName(opponent, viewer, 'viewer')).toBe('Blue');
		}
	});

	it('keeps each seat on its own colour when armies are fixed', () => {
		for (const viewer of [...SEATS, null]) {
			expect(colourName('south', viewer, 'fixed')).toBe('Blue');
			expect(colourName('north', viewer, 'fixed')).toBe('Red');
		}
	});

	it('uses the fixed colours for a spectator even in viewer mode', () => {
		expect(colourName('south', null, 'viewer')).toBe('Blue');
		expect(colourName('north', undefined, 'viewer')).toBe('Red');
	});

	it('always gives the two armies different paints', () => {
		for (const mode of ['viewer', 'fixed'] as const) {
			for (const viewer of [...SEATS, null]) {
				expect(paintFor('south', viewer, mode)).not.toBe(paintFor('north', viewer, mode));
			}
		}
	});

	it('names paints and recognises saved modes', () => {
		expect(paintName(paintFor('south', null, 'fixed'))).toBe('Blue');
		expect(isColourMode('viewer')).toBe(true);
		expect(isColourMode('fixed')).toBe(true);
		expect(isColourMode('turn')).toBe(false);
		expect(isColourMode(null)).toBe(false);
	});
});
