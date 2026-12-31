// What the replay page can load, and the small pure rules around stepping through it.
// A replay is always a finished game's record; views are rebuilt from it by the engine.

import { resolve } from '$app/paths';
import type { BotSeats } from '#lib/bots.ts';
import { DIFFICULTIES, type Difficulty, type GameRecord, type GameResult, type PieceKind, type Player, type PlayerView, type Variant } from '#lib/engine/types.ts';
import { API } from '#lib/paths.ts';
import { PIECES } from '#lib/pieces.ts';
import type { StampEvent, StampNotes } from '#lib/play/types.ts';

/** `GET /api/replays/{local_ref}`, or the public copy at `GET /api/shared/{token}`: see docs/PROTOCOL.md. */
export interface ReplayBundle {
	replay_format: number;
	game: string;
	variant: Variant;
	rules_rev: number;
	engine_build: string;
	/** Not in a public copy, and neither is the room code. */
	seed?: string;
	/** Only in a public copy: the seat of whoever made the link. */
	shared_by?: Player;
	header: {
		/** `bot` is only in a public copy. */
		seats: { seat: Player; display_name: string | null; symbol: string; bot?: Difficulty }[];
		room_code?: string;
		outcome: GameResult | null;
	};
	record: GameRecord;
	steps: { idx: number; actor_seat: Player | null; label: string; view_after: PlayerView }[];
}

/** Everything the page shows, whatever it was loaded from. */
export interface Loaded {
	record: GameRecord;
	names: Record<Player, string | null>;
	/** One label per step, "Start" first, when the source carried them. */
	labels: string[] | null;
	/** The server bundle, kept so it can be exported unchanged. */
	bundle: ReplayBundle | null;
	localRef: string | null;
	/** The stamps the player put on during the game, when this device kept them. Absent from older saves. */
	notes: StampNotes;
	/** The seat this device played, when it kept that: the replay opens from that side. */
	seat: Player | null;
	/**
	 * The bundle's rules differ from this engine's: show its stored per-step views instead of
	 * rebuilding them.
	 */
	frozen: boolean;
}

export class ReplayError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'ReplayError';
	}
}

/** The bundle layout and rules revision this build can play (`REPLAY_FORMAT`, core `RULES_REV`). */
export const REPLAY_FORMAT = 1;
export const RULES_REV = 2;

export const UNSUPPORTED_MESSAGE = "This replay was recorded by an older version and can't be played here.";

/** A replay this build cannot show; `text` is the original JSON, still offered for download. */
export class ReplayUnsupported extends ReplayError {
	constructor(readonly text: string) {
		super(UNSUPPORTED_MESSAGE);
		this.name = 'ReplayUnsupported';
	}
}

const isView = (value: unknown): boolean => isObject(value) && Array.isArray(value.pieces) && typeof value.phase === 'string';

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);

function isRecord(value: unknown): value is GameRecord {
	return isObject(value) && Array.isArray(value.actions) && isObject(value.layouts);
}

const nameOf = (value: unknown): string | null => (typeof value === 'string' ? value : null);

const isEvent = (value: unknown): value is StampEvent =>
	isObject(value) &&
	Number.isInteger(value.ply) &&
	Number.isInteger(value.id) &&
	(value.kind === null || (typeof value.kind === 'string' && value.kind in PIECES));

/** Reads a saved stamp log, dropping anything malformed rather than refusing the replay. */
export function parseNotes(value: unknown): StampNotes {
	const notes: StampNotes = {};
	if (!isObject(value)) return notes;
	for (const seat of ['south', 'north'] as const) {
		const log = value[seat];
		if (Array.isArray(log)) {
			const events = log.filter(isEvent).map((event) => ({ ply: event.ply, id: event.id, kind: event.kind as PieceKind | null }));
			if (events.length) notes[seat] = events;
		}
	}
	return notes;
}

const seatOf = (value: unknown): Player | null => (value === 'south' || value === 'north' ? value : null);

const hasNotes = (notes: StampNotes | undefined): notes is StampNotes => !!notes && Object.keys(notes).length > 0;

/**
 * Reads pasted or uploaded JSON: a replay bundle, a bare `GameRecord`, or anything that holds one
 * under `record` (a saved `game_over` frame, or what this page exports).
 */
export function parseReplay(text: string, localRef: string | null = null): Loaded {
	let value: unknown;
	try {
		value = JSON.parse(text);
	} catch {
		throw new ReplayError('That is not JSON.');
	}
	if (isObject(value) && Array.isArray(value.steps) && isRecord(value.record)) {
		if (value.replay_format !== REPLAY_FORMAT) throw new ReplayUnsupported(text);
		const bundle = value as unknown as ReplayBundle;
		const frozen = value.rules_rev !== RULES_REV;
		if (frozen && (bundle.steps.length !== stepCount(bundle.record) || !bundle.steps.every((step) => isView(step?.view_after)))) {
			throw new ReplayUnsupported(text);
		}
		const names: Record<Player, string | null> = { south: null, north: null };
		for (const seat of bundle.header?.seats ?? []) {
			if (seat.seat === 'south' || seat.seat === 'north') names[seat.seat] = nameOf(seat.display_name);
		}
		return {
			record: bundle.record,
			names,
			labels: bundle.steps.map((step) => String(step.label)),
			bundle,
			localRef,
			notes: parseNotes(value.stamps),
			seat: seatOf(value.seat),
			frozen
		};
	}
	const record = isRecord(value) ? value : isObject(value) && isRecord(value.record) ? value.record : null;
	if (!record) throw new ReplayError('No game record found in that file.');
	const given = isObject(value) && isObject(value.names) ? value.names : {};
	return {
		record,
		names: { south: nameOf(given.south), north: nameOf(given.north) },
		labels: null,
		bundle: null,
		localRef,
		notes: parseNotes(isObject(value) ? value.stamps : undefined),
		seat: isObject(value) ? seatOf(value.seat) : null,
		frozen: false
	};
}

/** The number of steps, counting the start position. */
export const stepCount = (record: GameRecord): number => record.actions.length + 1;

export function clampStep(step: number, record: GameRecord): number {
	if (!Number.isFinite(step)) return 0;
	return Math.min(stepCount(record) - 1, Math.max(0, Math.trunc(step)));
}

/**
 * The id a replay is kept under, from a link: written as this server writes it, or as the
 * hyphenated UUID that accounts history links it with. Null for anything else.
 */
export function parseLocalRef(text: string | null | undefined): string | null {
	return text && /^([0-9a-f]{32}|[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12})$/.test(text) ? text.replaceAll('-', '') : null;
}

export const replayUrl = (localRef: string): string => `${API}/replays/${encodeURIComponent(localRef)}`;
export const sharedUrl = (token: string): string => `${API}/shared/${encodeURIComponent(token)}`;
export const replayPageHref = (localRef: string): string =>
	resolve('/replay/[ref]', { ref: encodeURIComponent(localRef) });

/**
 * Where a finished game can be stepped through: the server's replay when this player may open it
 * (`localRef`), else the copy `kept` on this device, else nowhere.
 */
export function replayTarget(localRef: string | null, kept: boolean): string | null {
	if (localRef) return replayPageHref(localRef);
	return kept ? resolve('/replay?from=device') : null;
}

const botOf = (value: unknown): Difficulty | null => DIFFICULTIES.find((difficulty) => difficulty === value) ?? null;

/** The bots a public copy names. Null for a bundle that does not say. */
export function bundleBots(loaded: Loaded): BotSeats | null {
	if (!loaded.bundle?.shared_by) return null;
	const bot = (seat: Player) => botOf(loaded.bundle?.header.seats.find((entry) => entry.seat === seat)?.bot);
	return { south: bot('south'), north: bot('north') };
}

/** A bundle's stored view of one step, for replays this engine cannot rebuild. */
export function storedView(loaded: Loaded, step: number): PlayerView | null {
	const view = loaded.bundle?.steps[step]?.view_after;
	return view && isView(view) ? view : null;
}

/**
 * What the page exports: the server bundle when there is one, else the record and names. Your
 * stamps are private notes, so they go along only when asked for.
 */
export function exportJson(loaded: Loaded, withNotes = false): string {
	const stamps = withNotes && hasNotes(loaded.notes) ? { stamps: loaded.notes } : {};
	if (loaded.bundle) return JSON.stringify({ ...loaded.bundle, ...stamps });
	return JSON.stringify({ record: loaded.record, names: loaded.names, ...stamps });
}

export function exportFileName(loaded: Loaded): string {
	const game = loaded.record.variant ?? 'field_tactics';
	const id = loaded.localRef ?? loaded.bundle?.header.room_code ?? 'game';
	return `${game}-replay-${id}.json`;
}

/** A finished game on this device, handed to the replay page in another tab. */
export const LAST_REPLAY_KEY = 'stratego.replay.last';

export function stashReplay(
	storage: Pick<Storage, 'setItem'>,
	record: GameRecord,
	names: Record<Player, string | null>,
	notes: StampNotes = {},
	seat: Player | null = null
): boolean {
	try {
		storage.setItem(
			LAST_REPLAY_KEY,
			JSON.stringify({ record, names, ...(hasNotes(notes) ? { stamps: notes } : {}), ...(seat ? { seat } : {}) })
		);
		return true;
	} catch {
		return false;
	}
}

export function loadStashed(storage: Pick<Storage, 'getItem'>): Loaded | null {
	try {
		const text = storage.getItem(LAST_REPLAY_KEY);
		return text ? parseReplay(text) : null;
	} catch {
		return null;
	}
}

const LAST_BOTS_KEY = 'stratego.replay.last.bots';

/** Keeps which seats of the stashed game were bots beside it, so the replay itself stays as it was. */
export function saveLastBots(storage: Pick<Storage, 'setItem'>, bots: BotSeats): void {
	try {
		storage.setItem(LAST_BOTS_KEY, JSON.stringify(bots));
	} catch {
		// Storage full or blocked: the replay still works, just without the strength.
	}
}

export function loadLastBots(storage: Pick<Storage, 'getItem'>): BotSeats | null {
	try {
		const text = storage.getItem(LAST_BOTS_KEY);
		const value: unknown = text ? JSON.parse(text) : null;
		if (!isObject(value)) return null;
		return { south: botOf(value.south), north: botOf(value.north) };
	} catch {
		return null;
	}
}

const notesKey = (localRef: string) => `stratego.stamps:${localRef}`;

/** Keeps your seat and stamps from an online game on this device, next to the server's replay id. */
export function saveNotes(storage: Pick<Storage, 'setItem'>, localRef: string, notes: StampNotes, seat: Player | null): void {
	if (!seat && !hasNotes(notes)) return;
	try {
		storage.setItem(notesKey(localRef), JSON.stringify({ stamps: notes, seat }));
	} catch {
		// Storage full or blocked: the replay still works, just without stamps.
	}
}

/** What this device kept about a server replay: nothing, for a game played elsewhere. */
export function loadNotes(storage: Pick<Storage, 'getItem'>, localRef: string): { notes: StampNotes; seat: Player | null } {
	try {
		const text = storage.getItem(notesKey(localRef));
		const value: unknown = text ? JSON.parse(text) : null;
		return isObject(value) ? { notes: parseNotes(value.stamps), seat: seatOf(value.seat) } : { notes: {}, seat: null };
	} catch {
		return { notes: {}, seat: null };
	}
}
