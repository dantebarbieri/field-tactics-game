import type { BoardPiece } from '#lib/boardTypes.ts';
import { colourName } from '#lib/colours.ts';
import type { MoveReport, PieceKind, Player, PlayerView, Variant } from '#lib/engine/types.ts';
import { geometryFor } from '#lib/geometry.ts';
import { pieceName } from '#lib/pieces.ts';

export interface ReplayPlan {
	/** The board just before the move, with the pieces involved on their starting cells. */
	before: BoardPiece[];
	/** The move played out. Pieces that left the game stay on the cell and fade. */
	after: BoardPiece[];
	report: MoveReport;
	/** What happened, in words, using only what the viewer is allowed to know. */
	text: string;
}

interface Located {
	id: number;
	owner: Player;
	kind: PieceKind | null;
}

/** A piece named from the viewer's seat: never names a kind the view keeps hidden. */
export function describePiece(
	viewer: Player | null,
	owner: Player,
	kind: PieceKind | null,
	game: Variant = 'field_tactics'
): string {
	if (viewer === owner) return kind ? `your ${pieceName(kind)}` : 'your piece';
	if (viewer !== null) return kind ? `the enemy ${pieceName(kind)}` : 'an enemy piece';
	const colour = colourName(owner, null, 'fixed', game).toLowerCase();
	return kind ? `the ${colour} ${pieceName(kind)}` : `a ${colour} piece`;
}

const sentence = (text: string) => text.charAt(0).toUpperCase() + text.slice(1);

/** Turns the last move of a view into a sentence. */
export function describeMove(
	viewer: Player | null,
	report: MoveReport,
	mover: Located | null,
	defender: Located | null,
	game: Variant = 'field_tactics'
): string {
	const cellName = geometryFor(game).cellName;
	const attacker = describePiece(viewer, report.mover, mover?.kind ?? null, game);
	const where = cellName(report.to);
	if (!report.combat) return `${sentence(attacker)} moved ${cellName(report.from)} to ${where}.`;
	const target = describePiece(viewer, report.combat.defender.owner, defender?.kind ?? null, game);
	switch (report.combat.outcome) {
		case 'attacker_wins':
			return `${sentence(attacker)} took ${target} at ${where}.`;
		case 'defender_wins':
			return `${sentence(attacker)} attacked ${target} at ${where} and was beaten.`;
		case 'both_removed':
			return `${sentence(attacker)} and ${target} were both removed at ${where}.`;
	}
}

/**
 * Rebuilds the move that was just played from one view alone. Kinds only ever come from that
 * view: a piece on the board, a face-up bank, or the report's own `revealed` list (Stratego shows
 * both pieces of a fight, and a Scout that slid, for that move only). So a replay can never show
 * more than the original animation did, and it works the same for a live move, a replay and a
 * reconnect.
 */
export function replayPlan(view: PlayerView): ReplayPlan | null {
	const report = view.last_move;
	if (!report) return null;

	const shown = new Map((report.revealed ?? []).map((entry) => [entry.id, entry.kind]));
	const withShown = <T extends Located>(piece: T): T => ({ ...piece, kind: shown.get(piece.id) ?? piece.kind });

	const find = (id: number, owner: Player): { piece: Located; alive: boolean } | null => {
		const onBoard = view.pieces.find((piece) => piece.id === id);
		if (onBoard) return { piece: withShown(onBoard), alive: true };
		const lost = view.captured[owner].find((piece) => piece.id === id);
		return lost ? { piece: withShown(lost), alive: false } : null;
	};

	const mover = find(report.piece_id, report.mover);
	if (!mover) return null;
	const combat = report.combat;
	const defender = combat ? find(combat.defender.id, combat.defender.owner) : null;
	if (combat && !defender) return null;

	const involved = new Set([mover.piece.id, defender?.piece.id]);
	const rest = view.pieces.filter((piece) => !involved.has(piece.id));
	const at = (piece: Located, pos: BoardPiece['pos'], extra: Partial<BoardPiece> = {}): BoardPiece => ({
		id: piece.id,
		owner: piece.owner,
		kind: piece.kind,
		pos,
		...extra
	});

	const before = [...rest, at(mover.piece, report.from, { raised: true })];
	const after = [...rest];
	if (!combat || !defender) {
		after.push(at(mover.piece, report.to, { raised: true }));
	} else {
		before.push(at(defender.piece, report.to));
		const attackerGone = combat.outcome !== 'attacker_wins';
		const defenderGone = combat.outcome !== 'defender_wins';
		after.push(at(defender.piece, report.to, { fading: defenderGone }));
		after.push(at(mover.piece, report.to, { raised: true, fading: attackerGone }));
	}

	return {
		before,
		after,
		report,
		text: describeMove(view.viewer, report, mover.piece, defender?.piece ?? null, view.variant)
	};
}

/** The pieces on the board, in the shape the boards draw them. */
export function boardPieces(view: PlayerView): BoardPiece[] {
	return view.pieces.map((piece) => ({ id: piece.id, owner: piece.owner, kind: piece.kind, pos: piece.pos }));
}
