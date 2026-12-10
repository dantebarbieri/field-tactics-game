import type { PieceKind } from './engine/types';

/** Points of a five-pointed star centered on (cx, cy). */
export function starPoints(cx: number, cy: number, outer: number, inner = outer * 0.42): string {
	const points: string[] = [];
	for (let i = 0; i < 10; i++) {
		const radius = i % 2 === 0 ? outer : inner;
		const angle = -Math.PI / 2 + (i * Math.PI) / 5;
		points.push(`${(cx + radius * Math.cos(angle)).toFixed(2)},${(cy + radius * Math.sin(angle)).toFixed(2)}`);
	}
	return points.join(' ');
}

const THREE_STARS: [number, number][] = [
	[50, 27],
	[37, 52],
	[63, 52]
];
const TWO_STARS: [number, number][] = [
	[36, 41],
	[64, 41]
];

/** Star centers for the ranks shown as stars: Field Tactics generals and Stratego's top three below the Marshal. */
export const STAR_LAYOUT: Partial<Record<PieceKind, [number, number][]>> = {
	general: [
		[37, 30],
		[63, 30],
		[37, 53],
		[63, 53]
	],
	lt_general: THREE_STARS,
	major_general: TWO_STARS,
	st_general: THREE_STARS,
	st_colonel: TWO_STARS,
	st_major: [[50, 40]]
};

/** Outer radius of one star: a lone star is drawn larger. */
export function starRadius(count: number): number {
	return count === 1 ? 21 : 12;
}

export interface Stripes {
	shape: 'bar' | 'chevron';
	count: number;
}

/** How many bars or chevrons each junior officer shows. */
export const STRIPES: Partial<Record<PieceKind, Stripes>> = {
	colonel: { shape: 'bar', count: 3 },
	lt_colonel: { shape: 'bar', count: 2 },
	major: { shape: 'bar', count: 1 },
	captain: { shape: 'chevron', count: 3 },
	first_lieutenant: { shape: 'chevron', count: 2 },
	second_lieutenant: { shape: 'chevron', count: 1 },
	st_captain: { shape: 'bar', count: 3 },
	st_lieutenant: { shape: 'bar', count: 2 },
	st_sergeant: { shape: 'chevron', count: 2 }
};

/** Pieces whose picture is only gold insignia (stars, bars or chevrons), so the 8-bit style tints it by team. */
export function isInsignia(kind: PieceKind): boolean {
	return kind in STAR_LAYOUT || kind in STRIPES;
}

/** Vertical centers for `count` stripes spaced `gap` apart around `center`. */
export function stripeOffsets(count: number, gap: number, center = 40): number[] {
	return Array.from({ length: count }, (_, i) => center + (i - (count - 1) / 2) * gap);
}
