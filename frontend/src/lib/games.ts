// The playable games, in the words the menus use. The site is called Stratego; it offers two
// separate modes: Field Tactics (the DS-style game) and Classic Stratego (the 40-piece game).
// Their rules never mix.

import { VARIANTS, type Variant } from './engine/types';

/** The portal that lists every game, at the root of the shared host. */
export const ALL_GAMES_URL = '/';

export interface GameInfo {
	id: Variant;
	label: string;
	blurb: string;
	/** The line under the title on the menu. */
	lede: string;
	/** What the "play the computer" card says. */
	computer: string;
}

export const GAMES: readonly GameInfo[] = [
	{
		id: 'field_tactics',
		label: 'Field Tactics',
		blurb: 'DS-style rules: 8 × 6 board, a river, two bridges and 23 pieces a side.',
		lede: 'Field Tactics: two armies, a river and two bridges. You can see your pieces; your opponent’s stay face-down. Break through to the enemy base camp with one of your six senior officers.',
		computer: 'Four strengths, from Recruit to General.'
	},
	{
		id: 'stratego',
		label: 'Classic Stratego',
		blurb: 'Hasbro’s 1999 rules: 10 × 10 board, two lakes and 40 pieces a side.',
		lede: 'Classic Stratego: the game of hidden armies. Red moves first. Find the enemy Flag, avoid the Bombs and keep your Marshal safe from the Spy.',
		computer: 'Four strengths, from Recruit to General.'
	}
];

export function isVariant(value: unknown): value is Variant {
	return typeof value === 'string' && (VARIANTS as readonly string[]).includes(value);
}

export function gameInfo(game: Variant): GameInfo {
	return GAMES.find((entry) => entry.id === game) ?? GAMES[0];
}
