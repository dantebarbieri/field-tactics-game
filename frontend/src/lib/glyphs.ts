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
	[50, 26],
	[33, 56],
	[67, 56]
];
const TWO_STARS: [number, number][] = [
	[31, 43],
	[69, 43]
];

/** Star centers for the ranks shown as stars: Field Tactics generals and Stratego's top three below the Marshal. */
export const STAR_LAYOUT: Partial<Record<PieceKind, [number, number][]>> = {
	general: [
		[33, 28],
		[67, 28],
		[33, 58],
		[67, 58]
	],
	lt_general: THREE_STARS,
	major_general: TWO_STARS,
	st_general: THREE_STARS,
	st_colonel: TWO_STARS,
	st_major: [[50, 45]]
};

/** Outer radius of one star: a lone star is drawn larger. */
export function starRadius(count: number): number {
	return count === 1 ? 32 : count === 2 ? 18 : 15;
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

/** Pieces identified by stars, bars or chevrons across all the styles. */
export function isInsignia(kind: PieceKind): boolean {
	return kind in STAR_LAYOUT || kind in STRIPES;
}

export function insigniaCount(kind: PieceKind): number {
	return STAR_LAYOUT[kind]?.length ?? STRIPES[kind]?.count ?? 0;
}

/** Vertical centers for `count` stripes spaced `gap` apart around `center`. */
export function stripeOffsets(count: number, gap: number, center = 42): number[] {
	return Array.from({ length: count }, (_, i) => center + (i - (count - 1) / 2) * gap);
}

/** A single path for the SVG counters and the camera-facing enamel marks on the 3D officers. */
export function insigniaPath(kind: PieceKind): string {
	const stars = STAR_LAYOUT[kind];
	if (stars) {
		const radius = starRadius(stars.length);
		return stars.map(([x, y]) => `M${starPoints(x, y, radius, radius / 2)}Z`).join('');
	}
	const stripes = STRIPES[kind];
	if (!stripes) return '';
	if (stripes.shape === 'bar') {
		return stripeOffsets(stripes.count, 19).map((y) => `M19 ${y}l6 -6h50l6 6 -6 6H25Z`).join('');
	}
	return stripeOffsets(stripes.count, 17).map((y) => `M19 ${y - 12}l31 13 31 -13v11L50 ${y + 12} 19 ${y - 1}Z`).join('');
}
