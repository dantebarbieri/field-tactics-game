import type { Player, Variant } from './engine/types';

/**
 * Army colors are a display choice, never a rule: a seat (`south` or `north`)
 * stays the player's identity everywhere in the engine, the records and the
 * protocol. Only the paint changes.
 *
 * - `viewer`: the DS look. The viewer's own army is red, the opponent's blue,
 *   whoever is to move. Without a player to look from (a spectator, a replay)
 *   the armies keep their fixed colors so each one stays easy to follow.
 * - `fixed`: each seat always has its own color (South blue, North red).
 */
export type ColorMode = 'viewer' | 'fixed';

export const COLOR_MODES: readonly { id: ColorMode; label: string; blurb: string }[] = [
	{ id: 'viewer', label: 'Mine red', blurb: 'Your army is red and your opponent is blue, as in the DS game.' },
	{ id: 'fixed', label: 'Fixed armies', blurb: 'South is always blue and North is always red.' }
];

export const DEFAULT_COLOR_MODE: ColorMode = 'viewer';

export function isColorMode(value: unknown): value is ColorMode {
	return value === 'viewer' || value === 'fixed';
}

/**
 * Which paint box to use. `TEAM` (themes.ts) and the 3D model builders are
 * keyed by the seat that owns each color when armies are fixed, so `south` is
 * the blue paint and `north` the red one. It is a paint, not a seat: never
 * compare it with an owner.
 */
export type Paint = Player;

export const BLUE: Paint = 'south';
export const RED: Paint = 'north';

export function paintName(paint: Paint): 'Blue' | 'Red' {
	return paint === BLUE ? 'Blue' : 'Red';
}

/**
 * The paint for `owner`'s pieces as seen by `viewer` (`null` when there is no player).
 * Stratego always keeps its own armies, Red (South, who moves first) and Blue (North), so the
 * color mode only applies to Field Tactics.
 */
export function paintFor(
	owner: Player,
	viewer: Player | null | undefined,
	mode: ColorMode,
	game: Variant = 'field_tactics'
): Paint {
	if (game === 'stratego') return owner === 'south' ? RED : BLUE;
	if (mode === 'viewer' && viewer) return owner === viewer ? RED : BLUE;
	return owner === 'south' ? BLUE : RED;
}

/** "Red" or "Blue", for labels that must not rely on color alone. */
export function colorName(
	owner: Player,
	viewer: Player | null | undefined,
	mode: ColorMode,
	game: Variant = 'field_tactics'
): 'Blue' | 'Red' {
	return paintName(paintFor(owner, viewer, mode, game));
}
