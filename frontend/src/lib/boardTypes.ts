import type { PieceKind, Player, Pos } from './engine/types';

/** A piece as the boards draw it. `kind` is null while the viewer cannot see what it is. */
export interface BoardPiece {
	id: number;
	owner: Player;
	kind: PieceKind | null;
	pos: Pos;
	/** Leaving the board: fades out where it stands. */
	fading?: boolean;
	/** Drawn above its neighbours, so a mover slides over the piece it takes. */
	raised?: boolean;
}

export type MarkKind = 'selected' | 'move' | 'attack' | 'place' | 'cursor';

/** A highlight on one cell: the chosen piece, where it may go, where it may strike, or the keyboard cursor. */
export interface BoardMark {
	pos: Pos;
	kind: MarkKind;
}
