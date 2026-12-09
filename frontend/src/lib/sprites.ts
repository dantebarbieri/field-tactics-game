import type { PieceKind } from './engine/types';
import { PIXEL } from './themes';

/** Width and height of every sprite grid, in sprite pixels. */
export const SPRITE_W = 15;
export const SPRITE_H = 11;

/**
 * Original 15x11 pixel pictures for the 8-bit style, drawn for this project.
 * Each letter is a colour from the 16-colour palette:
 * `#` white, `o` gold, `x` dark, `f` the Regiment's cloth (animated),
 * `s` steel, `S` dark steel, `g` green, `G` teal, `r` orange, `R` red, `b` brown.
 */
const ART: Partial<Record<PieceKind, string[]>> = {
	airplane: [
		'.......o.......',
		'......s#s......',
		'......s#s......',
		'......s#s......',
		'..s...sxs...s..',
		'.sss..s#s..sss.',
		'sssssssxsssssss',
		'SSSSSSS#SSSSSSS',
		'.....ss#ss.....',
		'....sss#sss....',
		'.....S...S.....'
	],
	tank: [
		'...............',
		'...............',
		'......GGGG.....',
		'.....GggggGssss',
		'....GggggggG...',
		'..GGggggoggggGG',
		'.xxxxxxxxxxxxx.',
		'.xSxSxSxSxSxSx.',
		'..xxxxxxxxxxx..',
		'...............',
		'...............'
	],
	cavalry: [
		'...............',
		'..sss.....sss..',
		'..s#s.....s#s..',
		'..sxs.....sxs..',
		'..s#s.....s#s..',
		'..sxss...ssxs..',
		'...s#sssss#s...',
		'....sssSsss....',
		'.....SSSSS.....',
		'...............',
		'...............'
	],
	engineer: [
		'...............',
		'.SSSSS.........',
		'S#sssSS........',
		'S#ssSSS........',
		'.....SSssssssss',
		'.....SSssssxsss',
		'.....SSSSSSSSSS',
		'SsssSSS........',
		'SsssssS........',
		'.SSSSS.........',
		'...............'
	],
	spy: [
		'...............',
		'......xxx......',
		'.....xxxxx.....',
		'.....rrrrr.....',
		'..xxxxxxxxxxx..',
		'....ooooooo....',
		'....xxxxxxx....',
		'....ooooooo....',
		'.....ooooo.....',
		'...xxx###xxx...',
		'...............'
	],
	mine: [
		'.......S.......',
		'..S....S....S..',
		'...S.xxxxx.S...',
		'....xx#xxxx....',
		'S..xxxxxxxxx..S',
		'SSSxxxxrxxxxSSS',
		'S..xxxxxxxxx..S',
		'....xxxxxxx....',
		'...S.xxxxx.S...',
		'..S....S....S..',
		'.......S.......'
	],
	flag: [
		'.....o.........',
		'.....#ffffff...',
		'.....#fffffff..',
		'.....#ffffff...',
		'.....#fffff....',
		'.....#fff......',
		'.....#.........',
		'.....#.........',
		'.....#.........',
		'..bbbbbbbbb....',
		'...............'
	],
	st_marshal: [
		'.......o.......',
		'..g...ooo...g..',
		'.g..ooooooo..g.',
		'g....ooooo....g',
		'g...ooooooo...g',
		'g...oo...oo...g',
		'.g..o.....o..g.',
		'.gg.........gg.',
		'..ggg.....ggg..',
		'....ggggggg....',
		'...............'
	],
	st_miner: [
		'...............',
		'....SSSSSSS....',
		'..SSssssssSSS..',
		'.SSs...b...sSS.',
		'.S.....b.....S.',
		'.......b.......',
		'.......b.......',
		'.......b.......',
		'.......b.......',
		'.......b.......',
		'......bbb......'
	],
	st_scout: [
		'...............',
		'..SSS.....SSS..',
		'..SsS.....SsS..',
		'.SSsSSSSSSSsSS.',
		'.SssSSsssSSssS.',
		'.SssSSSSSSSssS.',
		'.SssS.....SssS.',
		'.SGGS.....SGGS.',
		'.SGGS.....SGGS.',
		'..SSS.....SSS..',
		'...............'
	],
	st_bomb: [
		'..........o....',
		'.........o.o...',
		'.........b.....',
		'.......bb......',
		'.....xxxxx.....',
		'....xx##xxx....',
		'...xxx#xxxxx...',
		'...xxxxxxxxx...',
		'...xxxxxxxxx...',
		'....xxxxxxx....',
		'.....xxxxx.....'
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
	for (const [x, y] of cells) rows[y][x] = 'o';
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
	flag: ART.flag!,
	st_marshal: ART.st_marshal!,
	st_general: grid([...plus(7, 2), ...plus(4, 7), ...plus(10, 7)]),
	st_colonel: grid([...plus(4, 5), ...plus(10, 5)]),
	st_major: grid(plus(7, 5)),
	st_captain: bars(3),
	st_lieutenant: bars(2),
	st_sergeant: chevrons(2),
	st_miner: ART.st_miner!,
	st_scout: ART.st_scout!,
	st_spy: ART.spy!,
	st_bomb: ART.st_bomb!,
	st_flag: ART.flag!
};

export type PixelClass =
	| 'main'
	| 'accent'
	| 'cut'
	| 'cloth'
	| 'steel'
	| 'steelDark'
	| 'green'
	| 'teal'
	| 'orange'
	| 'red'
	| 'brown';

/** Palette colour of each sprite class. The Regiment's cloth is white. */
export const PIXEL_FILL: Record<PixelClass, string> = {
	main: PIXEL.ink,
	accent: PIXEL.accent,
	cut: PIXEL.cut,
	cloth: PIXEL.ink,
	steel: '#94b0c2',
	steelDark: '#566c86',
	green: '#38b764',
	teal: '#257179',
	orange: '#ef7d57',
	red: '#b13e53',
	brown: '#8a4b2c'
};

export interface PixelRun {
	x: number;
	y: number;
	width: number;
	kind: PixelClass;
}

const CLASSES: Record<string, PixelClass> = {
	'#': 'main',
	o: 'accent',
	x: 'cut',
	f: 'cloth',
	s: 'steel',
	S: 'steelDark',
	g: 'green',
	G: 'teal',
	r: 'orange',
	R: 'red',
	b: 'brown'
};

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
