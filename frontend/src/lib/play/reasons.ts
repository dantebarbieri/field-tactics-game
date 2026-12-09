/** Player-facing wording for the engine's error codes, shared by local and online play. */
export const REASONS: Record<string, string> = {
	wrong_phase: 'That is not possible right now.',
	not_your_turn: 'It is not your turn.',
	already_ready: 'You are already ready.',
	outside_your_half: 'Pieces start on your own half of the board.',
	cell_occupied: 'That cell is already taken.',
	pool_empty: 'You have no more of that piece to place.',
	immovable_on_bridge_front: 'Mines and the Regiment cannot start on the cells in front of a bridge.',
	needs_mobile_piece: 'Keep enough room for the pieces that can move.',
	setup_incomplete: 'Place every piece first.',
	no_piece_there: 'There is no piece there.',
	not_your_piece: 'That is not your piece.',
	illegal_move: 'That move is not allowed.',
	repeated_move: 'A piece may not shuttle between the same two squares three turns in a row. Move something else or go elsewhere.',
	off_board: 'That square is not on the board.',
	unknown_piece: 'That piece is not part of this game.'
};
