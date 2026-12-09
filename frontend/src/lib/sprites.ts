import type { PieceKind } from './engine/types';

/** Width and height of every sprite grid, in sprite pixels. */
export const SPRITE_W = 15;
export const SPRITE_H = 11;

/**
 * Original 15x11 pixel pictures for the 8-bit style, drawn for this project.
 * `#` is the main colour, `o` the accent, `x` the cut-out colour and `f` the
 * Flag cloth, which animates on its own.
 */
const ART: Partial<Record<PieceKind, string[]>> = {
	airplane: [
		'...............',
		'.......#.......',
		'......###......',
		'......###......',
		'..#...###...#..',
		'.####.###.####.',
		'###############',
		'.....#####.....',
		'......###......',
		'....#######....',
		'...............'
	],
	tank: [
		'...............',
		'...............',
		'.....#####.....',
		'....###########',
		'..###########..',
		'.#############.',
		'.#xoxoxoxoxo#..',
		'..###########..',
		'...............',
		'...............',
		'...............'
	],
	cavalry: [
		'...............',
		'...##.....##...',
		'...##.....##...',
		'...##.....##...',
		'...##.....##...',
		'...###...###...',
		'....#######....',
		'.....#####.....',
		'...............',
		'...............',
		'...............'
	],
	engineer: [
		'...............',
		'.......#.......',
		'..#...###...#..',
		'...#########...',
		'...###...###...',
		'.#####...#####.',
		'...###...###...',
		'...#########...',
		'..#...###...#..',
		'.......#.......',
		'...............'
	],
	spy: [
		'...............',
		'...............',
		'.....#####.....',
		'...##.....##...',
		'.##...###...##.',
		'#.....#o#.....#',
		'.##...###...##.',
		'...##.....##...',
		'.....#####.....',
		'...............',
		'...............'
	],
	mine: [
		'.......#.......',
		'..#....#....#..',
		'...#..###..#...',
		'....#######....',
		'#.###oo######.#',
		'#.###########.#',
		'....#######....',
		'...#..###..#...',
		'..#....#....#..',
		'.......#.......',
		'...............'
	],
	flag: [
		'.....#ffffff...',
		'.....#fffffff..',
		'.....#ffffff...',
		'.....#fffff....',
		'.....#fff......',
		'.....#.........',
		'.....#.........',
		'.....#.........',
		'...#####.......',
		'...............',
		'...............'
	]
};

/** A plus-shaped five-pixel star centred on (cx, cy). */
function plus(cx: number, cy: number): [number, number][] {
	return [
		[cx, cy - 1],
		[cx - 1, cy],
		[cx, cy],
		[cx + 1, cy],
		[cx, cy + 1]
	];
}

function grid(cells: [number, number][]): string[] {
	const rows = Array.from({ length: SPRITE_H }, () => Array<string>(SPRITE_W).fill('.'));
	for (const [x, y] of cells) rows[y][x] = '#';
	return rows.map((row) => row.join(''));
}

function bars(count: number): string[] {
	const starts = count === 3 ? [1, 4, 7] : count === 2 ? [2, 6] : [4];
	const cells: [number, number][] = [];
	for (const y of starts) for (let x = 3; x <= 11; x++) cells.push([x, y], [x, y + 1]);
	return grid(cells);
}

function chevrons(count: number): string[] {
	const starts = count === 3 ? [0, 4, 8] : count === 2 ? [2, 6] : [4];
	const cells: [number, number][] = [];
	for (const y of starts) {
		for (const x of [2, 3, 11, 12]) cells.push([x, y]);
		for (const x of [4, 5, 9, 10]) cells.push([x, y + 1]);
		for (const x of [6, 7, 8]) cells.push([x, y + 2]);
	}
	return grid(cells);
}

const SPRITES: Record<PieceKind, string[]> = {
	general: grid([...plus(4, 2), ...plus(10, 2), ...plus(4, 7), ...plus(10, 7)]),
	lt_general: grid([...plus(7, 2), ...plus(4, 7), ...plus(10, 7)]),
	major_general: grid([...plus(4, 5), ...plus(10, 5)]),
	colonel: bars(3),
	lt_colonel: bars(2),
	major: bars(1),
	captain: chevrons(3),
	first_lieutenant: chevrons(2),
	second_lieutenant: chevrons(1),
	airplane: ART.airplane!,
	tank: ART.tank!,
	cavalry: ART.cavalry!,
	engineer: ART.engineer!,
	spy: ART.spy!,
	mine: ART.mine!,
	flag: ART.flag!
};

export type PixelClass = 'main' | 'accent' | 'cut' | 'cloth';

export interface PixelRun {
	x: number;
	y: number;
	width: number;
	kind: PixelClass;
}

const CLASSES: Record<string, PixelClass> = { '#': 'main', o: 'accent', x: 'cut', f: 'cloth' };

/** Horizontal runs of equal pixels, so a sprite is a few dozen rects rather than hundreds. */
export function spriteRuns(kind: PieceKind): PixelRun[] {
	const runs: PixelRun[] = [];
	SPRITES[kind].forEach((row, y) => {
		let x = 0;
		while (x < row.length) {
			const pixelClass = CLASSES[row[x]];
			if (!pixelClass) {
				x++;
				continue;
			}
			let end = x;
			while (end + 1 < row.length && row[end + 1] === row[x]) end++;
			runs.push({ x, y, width: end - x + 1, kind: pixelClass });
			x = end + 1;
		}
	});
	return runs;
}

/** A "?" for pieces whose identity is hidden. */
export const QUESTION_MARK: string[] = [
	'...#####...',
	'..#######..',
	'.###...###.',
	'.###...###.',
	'......###..',
	'.....###...',
	'....###....',
	'....###....',
	'...........',
	'....###....',
	'....###....'
];

export const QUESTION_W = 11;

export function questionRuns(): PixelRun[] {
	const runs: PixelRun[] = [];
	QUESTION_MARK.forEach((row, y) => {
		let x = 0;
		while (x < row.length) {
			if (row[x] !== '#') {
				x++;
				continue;
			}
			let end = x;
			while (end + 1 < row.length && row[end + 1] === '#') end++;
			runs.push({ x, y, width: end - x + 1, kind: 'main' });
			x = end + 1;
		}
	});
	return runs;
}
