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
	{ id: 'minimal', label: 'Minimal', blurb: 'Flat colour and thin lines. Easiest to read and lightest to draw.', webgl: false },
	{ id: '2d', label: 'Classic 2D', blurb: 'Illustrated grass, a rippling river and plank bridges.', webgl: false },
	{ id: '8bit', label: '8-bit', blurb: 'Pixel sprites on a 16-colour palette with stepped animation.', webgl: false },
	{ id: '3d', label: '3D', blurb: 'Low-poly models on a fixed-camera board.', webgl: true }
];

export function isThemeId(value: string | null | undefined): value is ThemeId {
	return THEMES.some((theme) => theme.id === value);
}

/** Team colours. North is warm and South is cool so the sides never rely on shape alone. */
export const TEAM: Record<Player, { main: string; dark: string; light: string; pixel: string }> = {
	south: { main: '#2f6fb0', dark: '#1d4572', light: '#6fa8e0', pixel: '#3b5dc9' },
	north: { main: '#c8553d', dark: '#8a3322', light: '#ee8d74', pixel: '#b13e53' }
};

/** The 16-colour palette used by the 8-bit style (Sweetie 16, public domain by GrafxKid). */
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
