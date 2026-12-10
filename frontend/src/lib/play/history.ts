// The move log and the view-only look back at earlier positions. Everything here is rebuilt from
// one view the viewer may already see plus the public move reports, so it can never show more.

import type { BoardPiece, CapturedPiece, MoveReport, PieceKind, Player, PlayerView } from '#lib/engine/types.ts';
import { geometryFor } from '#lib/geometry.ts';
import { pieceName } from '#lib/pieces.ts';
import { describeMove } from './frames';

/**
 * The position just after the first `ply` moves of `history`, as the viewer of `current` saw it
 * then. `current` must be the view after every move in `history`. Moves are undone one by one:
 * a piece steps back, and a piece a fight removed comes back out of its capture bank. An enemy
 * piece put back on the board is hidden again, as it was at the time; your own keep their kinds.
 * The result is for looking only: it has no legal moves.
 */
export function pastView(current: PlayerView, history: readonly MoveReport[], ply: number): PlayerView {
	const target = Math.max(0, Math.min(ply, history.length));
	if (target === history.length) return current;
	const viewer = current.viewer;
	const revealedNow = current.phase === 'over';
	const hide = <T extends { owner: Player; kind: PieceKind | null }>(piece: T): T =>
		revealedNow || piece.owner === viewer ? piece : { ...piece, kind: null };

	const board = new Map<number, BoardPiece>(current.pieces.map((piece) => [piece.id, hide(piece)]));
	const banks: Record<Player, CapturedPiece[]> = {
		south: [...current.captured.south],
		north: [...current.captured.north]
	};
	const restore = (id: number, owner: Player, pos: BoardPiece['pos']) => {
		const bank = banks[owner];
		const at = bank.findIndex((piece) => piece.id === id);
		const kind = at >= 0 ? bank[at].kind : null;
		if (at >= 0) bank.splice(at, 1);
		board.set(id, hide({ id, owner, kind, pos }));
	};

	for (let i = history.length - 1; i >= target; i--) {
		const report = history[i];
		const combat = report.combat;
		if (combat && combat.outcome !== 'attacker_wins') restore(report.piece_id, report.mover, report.from);
		else {
			const mover = board.get(report.piece_id);
			if (mover) board.set(mover.id, { ...mover, pos: report.from });
		}
		if (combat && combat.outcome !== 'defender_wins') restore(combat.defender.id, combat.defender.owner, report.to);
	}

	const last = target > 0 ? history[target - 1] : null;
	const next = history[target];
	return {
		...current,
		phase: 'play',
		turn: next.mover,
		ply: target,
		pieces: [...board.values()].sort((a, b) => a.id - b.id),
		captured: banks,
		legal_moves: [],
		repeat_banned: current.repeat_banned === undefined ? undefined : [],
		last_move: last,
		prior_move: target > 1 ? history[target - 2] : null,
		result: null,
		setup: null
	};
}

/** Every kind the viewer can name right now: their own pieces, face-up captures, and ranks a fight showed. */
export function knownKinds(view: PlayerView, history: readonly MoveReport[]): Map<number, PieceKind> {
	const known = new Map<number, PieceKind>();
	for (const report of history) for (const entry of report.revealed ?? []) known.set(entry.id, entry.kind);
	for (const piece of [...view.pieces, ...view.captured.south, ...view.captured.north]) {
		if (piece.kind) known.set(piece.id, piece.kind);
	}
	return known;
}

export interface LogEntry {
	/** How many moves had been played once this one was: 1 for the first move. */
	ply: number;
	/** The move pair number, as a chess score sheet counts them. */
	turn: number;
	mover: Player;
	/** Short notation, such as `Tank c5–c4` or `Tank c4×c3 ✓`. */
	short: string;
	/** The same move in a full sentence. */
	text: string;
	/** The fight, if there was one, from the mover's side. */
	result: 'won' | 'lost' | 'traded' | null;
}

const RESULT = { attacker_wins: 'won', defender_wins: 'lost', both_removed: 'traded' } as const;
const MARK = { won: ' ✓', lost: ' ✗', traded: ' =' } as const;

/** The score sheet: one line per move, naming only kinds the viewer of `view` knows. */
export function moveLog(view: PlayerView, history: readonly MoveReport[]): LogEntry[] {
	const known = knownKinds(view, history);
	const cellName = geometryFor(view.variant).cellName;
	const short = (id: number) => {
		const kind = known.get(id);
		return kind ? pieceName(kind) : '?';
	};
	return history.map((report, index) => {
		const combat = report.combat;
		const result = combat ? RESULT[combat.outcome] : null;
		const mover = { id: report.piece_id, owner: report.mover, kind: known.get(report.piece_id) ?? null };
		const defender = combat ? { ...combat.defender, kind: known.get(combat.defender.id) ?? null } : null;
		let notation = `${short(report.piece_id)} ${cellName(report.from)}${combat ? '×' : '–'}${cellName(report.to)}`;
		if (combat) notation += ` ${short(combat.defender.id)}${MARK[result!]}`;
		return {
			ply: index + 1,
			turn: Math.floor(index / 2) + 1,
			mover: report.mover,
			short: notation,
			text: describeMove(view.viewer, report, mover, defender, view.variant),
			result
		};
	});
}
