import type { Player } from './engine/types';

export type ThemeId = 'minimal' | '2d' | '8bit' | '3d';

export interface ThemeInfo {
	id: ThemeId;
	label: string;
	blurb: string;
	/** Rendered with WebGL rather than SVG. */
	webgl: boolean;
}

/** Chess.com-style board styles. All art is original; nothing is taken from the DS game. */
export const THEMES: readonly ThemeInfo[] = [
	{ id: 'minimal', label: 'Minimal', blurb: 'Bold silhouettes and simple counters on paper or dark green.', webgl: false },
	{ id: '2d', label: 'Classic 2D', blurb: 'Painted miniatures and gold rank pins on a wood-framed board.', webgl: false },
	{ id: '8bit', label: '8-bit', blurb: 'Pixel troops, bright banners and rippling water with stepped animation.', webgl: false },
	{ id: '3d', label: '3D', blurb: 'A walnut board with brass trim. Drag to orbit or use the camera buttons.', webgl: true }
];

export function isThemeId(value: string | null | undefined): value is ThemeId {
	return THEMES.some((theme) => theme.id === value);
}

export interface VariantInfo {
	id: string;
	label: string;
	blurb: string;
}

/** How the pieces are drawn within each style. The 3D ids match `MODEL_SETS`. */
export const PIECE_VARIANTS: Record<ThemeId, readonly VariantInfo[]> = {
	minimal: [
		{ id: 'tile', label: 'Tile', blurb: 'Rounded counters with the same icons as the move list.' },
		{ id: 'disc', label: 'Disc', blurb: 'Round token, like a game counter.' },
		{ id: 'outline', label: 'Outline', blurb: 'Army colors on a dark tile with a bright rim.' }
	],
	'2d': [
		{ id: 'sticker', label: 'Sticker', blurb: 'Painted pieces with a white sticker outline.' },
		{ id: 'badge', label: 'Badge', blurb: 'Round enamel badges with gold rims.' }
	],
	'8bit': [
		{ id: 'plate', label: 'Plate', blurb: 'Pixel sprite on a bevelled team plate.' },
		{ id: 'bare', label: 'Bare sprite', blurb: 'Officers carry banners. Specialists stand on army-colored bases.' }
	],
	'3d': [
		{ id: 'toy', label: 'Toy soldiers', blurb: 'Round little soldiers with caps, plus a tank, a plane and a horse.' },
		{ id: 'block', label: 'Blocky voxel', blurb: 'Chunky cube characters.' },
		{ id: 'figure', label: 'Chess figurines', blurb: 'Turned pieces on round bases.' }
	]
};

/** Board colors and ground within each style. */
export const BOARD_PALETTES: Record<ThemeId, readonly VariantInfo[]> = {
	minimal: [
		{ id: 'night', label: 'Night', blurb: 'Dark green ground with pale lines.' },
		{ id: 'paper', label: 'Paper', blurb: 'Light ground with ink lines.' }
	],
	'2d': [
		{ id: 'meadow', label: 'Meadow', blurb: 'Bright grass and a blue river.' },
		{ id: 'autumn', label: 'Autumn', blurb: 'Golden grass and a cool river.' }
	],
	'8bit': [
		{ id: 'grass', label: 'Grass', blurb: 'Green pixel tiles.' },
		{ id: 'desert', label: 'Desert', blurb: 'Sandy pixel tiles.' }
	],
	'3d': [{ id: 'meadow', label: 'Meadow', blurb: 'Grass and a flowing river.' }]
};

export interface StyleChoice {
	piece: string;
	board: string;
}

export const DEFAULT_CHOICES: Record<ThemeId, StyleChoice> = {
	minimal: { piece: 'tile', board: 'paper' },
	'2d': { piece: 'sticker', board: 'meadow' },
	'8bit': { piece: 'bare', board: 'grass' },
	'3d': { piece: 'toy', board: 'meadow' }
};

/** A stored or requested choice, falling back to the default when it is unknown. */
export function resolveChoice(theme: ThemeId, piece?: string | null, board?: string | null): StyleChoice {
	const fallback = DEFAULT_CHOICES[theme];
	return {
		piece: PIECE_VARIANTS[theme].some((v) => v.id === piece) ? (piece as string) : fallback.piece,
		board: BOARD_PALETTES[theme].some((v) => v.id === board) ? (board as string) : fallback.board
	};
}

/** Team colors. North is warm and South is cool so the sides never rely on shape alone. */
export const TEAM: Record<Player, { main: string; dark: string; light: string; pixel: string }> = {
	south: { main: '#2f6fb0', dark: '#1d4572', light: '#6fa8e0', pixel: '#3b5dc9' },
	north: { main: '#c8553d', dark: '#8a3322', light: '#ee8d74', pixel: '#b13e53' }
};

/** The 16-color palette used by the 8-bit style (Sweetie 16, public domain by GrafxKid). */
export const PIXEL = {
	ink: '#f4f4f4',
	accent: '#ffcd75',
	cut: '#1a1c2c',
	grassA: '#38b764',
	grassB: '#3fc56f',
	soil: '#566c86',
	camp: '#c9a45c',
	waterDeep: '#3b5dc9',
	water: '#41a6f6',
	foam: '#73eff7',
	wood: '#ef7d57',
	woodDark: '#8a4b2c'
} as const;
