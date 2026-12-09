/** Points of a five-pointed star centred on (cx, cy). */
export function starPoints(cx: number, cy: number, outer: number, inner = outer * 0.42): string {
	const points: string[] = [];
	for (let i = 0; i < 10; i++) {
		const radius = i % 2 === 0 ? outer : inner;
		const angle = -Math.PI / 2 + (i * Math.PI) / 5;
		points.push(`${(cx + radius * Math.cos(angle)).toFixed(2)},${(cy + radius * Math.sin(angle)).toFixed(2)}`);
	}
	return points.join(' ');
}

/** Star centres for the three general ranks (4, 3 and 2 stars). */
export const STAR_LAYOUT: Record<'general' | 'lt_general' | 'major_general', [number, number][]> = {
	general: [
		[37, 30],
		[63, 30],
		[37, 53],
		[63, 53]
	],
	lt_general: [
		[50, 27],
		[37, 52],
		[63, 52]
	],
	major_general: [
		[36, 41],
		[64, 41]
	]
};

/** How many bars or chevrons each junior officer shows. */
export const STRIPES: Record<
	'colonel' | 'lt_colonel' | 'major' | 'captain' | 'first_lieutenant' | 'second_lieutenant',
	{ shape: 'bar' | 'chevron'; count: number }
> = {
	colonel: { shape: 'bar', count: 3 },
	lt_colonel: { shape: 'bar', count: 2 },
	major: { shape: 'bar', count: 1 },
	captain: { shape: 'chevron', count: 3 },
	first_lieutenant: { shape: 'chevron', count: 2 },
	second_lieutenant: { shape: 'chevron', count: 1 }
};

/** Vertical centres for `count` stripes spaced `gap` apart around `centre`. */
export function stripeOffsets(count: number, gap: number, centre = 40): number[] {
	return Array.from({ length: count }, (_, i) => centre + (i - (count - 1) / 2) * gap);
}
