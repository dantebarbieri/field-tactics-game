export type BoardStyle = 'minimal' | '2d' | '8bit';

export interface BoardPalette {
	/** Colour outside and between the cells. */
	frame: string;
	a: string;
	b: string;
	line: string;
	camp: string;
	campEdge: string;
	campGlow: string;
	water: string;
	waterDeep: string;
	waterLight: string;
	deck: string;
	deckDark: string;
	deckLight: string;
	/** Grass blades, where a style draws them. */
	grass: string;
}

/** Board colours, by style and palette id; the ids match `BOARD_PALETTES`. */
export const PALETTES: Record<string, BoardPalette> = {
	'minimal:night': {
		frame: '#16211b',
		a: '#2a3a32',
		b: '#2f4238',
		line: '#1a2620',
		camp: '#3b5446',
		campEdge: '#8fd0a8',
		campGlow: '#4a6a58',
		water: '#2d4a5e',
		waterDeep: '#223b4c',
		waterLight: '#6fa3c0',
		deck: '#d9d2bd',
		deckDark: '#8a826c',
		deckLight: '#efe9d6',
		grass: ''
	},
	'minimal:paper': {
		frame: '#d8d2bd',
		a: '#f3efe1',
		b: '#ebe6d3',
		line: '#d2cbb2',
		camp: '#dcd3b4',
		campEdge: '#8a7d52',
		campGlow: '#e8e0c4',
		water: '#b4d0de',
		waterDeep: '#9bbccd',
		waterLight: '#ffffff',
		deck: '#fffdf5',
		deckDark: '#9a917a',
		deckLight: '#ffffff',
		grass: ''
	},
	'2d:meadow': {
		frame: '#3d5a3a',
		a: '#62a85e',
		b: '#6bb066',
		line: '#4d8a49',
		camp: '#d9b97a',
		campEdge: '#8a6a35',
		campGlow: '#ecd49a',
		water: '#6cc2ee',
		waterDeep: '#3b8fcb',
		waterLight: '#ffffff',
		deck: '#b07a45',
		deckDark: '#5a3a20',
		deckLight: '#d29a5c',
		grass: '#3f8a3d'
	},
	'2d:autumn': {
		frame: '#5a4426',
		a: '#d4b25a',
		b: '#dbba63',
		line: '#b8954a',
		camp: '#b98a58',
		campEdge: '#6f4a28',
		campGlow: '#d1a876',
		water: '#7fc4d6',
		waterDeep: '#4a93ad',
		waterLight: '#ffffff',
		deck: '#b07a45',
		deckDark: '#5a3a20',
		deckLight: '#d29a5c',
		grass: '#a0761f'
	},
	'8bit:grass': {
		frame: '#1a1c2c',
		a: '#38b764',
		b: '#3fc56f',
		line: '#257179',
		camp: '#c9a45c',
		campEdge: '#a77b3f',
		campGlow: '#e0c07a',
		water: '#41a6f6',
		waterDeep: '#3b5dc9',
		waterLight: '#73eff7',
		deck: '#ef7d57',
		deckDark: '#8a4b2c',
		deckLight: '#ffcd75',
		grass: '#2fa75b'
	},
	'8bit:desert': {
		frame: '#1a1c2c',
		a: '#e9c46a',
		b: '#efcf7c',
		line: '#c9953f',
		camp: '#b5733c',
		campEdge: '#7a4a24',
		campGlow: '#cd8e55',
		water: '#41a6f6',
		waterDeep: '#3b5dc9',
		waterLight: '#73eff7',
		deck: '#ef7d57',
		deckDark: '#8a4b2c',
		deckLight: '#ffcd75',
		grass: '#c9953f'
	}
};

export function paletteFor(style: BoardStyle, id: string | undefined): BoardPalette {
	return PALETTES[`${style}:${id}`] ?? PALETTES[`${style}:${DEFAULT_BOARD[style]}`];
}

const DEFAULT_BOARD: Record<BoardStyle, string> = { minimal: 'night', '2d': 'meadow', '8bit': 'grass' };

/** A stable pseudo-random number in [0, 1), so scenery does not move between renders. */
export function noise(row: number, col: number, salt: number): number {
	let x = Math.imul(row * 31 + col * 17 + salt * 101 + 7, 2654435761) >>> 0;
	x ^= x >>> 15;
	x = Math.imul(x, 2246822519) >>> 0;
	x ^= x >>> 13;
	return (x >>> 0) / 4294967296;
}
