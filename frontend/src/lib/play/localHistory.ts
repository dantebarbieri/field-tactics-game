// History for games played on this page against the computer. The game server replays each
// finished game with its own engine before it is stored and shown in the player's history, so
// the browser only has to deliver it: it is saved here first and sent in the background, and
// kept for another try when the network or the server is not available.

import type { Difficulty, GameRecord, Player } from '#lib/engine/types.ts';
import { API } from '#lib/paths.ts';
import { RULES_REV } from '#lib/replay/replay.ts';

export const LOCAL_HISTORY_PATH = `${API}/history/local`;
const STORAGE_PREFIX = 'stratego.local-history:';
/** At most this many games wait to be sent; the oldest are dropped first. */
export const MAX_QUEUED = 50;
const BASE_BACKOFF_MS = 5_000;
const MAX_BACKOFF_MS = 30 * 60_000;

export interface LocalSubmission {
	schema: 1;
	client_game_id: string;
	rules_rev: number;
	engine_build: string;
	started_at: string;
	ended_at: string;
	human_seat: 0 | 1;
	record: { difficulty: Difficulty; game: GameRecord };
}

/** A submission waiting to be sent: the exact body, so a resend is recognized as the same game. */
export interface QueuedSubmission {
	id: string;
	body: string;
	queuedAt: number;
	attempts: number;
	nextAt: number;
}

export interface SavedResult {
	local_ref: string;
	replay_url: string;
}

/** Only a finished game against the computer, played by someone signed in with a full account. */
export function shouldRecord(kind: 'bot' | 'hotseat', accountKind: string | null | undefined, over: boolean): boolean {
	return kind === 'bot' && accountKind === 'full' && over;
}

export function buildSubmission(options: {
	clientGameId: string;
	engineBuild: string;
	startedAt: Date;
	endedAt: Date;
	humanSeat: Player;
	difficulty: Difficulty;
	record: GameRecord;
}): LocalSubmission {
	return {
		schema: 1,
		client_game_id: options.clientGameId,
		rules_rev: RULES_REV,
		engine_build: options.engineBuild,
		started_at: options.startedAt.toISOString(),
		ended_at: options.endedAt.toISOString(),
		human_seat: options.humanSeat === 'south' ? 0 : 1,
		record: { difficulty: options.difficulty, game: options.record }
	};
}

export function queued(storage: Storage): QueuedSubmission[] {
	const out: QueuedSubmission[] = [];
	for (let i = 0; i < storage.length; i++) {
		const key = storage.key(i);
		if (!key?.startsWith(STORAGE_PREFIX)) continue;
		try {
			const entry = JSON.parse(storage.getItem(key) ?? '') as QueuedSubmission;
			if (entry && typeof entry.body === 'string') out.push(entry);
		} catch {
			storage.removeItem(key);
		}
	}
	return out.sort((a, b) => a.queuedAt - b.queuedAt);
}

function save(storage: Storage, entry: QueuedSubmission): void {
	storage.setItem(STORAGE_PREFIX + entry.id, JSON.stringify(entry));
}

function drop(storage: Storage, id: string): void {
	storage.removeItem(STORAGE_PREFIX + id);
}

/** Saves a submission before it is sent. Keeps at most `MAX_QUEUED`, dropping the oldest. */
export function enqueue(storage: Storage, submission: LocalSubmission, now: number): QueuedSubmission {
	const entry: QueuedSubmission = {
		id: submission.client_game_id,
		body: JSON.stringify(submission),
		queuedAt: now,
		attempts: 0,
		nextAt: now
	};
	save(storage, entry);
	const all = queued(storage);
	for (const old of all.slice(0, Math.max(0, all.length - MAX_QUEUED))) drop(storage, old.id);
	return entry;
}

export function backoff(attempts: number): number {
	return Math.min(MAX_BACKOFF_MS, BASE_BACKOFF_MS * 2 ** Math.max(0, attempts - 1));
}

export interface SendDeps {
	storage: Storage;
	fetch: typeof fetch;
	/** A game token; `force` asks for a fresh one. `null` when nobody is signed in. */
	token: (force: boolean) => Promise<string | null>;
	now: () => number;
}

export type SendResult =
	| { kind: 'saved'; saved: SavedResult }
	| { kind: 'done' }
	| { kind: 'retry' }
	| { kind: 'kept' };

/**
 * Sends one queued game. It is removed once the server has decided (2xx, 409 or 422), kept with
 * a backoff on network errors, 5xx and 429, and kept as is when the token is refused twice
 * (it goes out after the next sign-in).
 */
export async function sendOne(deps: SendDeps, entry: QueuedSubmission): Promise<SendResult> {
	let response: Response | null = null;
	try {
		for (const force of [false, true]) {
			const token = await deps.token(force);
			if (!token) return { kind: 'kept' };
			response = await deps.fetch(LOCAL_HISTORY_PATH, {
				method: 'POST',
				headers: { 'content-type': 'application/json', authorization: `Bearer ${token}` },
				body: entry.body
			});
			if (response.status !== 401) break;
		}
	} catch {
		response = null;
	}
	if (response?.status === 401) return { kind: 'kept' };
	if (response && (response.ok || response.status === 409 || response.status === 422)) {
		drop(deps.storage, entry.id);
		if (response.ok) {
			const body = (await response.json().catch(() => null)) as { status?: string } & Partial<SavedResult> | null;
			if ((body?.status === 'stored' || body?.status === 'duplicate') && body.local_ref && body.replay_url) {
				return { kind: 'saved', saved: { local_ref: body.local_ref, replay_url: body.replay_url } };
			}
		}
		return { kind: 'done' };
	}
	const attempts = entry.attempts + 1;
	save(deps.storage, { ...entry, attempts, nextAt: deps.now() + backoff(attempts) });
	return { kind: 'retry' };
}

/** Sends every queued game that is due. Calls `onSaved` for each one the server stored. */
export async function flush(deps: SendDeps, onSaved?: (id: string, saved: SavedResult) => void): Promise<void> {
	const now = deps.now();
	for (const entry of queued(deps.storage)) {
		if (entry.nextAt > now) continue;
		const result = await sendOne(deps, entry);
		if (result.kind === 'saved') onSaved?.(entry.id, result.saved);
		if (result.kind === 'kept') return;
	}
}
