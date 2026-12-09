import type { Move, Player, Pos } from './engine/types';

export const ROWS = 8;
export const COLS = 6;
export const CELL = 100;
/** Height of the river band between the two halves. */
export const RIVER = 40;
export const MARGIN = 12;

export const BOARD_WIDTH = COLS * CELL;
export const BOARD_HEIGHT = ROWS * CELL + RIVER;

/** Columns that cross the river. */
export const BRIDGE_COLS: readonly number[] = [1, 4];

export interface Rect {
	x: number;
	y: number;
	width: number;
	height: number;
}

/** The two headquarters are single cells spanning columns 2 and 3; the core stores them as column 2. */
export function canonical(pos: Pos): Pos {
	return isHqRow(pos.row) && pos.col === 3 ? { row: pos.row, col: 2 } : pos;
}

function isHqRow(row: number): boolean {
	return row === 0 || row === ROWS - 1;
}

export function isHq(pos: Pos): boolean {
	return isHqRow(pos.row) && canonical(pos).col === 2;
}

export function posKey(pos: Pos): string {
	const cell = canonical(pos);
	return `${cell.row},${cell.col}`;
}

export function samePos(a: Pos, b: Pos): boolean {
	return posKey(a) === posKey(b);
}

/** Every one of the 46 cells, top-left to bottom-right. */
export function allCells(): Pos[] {
	const cells: Pos[] = [];
	for (let row = 0; row < ROWS; row++) {
		for (let col = 0; col < COLS; col++) {
			if (isHqRow(row) && col === 3) continue;
			cells.push({ row, col });
		}
	}
	return cells;
}

/** Which half of the board (by row) belongs to `player`. */
export function ownsRow(player: Player, row: number): boolean {
	return player === 'south' ? row >= ROWS / 2 : row < ROWS / 2;
}

/**
 * Where a cell is drawn. The viewer's own side is always at the bottom, so
 * North's view is the board turned half a turn.
 */
export function cellRect(pos: Pos, perspective: Player): Rect {
	const cell = canonical(pos);
	const flip = perspective === 'north';
	const row = flip ? ROWS - 1 - cell.row : cell.row;
	const y = row * CELL + (row >= ROWS / 2 ? RIVER : 0);
	if (isHq(cell)) {
		return { x: 2 * CELL, y, width: 2 * CELL, height: CELL };
	}
	const col = flip ? COLS - 1 - cell.col : cell.col;
	return { x: col * CELL, y, width: CELL, height: CELL };
}

export function cellCenter(pos: Pos, perspective: Player): { x: number; y: number } {
	const rect = cellRect(pos, perspective);
	return { x: rect.x + rect.width / 2, y: rect.y + rect.height / 2 };
}

/**
 * Rect of one bridge across the river, in display coordinates. It is a little
 * wider than a cell, as on the DS, and sits over the river with a short
 * landing on each bank.
 */
export function bridgeRect(col: number): Rect {
	return { x: col * CELL - 9, y: (ROWS / 2) * CELL - 4, width: CELL + 18, height: RIVER + 8 };
}

/** A short name for a cell such as `c4`, or `HQ`; ranks count from South's back row. */
export function cellName(pos: Pos): string {
	const cell = canonical(pos);
	if (isHq(cell)) return cell.row === 0 ? 'North HQ' : 'South HQ';
	return `${String.fromCharCode(97 + cell.col)}${ROWS - cell.row}`;
}

export function destinationsFrom(moves: readonly Move[], from: Pos): Pos[] {
	return moves.filter((move) => samePos(move.from, from)).map((move) => move.to);
}

/** The pieces that have at least one legal move. */
export function movableCells(moves: readonly Move[]): Set<string> {
	return new Set(moves.map((move) => posKey(move.from)));
}
