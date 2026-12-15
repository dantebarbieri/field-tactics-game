import { describe, expect, it } from 'vitest';
import type { GameRecord } from '../engine/types';
import {
	backoff,
	buildSubmission,
	enqueue,
	flush,
	LOCAL_HISTORY_PATH,
	MAX_QUEUED,
	queued,
	sendOne,
	shouldRecord,
	type SendDeps
} from './localHistory';

class MemoryStorage implements Storage {
	private items = new Map<string, string>();
	get length() {
		return this.items.size;
	}
	clear() {
		this.items.clear();
	}
	getItem(key: string) {
		return this.items.get(key) ?? null;
	}
	key(index: number) {
		return [...this.items.keys()][index] ?? null;
	}
	removeItem(key: string) {
		this.items.delete(key);
	}
	setItem(key: string, value: string) {
		this.items.set(key, value);
	}
}

const record = { variant: 'stratego', rules: {}, first: 'south', layouts: { south: [], north: [] }, actions: [] } as unknown as GameRecord;

function submission(id: string) {
	return buildSubmission({
		clientGameId: id,
		engineBuild: 'test',
		startedAt: new Date(0),
		endedAt: new Date(60_000),
		humanSeat: 'north',
		difficulty: 'general',
		record
	});
}

function deps(storage: Storage, statuses: (number | 'network')[], body: unknown = {}) {
	const calls: { auth: string; body: string }[] = [];
	const forced: boolean[] = [];
	let now = 1_000;
	const result: SendDeps & { calls: typeof calls; forced: boolean[]; advance: (ms: number) => void } = {
		storage,
		calls,
		forced,
		advance: (ms) => (now += ms),
		now: () => now,
		token: async (force) => {
			forced.push(force);
			return force ? 'fresh' : 'stale';
		},
		fetch: (async (url: string, init: RequestInit) => {
			expect(url).toBe(LOCAL_HISTORY_PATH);
			calls.push({ auth: (init.headers as Record<string, string>).authorization, body: String(init.body) });
			const status = statuses.shift() ?? 500;
			if (status === 'network') throw new TypeError('offline');
			return new Response(JSON.stringify(body), { status });
		}) as typeof fetch
	};
	return result;
}

describe('local game history', () => {
	it('records only finished games against the computer by a full account', () => {
		expect(shouldRecord('bot', 'full', true)).toBe(true);
		expect(shouldRecord('hotseat', 'full', true)).toBe(false);
		expect(shouldRecord('bot', 'guest', true)).toBe(false);
		expect(shouldRecord('bot', null, true)).toBe(false);
		expect(shouldRecord('bot', 'full', false)).toBe(false);
	});

	it('builds the submission the server expects', () => {
		const body = submission('g1');
		expect(body).toMatchObject({ schema: 1, client_game_id: 'g1', human_seat: 1, record: { difficulty: 'general', game: record } });
		expect(body.ended_at).toBe('1970-01-01T00:01:00.000Z');
	});

	it('saves before sending and keeps at most fifty, dropping the oldest', () => {
		const storage = new MemoryStorage();
		for (let i = 0; i < MAX_QUEUED + 3; i++) enqueue(storage, submission(`g${i}`), i);
		const left = queued(storage);
		expect(left).toHaveLength(MAX_QUEUED);
		expect(left[0].id).toBe('g3');
		expect(JSON.parse(left[0].body).client_game_id).toBe('g3');
	});

	it('removes a game once the server stored it and reports the replay', async () => {
		const storage = new MemoryStorage();
		const entry = enqueue(storage, submission('g'), 0);
		const d = deps(storage, [200], { status: 'stored', local_ref: 'abc', replay_url: '/replay/abc' });
		expect(await sendOne(d, entry)).toEqual({ kind: 'saved', saved: { local_ref: 'abc', replay_url: '/replay/abc' } });
		expect(d.calls[0].body).toBe(entry.body);
		expect(queued(storage)).toHaveLength(0);
	});

	it('drops a game the server refused for good', async () => {
		for (const status of [409, 422]) {
			const storage = new MemoryStorage();
			const entry = enqueue(storage, submission('g'), 0);
			expect(await sendOne(deps(storage, [status]), entry)).toEqual({ kind: 'done' });
			expect(queued(storage)).toHaveLength(0);
		}
	});

	it('keeps a game with a growing backoff on network errors, 5xx and 429', async () => {
		const storage = new MemoryStorage();
		enqueue(storage, submission('g'), 0);
		const d = deps(storage, ['network', 503, 429]);
		await flush(d);
		let [entry] = queued(storage);
		expect(entry.attempts).toBe(1);
		expect(entry.nextAt).toBe(1_000 + backoff(1));
		await flush(d);
		expect(d.calls).toHaveLength(1);
		d.advance(backoff(1));
		await flush(d);
		d.advance(backoff(2));
		await flush(d);
		[entry] = queued(storage);
		expect(entry.attempts).toBe(3);
		expect(backoff(2)).toBeGreaterThan(backoff(1));
	});

	it('refreshes the token once on 401 and keeps the game if it is still refused', async () => {
		const storage = new MemoryStorage();
		const entry = enqueue(storage, submission('g'), 0);
		const d = deps(storage, [401, 401]);
		expect(await sendOne(d, entry)).toEqual({ kind: 'kept' });
		expect(d.forced).toEqual([false, true]);
		expect(d.calls.map((c) => c.auth)).toEqual(['Bearer stale', 'Bearer fresh']);
		expect(queued(storage)).toHaveLength(1);

		const ok = deps(storage, [401, 200], { status: 'duplicate', local_ref: 'r', replay_url: '/replay/r' });
		expect((await sendOne(ok, entry)).kind).toBe('saved');
		expect(queued(storage)).toHaveLength(0);
	});

	it('sends nothing when nobody is signed in', async () => {
		const storage = new MemoryStorage();
		enqueue(storage, submission('g'), 0);
		const d = deps(storage, []);
		d.token = async () => null;
		await flush(d);
		expect(d.calls).toHaveLength(0);
		expect(queued(storage)).toHaveLength(1);
	});
});
