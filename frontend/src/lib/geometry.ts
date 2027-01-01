import type { Move, Player, Pos, Variant } from './engine/types';

export const CELL = 100;
export const MARGIN = 25;

export interface Rect {
	x: number;
	y: number;
	width: number;
	height: number;
}

export type Direction = 'up' | 'down' | 'left' | 'right';

/** `row,col`. Positions that come from the engine are already canonical, so this never merges two cells. */
export function posKey(pos: Pos): string {
	return `${pos.row},${pos.col}`;
}

export function samePos(a: Pos, b: Pos): boolean {
	return a.row === b.row && a.col === b.col;
}

export function destinationsFrom(moves: readonly Move[], from: Pos): Pos[] {
	return moves.filter((move) => samePos(move.from, from)).map((move) => move.to);
}

/** The pieces that have at least one legal move. */
export function movableCells(moves: readonly Move[]): Set<string> {
	return new Set(moves.map((move) => posKey(move.from)));
}

/** Where cells are drawn for one game. The viewer's own side is always at the bottom. */
export interface Geometry {
	game: Variant;
	rows: number;
	cols: number;
	width: number;
	height: number;
	/** Field Tactics: height of the river band between the halves. Zero when there is no river. */
	river: number;
	/** Field Tactics: the columns that cross the river. */
	bridgeCols: readonly number[];
	/** Stratego: the two lakes, in display coordinates (the board looks the same from either side). */
	lakes: readonly Rect[];
	/** Folds the second cell of a double-width base camp into the first. Other cells pass through. */
	canonical(pos: Pos): Pos;
	isHq(pos: Pos): boolean;
	/** Every cell a piece can stand on, top-left to bottom-right. */
	allCells(): Pos[];
	/** Which half of the board (by row) belongs to `player`, for placing pieces. */
	ownsRow(player: Player, row: number): boolean;
	cellRect(pos: Pos, perspective: Player): Rect;
	cellCenter(pos: Pos, perspective: Player): { x: number; y: number };
	/** Field Tactics: rect of one bridge across the river, in display coordinates. */
	bridgeRect(col: number): Rect;
	/** A short name for a cell such as `c4`; ranks count from South's back row. */
	cellName(pos: Pos): string;
	/**
	 * The cell one step away as the board is drawn, so the arrow keys follow the screen whichever
	 * side the viewer plays. Stays put at an edge.
	 */
	stepCell(pos: Pos, direction: Direction, perspective: Player): Pos;
}

function fieldTactics(): Geometry {
	const rows = 8;
	const cols = 6;
	const river = 40;
	const isHqRow = (row: number) => row === 0 || row === rows - 1;
	const canonical = (pos: Pos): Pos => (isHqRow(pos.row) && pos.col === 3 ? { row: pos.row, col: 2 } : pos);
	const isHq = (pos: Pos) => isHqRow(pos.row) && canonical(pos).col === 2;

	const cellRect = (pos: Pos, perspective: Player): Rect => {
		const cell = canonical(pos);
		const flip = perspective === 'north';
		const row = flip ? rows - 1 - cell.row : cell.row;
		const y = row * CELL + (row >= rows / 2 ? river : 0);
		if (isHq(cell)) return { x: 2 * CELL, y, width: 2 * CELL, height: CELL };
		const col = flip ? cols - 1 - cell.col : cell.col;
		return { x: col * CELL, y, width: CELL, height: CELL };
	};

	return {
		game: 'field_tactics',
		rows,
		cols,
		width: cols * CELL,
		height: rows * CELL + river,
		river,
		bridgeCols: [1, 4],
		lakes: [],
		canonical,
		isHq,
		allCells() {
			const cells: Pos[] = [];
			for (let row = 0; row < rows; row++) {
				for (let col = 0; col < cols; col++) {
					if (isHqRow(row) && col === 3) continue;
					cells.push({ row, col });
				}
			}
			return cells;
		},
		ownsRow: (player, row) => (player === 'south' ? row >= rows / 2 : row < rows / 2),
		cellRect,
		cellCenter(pos, perspective) {
			const rect = cellRect(pos, perspective);
			return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
		},
		// A little wider than a cell, as on the DS, with a short landing on each bank.
		bridgeRect: (col) => ({ x: col * CELL - 9, y: (rows / 2) * CELL - 4, width: CELL + 18, height: river + 8 }),
		cellName(pos) {
			const cell = canonical(pos);
			if (isHq(cell)) return cell.row === 0 ? 'North base camp' : 'South base camp';
			return `${String.fromCharCode(97 + cell.col)}${rows - cell.row}`;
		},
		// A base camp is two cells wide, so stepping sideways out of it jumps both.
		stepCell(pos, direction, perspective) {
			const cell = canonical(pos);
			const flip = perspective === 'north';
			const shownRow = flip ? rows - 1 - cell.row : cell.row;
			const shownCol = flip ? cols - 1 - (isHq(cell) ? cell.col + 1 : cell.col) : cell.col;
			let row = shownRow;
			let col = shownCol;
			if (direction === 'up') row = Math.max(0, row - 1);
			if (direction === 'down') row = Math.min(rows - 1, row + 1);
			if (direction === 'left') col = Math.max(0, col - 1);
			if (direction === 'right') col = Math.min(cols - 1, col + (isHq(cell) ? 2 : 1));
			const nextRow = flip ? rows - 1 - row : row;
			return canonical({ row: nextRow, col: flip ? cols - 1 - col : col });
		}
	};
}

function stratego(): Geometry {
	const rows = 10;
	const cols = 10;
	const lakeCols = [2, 6];
	const isLake = (pos: Pos) => (pos.row === 4 || pos.row === 5) && (lakeCols.includes(pos.col) || lakeCols.includes(pos.col - 1));
	const inside = (row: number, col: number) => row >= 0 && row < rows && col >= 0 && col < cols;

	const cellRect = (pos: Pos, perspective: Player): Rect => {
		const flip = perspective === 'north';
		const row = flip ? rows - 1 - pos.row : pos.row;
		const col = flip ? cols - 1 - pos.col : pos.col;
		return { x: col * CELL, y: row * CELL, width: CELL, height: CELL };
	};

	return {
		game: 'stratego',
		rows,
		cols,
		width: cols * CELL,
		height: rows * CELL,
		river: 0,
		bridgeCols: [],
		lakes: lakeCols.map((col) => ({ x: col * CELL, y: 4 * CELL, width: 2 * CELL, height: 2 * CELL })),
		canonical: (pos) => pos,
		isHq: () => false,
		allCells() {
			const cells: Pos[] = [];
			for (let row = 0; row < rows; row++) {
				for (let col = 0; col < cols; col++) {
					if (!isLake({ row, col })) cells.push({ row, col });
				}
			}
			return cells;
		},
		ownsRow: (player, row) => (player === 'south' ? row >= rows - 4 : row < 4),
		cellRect,
		cellCenter(pos, perspective) {
			const rect = cellRect(pos, perspective);
			return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
		},
		bridgeRect: () => ({ x: 0, y: 0, width: 0, height: 0 }),
		cellName: (pos) => `${String.fromCharCode(97 + pos.col)}${rows - pos.row}`,
		// The cursor hops over a lake to the next square beyond it.
		stepCell(pos, direction, perspective) {
			const flip = perspective === 'north';
			const sign = flip ? -1 : 1;
			const dRow = direction === 'up' ? -sign : direction === 'down' ? sign : 0;
			const dCol = direction === 'left' ? -sign : direction === 'right' ? sign : 0;
			let row = pos.row + dRow;
			let col = pos.col + dCol;
			while (inside(row, col) && isLake({ row, col })) {
				row += dRow;
				col += dCol;
			}
			return inside(row, col) ? { row, col } : pos;
		}
	};
}

const GEOMETRIES: Record<Variant, Geometry> = { field_tactics: fieldTactics(), stratego: stratego() };

export function geometryFor(game: Variant): Geometry {
	return GEOMETRIES[game];
}

/** Edge labels use the same coordinates as the move list. A middle row avoids the merged camps. */
export function boardLabels(geometry: Geometry, perspective: Player) {
	const files = Array.from({ length: geometry.cols }, (_, col) => ({
		text: String.fromCharCode(97 + col),
		x: geometry.cellCenter({ row: 1, col }, perspective).x
	}));
	const ranks = Array.from({ length: geometry.rows }, (_, row) => ({
		text: String(geometry.rows - row),
		y: geometry.cellCenter({ row, col: 0 }, perspective).y
	}));
	return { files, ranks };
}
