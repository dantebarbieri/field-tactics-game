import { describe, expect, it } from 'vitest';
import { colorName, isColorMode, paintFor, paintName } from './colors';
import type { Player } from './engine/types';

const SEATS: Player[] = ['south', 'north'];

describe('army colors', () => {
	it('paints the viewer red and the opponent blue whoever the viewer is', () => {
		for (const viewer of SEATS) {
			const opponent: Player = viewer === 'south' ? 'north' : 'south';
			expect(colorName(viewer, viewer, 'viewer')).toBe('Red');
			expect(colorName(opponent, viewer, 'viewer')).toBe('Blue');
		}
	});

	it('keeps each seat on its own color when armies are fixed', () => {
		for (const viewer of [...SEATS, null]) {
			expect(colorName('south', viewer, 'fixed')).toBe('Blue');
			expect(colorName('north', viewer, 'fixed')).toBe('Red');
		}
	});

	it('uses the fixed colors for a spectator even in viewer mode', () => {
		expect(colorName('south', null, 'viewer')).toBe('Blue');
		expect(colorName('north', undefined, 'viewer')).toBe('Red');
	});

	it('always gives the two armies different paints', () => {
		for (const mode of ['viewer', 'fixed'] as const) {
			for (const viewer of [...SEATS, null]) {
				expect(paintFor('south', viewer, mode)).not.toBe(paintFor('north', viewer, mode));
			}
		}
	});

	it('names paints and recognizes saved modes', () => {
		expect(paintName(paintFor('south', null, 'fixed'))).toBe('Blue');
		expect(isColorMode('viewer')).toBe(true);
		expect(isColorMode('fixed')).toBe(true);
		expect(isColorMode('turn')).toBe(false);
		expect(isColorMode(null)).toBe(false);
	});
});
