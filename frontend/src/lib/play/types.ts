import type { BotSeats } from '#lib/bots.ts';
import type { Difficulty, GameRecord, Move, MoveReport, PieceKind, Player, PlayerView, Pos } from '#lib/engine/types.ts';

/** One change to a private stamp: put on (or swapped) when `kind` is set, peeled off when null. */
export interface StampEvent {
	/** Moves played when the stamp changed: the stamp is a guess about the position after that many moves. */
	ply: number;
	id: number;
	kind: PieceKind | null;
}

/** Each seat's own stamp history. Private notes: they stay on the owner's device. */
export type StampNotes = Partial<Record<Player, StampEvent[]>>;

/** Who is on the other side of the table. */
export type SessionKind = 'bot' | 'hotseat' | 'online';

export interface SessionNames {
	south: string;
	north: string;
}

/**
 * Everything the game screen needs from a game, whether it runs on this page (a computer
 * opponent or pass-and-play) or on a server. The screen only ever sees `view`, which holds
 * what `viewer` is allowed to know, so it cannot leak a hidden piece.
 */
export interface PlaySession {
	readonly kind: SessionKind;
	/** The seat this screen plays; `null` for a spectator. */
	readonly viewer: Player | null;
	/** What `viewer` may see. While a pass-and-play cover is up this is the public view only. */
	readonly view: PlayerView;
	readonly names: SessionNames;
	/** The bot in each seat, if any. */
	readonly bots: BotSeats;
	/** The latest rejected action, in words; cleared by the next action that works. */
	readonly notice: string | null;
	/** A computer opponent is choosing its move. */
	readonly thinking: boolean;
	/** Pass-and-play: the player who must take the device before the board is shown. */
	readonly curtain: Player | null;
	/** The finished game, once it is over, for review and replay. */
	readonly record: GameRecord | null;
	/** Difficulty of the computer opponent, when there is one. */
	readonly difficulty: Difficulty | null;
	/**
	 * Whether `view` is known to be current. Always true on this page; an online game is not
	 * live while it is reconnecting, and the screen then refuses actions and says the board may
	 * be out of date.
	 */
	readonly live: boolean;
	/** The public report of every move of the current game, oldest first. Empty during setup. */
	readonly history: readonly MoveReport[];
	/** Beginner hints were turned on when the game was created. They cannot be turned on later. */
	readonly hints: boolean;

	/** Setup. Each returns `false` (and sets `notice`) when the engine refuses. */
	place(kind: PieceKind, pos: Pos): boolean;
	remove(pos: Pos): boolean;
	/** Moves a placed piece to another cell on your half, swapping with whatever is there. */
	moveSetup(from: Pos, to: Pos): boolean;
	clear(): boolean;
	randomFill(): boolean;
	/** The DS "Chance" button: deal a fresh random set-up. */
	chance(): boolean;
	/** Presses OK. Anything still in the pool is dealt at random first. */
	ready(): Promise<boolean>;
	unready(): boolean;

	/** Play. */
	move(move: Move): Promise<boolean>;
	resign(): Promise<boolean>;
	dismissCurtain(): void;

	/** Private stamps, by piece id, for the seat that is looking. */
	stamps(): Record<number, PieceKind>;
	/** Puts a stamp on a hidden enemy piece, or clears it when `kind` is null. */
	stamp(pieceId: number, kind: PieceKind | null): void;
	/** When each stamp was put on or peeled off, for the replay. Never sent anywhere. */
	stampNotes(): StampNotes;

	dispose(): void;
}
