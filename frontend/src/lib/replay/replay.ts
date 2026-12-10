// What the replay page can load, and the small pure rules around stepping through it.
// A replay is always a finished game's record; views are rebuilt from it by the engine.

import type { GameRecord, GameResult, Player, PlayerView, Variant } from '#lib/engine/types.ts';

/** `GET /api/replays/{local_ref}`: see docs/PROTOCOL.md. */
export interface ReplayBundle {
	replay_format: number;
	game: string;
	variant: Variant;
	rules_rev: number;
	engine_build: string;
	seed: string;
	header: {
		seats: { seat: Player; display_name: string | null; symbol: string }[];
		room_code: string;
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
}

export class ReplayError extends Error {
	constructor(message: string) {
		super(message);
		this.name = 'ReplayError';
	}
}

const isObject = (value: unknown): value is Record<string, unknown> =>
	typeof value === 'object' && value !== null && !Array.isArray(value);

function isRecord(value: unknown): value is GameRecord {
	return isObject(value) && Array.isArray(value.actions) && isObject(value.layouts);
}

const nameOf = (value: unknown): string | null => (typeof value === 'string' ? value : null);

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
		if (value.replay_format !== 1) throw new ReplayError('That replay was made by a newer version of the site.');
		const bundle = value as unknown as ReplayBundle;
		const names: Record<Player, string | null> = { south: null, north: null };
		for (const seat of bundle.header?.seats ?? []) {
			if (seat.seat === 'south' || seat.seat === 'north') names[seat.seat] = nameOf(seat.display_name);
		}
		return {
			record: bundle.record,
			names,
			labels: bundle.steps.map((step) => String(step.label)),
			bundle,
			localRef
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
		localRef
	};
}

/** The number of steps, counting the start position. */
export const stepCount = (record: GameRecord): number => record.actions.length + 1;

export function clampStep(step: number, record: GameRecord): number {
	if (!Number.isFinite(step)) return 0;
	return Math.min(stepCount(record) - 1, Math.max(0, Math.trunc(step)));
}

/** The server's replay ids: 32 lowercase hex characters. */
export function isLocalRef(text: string | null | undefined): text is string {
	return typeof text === 'string' && /^[0-9a-f]{32}$/.test(text);
}

export const replayUrl = (localRef: string): string => `/api/replays/${encodeURIComponent(localRef)}`;
export const replayPageHref = (localRef: string): string => `/replay?ref=${encodeURIComponent(localRef)}`;

/** What the page exports: the server bundle when there is one, else the record and names. */
export function exportJson(loaded: Loaded): string {
	if (loaded.bundle) return JSON.stringify(loaded.bundle);
	return JSON.stringify({ record: loaded.record, names: loaded.names });
}

export function exportFileName(loaded: Loaded): string {
	const game = loaded.record.variant ?? 'field_tactics';
	const id = loaded.localRef ?? loaded.bundle?.header.room_code ?? 'game';
	return `${game}-replay-${id}.json`;
}

/** A finished game on this device, handed to the replay page in another tab. */
export const LAST_REPLAY_KEY = 'replay:last';

export function stashReplay(
	storage: Pick<Storage, 'setItem'>,
	record: GameRecord,
	names: Record<Player, string | null>
): boolean {
	try {
		storage.setItem(LAST_REPLAY_KEY, JSON.stringify({ record, names }));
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
