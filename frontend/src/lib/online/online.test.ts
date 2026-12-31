import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { PlayerView, RuleSet } from '../engine/types';
import { AccountsError, type AccountsClient } from '@danteb/accounts-client';
import { accountStore } from './account.svelte';
import { accountsFor, isSignedOut, seatToken } from './accounts';
import { createRoom, joinRoom, myRooms } from './api';
import { backoffMs, closePolicy, formatClock, inviteLink, normalizeCode, parseInvite, socketUrl, timerLabel } from './protocol';
import type { RoomSummary } from './protocol';
import { loadSaved, saveRoom } from './saved';
import { presence, remaining, rematchOffer, shortTimer } from './room';
import { OnlineSession, type SocketLike } from './session.svelte';

class FakeSocket implements SocketLike {
	static all: FakeSocket[] = [];
	readyState = 0;
	onopen: ((event: unknown) => void) | null = null;
	onmessage: ((event: { data: unknown }) => void) | null = null;
	onclose: ((event: { code: number }) => void) | null = null;
	onerror: ((event: unknown) => void) | null = null;
	sent: string[] = [];

	constructor(readonly url: string) {
		FakeSocket.all.push(this);
	}

	send(data: string) {
		this.sent.push(data);
	}

	close() {
		this.readyState = 3;
	}

	open() {
		this.readyState = 1;
		this.onopen?.({});
	}

	push(frame: object) {
		this.onmessage?.({ data: JSON.stringify(frame) });
	}

	drop(code = 1006) {
		this.readyState = 3;
		this.onclose?.({ code });
	}

	frames() {
		return this.sent.map((text) => JSON.parse(text));
	}
}

const rules = { lateral_movement: 'one_space' } as RuleSet;

function room(extra: Partial<RoomSummary> = {}): RoomSummary {
	return {
		code: 'K7QXD',
		phase: 'setup',
		names: { south: 'Ann', north: 'Ben' },
		connected: { south: true, north: true },
		spectators: 0,
		rules,
		timer_seconds: null,
		rematch: { south: false, north: false },
		games: 1,
		abandon: null,
		...extra
	};
}

function view(extra: Partial<PlayerView> = {}): PlayerView {
	return {
		variant: 'field_tactics',
		viewer: 'south',
		phase: 'setup',
		rules,
		turn: null,
		first: null,
		ply: 0,
		idle_plies: 0,
		pieces: [],
		captured: { south: [], north: [] },
		legal_moves: [],
		last_move: null,
		prior_move: null,
		your_flag: null,
		result: null,
		setup: {
			ready: { south: false, north: false },
			placed: { south: 0, north: 0 },
			yours: { placements: [], pool: [{ kind: 'general', remaining: 1 }], no_immovables: [] }
		},
		...extra
	};
}

const welcome = (role: 'south' | 'north' | 'spectator' = 'south', extra: object = {}) => ({
	type: 'welcome',
	role,
	room: room(),
	view: view({ viewer: role === 'spectator' ? null : role }),
	deadline: null,
	...extra
});

let clockNow = 0;

function start(role: 'south' | 'north' | 'spectator' = 'south', onForget?: () => void) {
	const session = new OnlineSession({
		code: 'K7QXD',
		token: 'secret-token',
		role,
		createSocket: (url) => new FakeSocket(url),
		location: { protocol: 'https:', host: 'example.test' },
		now: () => clockNow,
		random: () => 0.5,
		onForget
	});
	return { session, socket: () => FakeSocket.all[FakeSocket.all.length - 1] };
}

beforeEach(() => {
	FakeSocket.all = [];
	clockNow = 0;
	vi.useFakeTimers();
});

afterEach(() => {
	vi.useRealTimers();
});

describe('room codes and links', () => {
	it('accepts a typed code, a pasted link and nothing else', () => {
		expect(normalizeCode(' k7qxd ')).toBe('K7QXD');
		expect(normalizeCode('K7QX')).toBeNull();
		expect(normalizeCode('K7QXO')).toBeNull();
		expect(parseInvite('https://games.example/stratego/online?code=k7qxd')).toBe('K7QXD');
		expect(parseInvite('/online?code=K7QXD&x=1')).toBe('K7QXD');
		expect(parseInvite('hello world')).toBeNull();
		expect(parseInvite('')).toBeNull();
	});

	it('builds the invitation link and the socket address', () => {
		expect(inviteLink('https://games.example', 'K7QXD')).toBe('https://games.example/stratego/online?code=K7QXD');
		expect(socketUrl({ protocol: 'https:', host: 'a.test' }, 'K7QXD', 'tok')).toBe('wss://a.test/stratego/api/rooms/K7QXD/ws?token=tok');
		expect(socketUrl({ protocol: 'http:', host: 'localhost:5173' }, 'K7QXD', 'tok')).toMatch(/^ws:\/\/localhost:5173\//);
	});

	it('formats clocks and timer choices', () => {
		expect(formatClock(65_000)).toBe('1:05');
		expect(formatClock(-5)).toBe('0:00');
		expect(timerLabel(null)).toBe('No timer');
		expect(timerLabel(120)).toBe('2 min per turn');
		expect(timerLabel(30)).toBe('30 s per turn');
	});
});

describe('reconnect policy', () => {
	it('backs off from 1 s up to 15 s', () => {
		const middle = () => 0.5;
		expect([0, 1, 2, 3, 4, 5, 9].map((n) => backoffMs(n, middle))).toEqual([1000, 2000, 4000, 8000, 15000, 15000, 15000]);
		expect(backoffMs(0, () => 0)).toBeLessThan(1000);
		expect(backoffMs(20, () => 1)).toBe(15000);
	});

	it('forgets a seat that is gone and keeps one that was only replaced', () => {
		expect(closePolicy(4401)).toMatchObject({ retry: false, forget: true });
		expect(closePolicy(4404)).toMatchObject({ retry: false, forget: true });
		expect(closePolicy(4409)).toMatchObject({ retry: false, forget: false });
		expect(closePolicy(4400)).toMatchObject({ retry: false });
		expect(closePolicy(1006)).toEqual({ retry: true, minDelayMs: 0 });
		expect(closePolicy(4503)).toEqual({ retry: true, minDelayMs: 5000 });
	});

	it('waits out a server update and gives up on a game that could not be restored', () => {
		expect(closePolicy(1012)).toEqual({ retry: true, minDelayMs: 3000 });
		expect(closePolicy(4410)).toMatchObject({ retry: false, forget: true, reason: 'gone' });
	});
});

describe('OnlineSession', () => {
	it('is not live until the server has sent a welcome', () => {
		const { session, socket } = start();
		expect(socket().url).toBe('wss://example.test/stratego/api/rooms/K7QXD/ws?token=secret-token');
		socket().open();
		expect(session.live).toBe(false);
		expect(session.hasView).toBe(false);
		socket().push(welcome());
		expect(session.live).toBe(true);
		expect(session.hasView).toBe(true);
		expect(session.viewer).toBe('south');
		expect(session.names).toEqual({ south: 'Ann', north: 'Ben' });
		session.dispose();
	});

	it('refuses actions while offline instead of queueing them', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		const first = socket();
		first.drop(1006);
		expect(session.connection).toBe('reconnecting');
		expect(session.live).toBe(false);

		expect(session.place('general', { row: 5, col: 0 })).toBe(false);
		expect(session.notice).toMatch(/offline/i);
		expect(await session.resign()).toBe(false);
		expect(await session.move({ from: { row: 4, col: 1 }, to: { row: 3, col: 1 } })).toBe(false);

		await vi.advanceTimersByTimeAsync(1000);
		const second = socket();
		expect(second).not.toBe(first);
		second.open();
		// still not live, and nothing was held back to be sent now
		expect(session.live).toBe(false);
		expect(second.sent).toEqual([]);
		second.push(welcome());
		expect(session.live).toBe(true);
		expect(second.sent).toEqual([]);
		expect(session.notice).toBeNull();
		session.dispose();
	});

	it('reconnects with growing delays and the same token', async () => {
		const { session, socket } = start();
		socket().drop(1006);
		expect(FakeSocket.all).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(999);
		expect(FakeSocket.all).toHaveLength(1);
		await vi.advanceTimersByTimeAsync(1);
		expect(FakeSocket.all).toHaveLength(2);
		socket().drop(1006);
		await vi.advanceTimersByTimeAsync(1999);
		expect(FakeSocket.all).toHaveLength(2);
		await vi.advanceTimersByTimeAsync(1);
		expect(FakeSocket.all).toHaveLength(3);
		expect(socket().url).toContain('token=secret-token');
		expect(session.connection).toBe('connecting');
		expect(session.attempts).toBe(2);
		session.dispose();
	});

	it('stops and forgets the saved seat when the token is refused', () => {
		const forget = vi.fn();
		const { session, socket } = start('south', forget);
		socket().drop(4401);
		expect(session.connection).toBe('closed');
		expect(session.closed?.reason).toBe('invalid');
		expect(forget).toHaveBeenCalledOnce();
		vi.advanceTimersByTime(60_000);
		expect(FakeSocket.all).toHaveLength(1);
	});

	it('finds out on return that the room closed while the page was away', async () => {
		const forget = vi.fn();
		const { session, socket } = start('south', forget);
		socket().open();
		socket().push(welcome());
		session.offline();
		await vi.advanceTimersByTimeAsync(11 * 60_000);
		expect(session.connection).toBe('reconnecting');
		expect(forget).not.toHaveBeenCalled();
		socket().drop(1006);
		session.nudge();
		socket().open();
		socket().drop(4404);
		expect(session.connection).toBe('closed');
		expect(forget).toHaveBeenCalledExactlyOnceWith('gone');
	});

	it('dials again when a connection attempt hangs on return', async () => {
		const session = new OnlineSession({
			code: 'K7QXD',
			token: 'tok',
			role: 'south',
			persistent: true,
			createSocket: (url) => new FakeSocket(url),
			location: { protocol: 'https:', host: 'example.test' },
			now: () => clockNow,
			random: () => 0.5
		});
		session.nudge();
		await vi.advanceTimersByTimeAsync(6000);
		expect(FakeSocket.all).toHaveLength(2);
		session.dispose();
	});

	it('does not forget a seat that another tab took over', () => {
		const forget = vi.fn();
		const { session, socket } = start('south', forget);
		socket().open();
		socket().push(welcome());
		socket().drop(4409);
		expect(session.connection).toBe('closed');
		expect(session.closed?.reason).toBe('replaced');
		expect(forget).not.toHaveBeenCalled();
	});

	it('sends setup and play actions as the server expects them', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		session.place('general', { row: 5, col: 2 });
		session.remove({ row: 5, col: 2 });
		session.clear();
		session.randomFill();
		expect(await session.ready()).toBe(true);
		await session.move({ from: { row: 4, col: 1 }, to: { row: 3, col: 1 } });
		await session.resign();
		session.rematch(true);
		expect(socket().frames()).toEqual([
			{ type: 'setup', action: 'place', kind: 'general', row: 5, col: 2 },
			{ type: 'setup', action: 'remove', row: 5, col: 2 },
			{ type: 'setup', action: 'clear' },
			{ type: 'setup', action: 'random_fill' },
			{ type: 'setup', action: 'random_fill' },
			{ type: 'setup', action: 'ready' },
			{ type: 'move', from: { row: 4, col: 1 }, to: { row: 3, col: 1 } },
			{ type: 'resign' },
			{ type: 'rematch', vote: true }
		]);
		session.dispose();
	});

	it('deals what is left before pressing ready, and only then', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(
			welcome('south', {
				view: view({ setup: { ready: { south: false, north: false }, placed: { south: 23, north: 0 }, yours: { placements: [], pool: [{ kind: 'general', remaining: 0 }], no_immovables: [] } } })
			})
		);
		await session.ready();
		expect(socket().frames()).toEqual([{ type: 'setup', action: 'ready' }]);
		session.dispose();
	});

	it('moves a setup piece as a remove then a place', () => {
		const { session, socket } = start();
		socket().open();
		socket().push(
			welcome('south', {
				view: view({
					setup: {
						ready: { south: false, north: false },
						placed: { south: 1, north: 0 },
						yours: { placements: [{ pos: { row: 5, col: 2 }, kind: 'general' }], pool: [], no_immovables: [] }
					}
				})
			})
		);
		expect(session.moveSetup({ row: 5, col: 2 }, { row: 6, col: 3 })).toBe(true);
		expect(socket().frames()).toEqual([
			{ type: 'setup', action: 'remove', row: 5, col: 2 },
			{ type: 'setup', action: 'place', kind: 'general', row: 6, col: 3 }
		]);
		// the other half of the board is not yours
		expect(session.moveSetup({ row: 5, col: 2 }, { row: 1, col: 3 })).toBe(false);
		expect(session.notice).toMatch(/own half/);
		expect(socket().sent).toHaveLength(2);
		session.dispose();
	});

	it('lets a spectator watch but not act', async () => {
		const { session, socket } = start('spectator');
		socket().open();
		socket().push(welcome('spectator'));
		expect(session.viewer).toBeNull();
		expect(session.spectating).toBe(true);
		expect(await session.resign()).toBe(false);
		expect(session.notice).toMatch(/watch/i);
		expect(socket().sent).toEqual([]);
		session.stamp(7, 'general');
		expect(session.stamps()).toEqual({});
		session.dispose();
	});

	it('shows what the server says and explains its refusals', () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		socket().push({ type: 'error', code: 'not_your_turn', message: 'raw' });
		expect(session.notice).toBe('It is not your turn.');
		socket().push({ type: 'error', code: 'something_new', message: 'The server said this.' });
		expect(session.notice).toBe('The server said this.');
		socket().push({ type: 'view', game: 1, view: view({ phase: 'play', ply: 1 }), report: null, deadline: { player: 'north', remaining_ms: 30_000 } });
		expect(session.view.phase).toBe('play');
		expect(session.clock).toEqual({ player: 'north', endsAt: 30_000 });
		session.dispose();
	});

	it('holds actions through a server pause and resends them in order', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome('south', { deadline: { player: 'south', remaining_ms: 30_000 } }));
		const move = { type: 'move', from: { row: 4, col: 1 }, to: { row: 3, col: 1 } };
		await session.move({ from: { row: 4, col: 1 }, to: { row: 3, col: 1 } });
		socket().push({ type: 'paused', retry_after_ms: 1000, action: move });
		expect(session.paused).toBe(true);
		expect(session.notice).toBe('Updating…');
		expect(session.clock).toBeNull();
		expect(await session.resign()).toBe(true);
		expect(socket().frames()).toEqual([move]);

		// Still paused when the retry fires: both go again and come back refused.
		vi.advanceTimersByTime(1000);
		expect(socket().frames()).toEqual([move, move, { type: 'resign' }]);
		socket().push({ type: 'paused', retry_after_ms: 1000, action: move });
		socket().push({ type: 'paused', retry_after_ms: 1000, action: { type: 'resign' } });

		// The resume broadcast sends them at once, and only once.
		socket().push({ type: 'view', game: 1, view: view({ phase: 'play' }), report: null, deadline: { player: 'south', remaining_ms: 12_000 } });
		expect(session.paused).toBe(false);
		expect(session.notice).toBeNull();
		expect(session.clock).toEqual({ player: 'south', endsAt: 12_000 });
		vi.advanceTimersByTime(5000);
		expect(socket().frames()).toEqual([move, move, { type: 'resign' }, move, { type: 'resign' }]);
		session.dispose();
	});

	it('drops held actions when the connection is lost', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		socket().push({ type: 'paused', retry_after_ms: 500 });
		await session.resign();
		socket().drop();
		expect(session.paused).toBe(false);
		vi.advanceTimersByTime(2000);
		socket().open();
		socket().push(welcome());
		expect(socket().frames()).toEqual([]);
		session.dispose();
	});

	it('keeps stamps on hidden enemy pieces and drops them with the piece or the game', () => {
		const { session, socket } = start();
		socket().open();
		const playing = (ids: number[], game = 1) =>
			view({
				phase: 'play',
				setup: null,
				pieces: ids.map((id) => ({ id, owner: 'north' as const, kind: null, pos: { row: 1, col: id % 6 } }))
			});
		socket().push(welcome('south', { view: playing([1, 2]) }));
		session.stamp(1, 'general');
		session.stamp(2, 'mine');
		expect(session.stamps()).toEqual({ 1: 'general', 2: 'mine' });

		socket().push({ type: 'view', game: 1, view: playing([1]), report: null, deadline: null });
		expect(session.stamps()).toEqual({ 1: 'general' });

		socket().push({ type: 'view', game: 2, view: playing([1]), report: null, deadline: null });
		expect(session.stamps()).toEqual({});
		session.dispose();
	});

	it('ignores a view from a game that has already been replaced', () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome('south', { room: room({ games: 2 }) }));
		socket().push({ type: 'view', game: 1, view: view({ phase: 'play', ply: 9 }), report: null, deadline: null });
		expect(session.view.ply).toBe(0);
		session.dispose();
	});

	it('keeps the record once the game is over, and clears it for a rematch', () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		const record = { rules, first: 'south', layouts: { south: [], north: [] }, actions: [] };
		socket().push({ type: 'game_over', game: 1, view: view({ phase: 'over' }), record, result: { winner: 'south', reason: 'resigned' }, local_ref: 'ab'.repeat(16) });
		expect(session.record).toEqual(record);
		expect(session.localRef).toBe('ab'.repeat(16));
		expect(session.clock).toBeNull();
		socket().push({ type: 'view', game: 2, view: view(), report: null, deadline: null });
		expect(session.record).toBeNull();
		expect(session.localRef).toBeNull();
		session.dispose();
	});

	it('treats a silent connection as lost and reconnects', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		const first = socket();
		clockNow = 0;
		await vi.advanceTimersByTimeAsync(20_000);
		expect(first.frames().filter((frame) => frame.type === 'ping')).toHaveLength(1);
		clockNow = 60_000;
		await vi.advanceTimersByTimeAsync(20_000);
		expect(session.live).toBe(false);
		expect(session.connection).toBe('reconnecting');
		await vi.advanceTimersByTimeAsync(2000);
		expect(FakeSocket.all.length).toBeGreaterThan(1);
		session.dispose();
	});

	it('reconnects at once when nudged during a back-off', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		socket().drop(1006);
		expect(FakeSocket.all).toHaveLength(1);
		session.nudge();
		expect(FakeSocket.all).toHaveLength(2);
		session.dispose();
	});

	it('stops trusting a socket the browser says is offline, and comes back on nudge', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		expect(session.live).toBe(true);
		session.offline();
		expect(session.live).toBe(false);
		expect(session.connection).toBe('reconnecting');
		expect(await session.move({ from: { row: 4, col: 1 }, to: { row: 3, col: 1 } })).toBe(false);
		expect(session.notice).toMatch(/offline|connect/i);
		expect(FakeSocket.all[0].sent).toHaveLength(0);
		session.nudge();
		expect(FakeSocket.all).toHaveLength(2);
		session.dispose();
	});

	it('closes its socket and stops retrying when it is disposed', async () => {
		const { session, socket } = start();
		socket().open();
		socket().push(welcome());
		session.dispose();
		socket().drop(1006);
		await vi.advanceTimersByTimeAsync(60_000);
		expect(FakeSocket.all).toHaveLength(1);
	});
});

describe('room page helpers', () => {
	const names = { south: 'Ann', north: 'Ben' };

	it('turns the two rematch votes into one button and one note', () => {
		expect(rematchOffer(room(), 'south', names)).toEqual({ label: 'Rematch', note: null, vote: true });
		expect(rematchOffer(room({ rematch: { south: false, north: true } }), 'south', names)).toEqual({
			label: 'Accept rematch',
			note: 'Ben wants a rematch.',
			vote: true
		});
		expect(rematchOffer(room({ rematch: { south: true, north: false } }), 'south', names)).toEqual({
			label: 'Cancel rematch request',
			note: 'Waiting for Ben to accept.',
			vote: false
		});
	});

	it('tells an empty seat from an absent player', () => {
		expect(presence(null, 'south')).toBe('empty');
		expect(presence(room({ names: { south: 'Ann', north: null } }), 'north')).toBe('empty');
		expect(presence(room({ connected: { south: true, north: false } }), 'north')).toBe('offline');
		expect(presence(room(), 'south')).toBe('here');
	});

	it('counts down without going negative', () => {
		expect(remaining(10_000, 4_000)).toBe(6_000);
		expect(remaining(10_000, 12_000)).toBe(0);
		expect(shortTimer(30)).toBe('30 s');
		expect(shortTimer(120)).toBe('2 min');
	});
});

describe('saved room', () => {
	it('round-trips and rejects damaged entries', () => {
		const data = new Map<string, string>();
		const store = {
			getItem: (key: string) => data.get(key) ?? null,
			setItem: (key: string, value: string) => void data.set(key, value),
			removeItem: (key: string) => void data.delete(key)
		};
		expect(loadSaved(store)).toBeNull();
		saveRoom({ code: 'K7QXD', token: 'abc', role: 'north', name: 'Ben' }, store);
		expect(loadSaved(store)).toEqual({ code: 'K7QXD', token: 'abc', role: 'north', name: 'Ben' });
		data.set('stratego.online.room', '{"code":1}');
		expect(loadSaved(store)).toBeNull();
		data.set('stratego.online.room', 'not json');
		expect(loadSaved(store)).toBeNull();
	});
});

describe('createRoom', () => {
	const entered = { code: 'K7QXD', token: 't', seat: 'south' };

	function capture() {
		const bodies: Record<string, unknown>[] = [];
		const fetcher = (async (_url: string, init?: RequestInit) => {
			bodies.push(JSON.parse(String(init?.body)));
			return new Response(JSON.stringify(entered), { status: 200 });
		}) as unknown as typeof fetch;
		return { bodies, fetcher };
	}

	it('asks for Field Tactics unless told otherwise', async () => {
		const { bodies, fetcher } = capture();
		await createRoom({ name: 'Ann', seat: 'random', timerSeconds: null }, fetcher);
		expect(bodies[0].variant).toBe('field_tactics');
	});

	it('sends the chosen variant and leaves the rules out when there are none', async () => {
		const { bodies, fetcher } = capture();
		await createRoom({ name: 'Ann', seat: 'random', variant: 'stratego', rules: undefined, timerSeconds: 60 }, fetcher);
		expect(bodies[0]).toMatchObject({ variant: 'stratego', timer_seconds: 60 });
		expect('rules' in bodies[0]).toBe(false);
	});
});

describe('signed-in play', () => {
	function headersOf(init?: RequestInit): Record<string, string> {
		return (init?.headers ?? {}) as Record<string, string>;
	}

	it('sends a Bearer token only when there is one', async () => {
		const seen: Record<string, string>[] = [];
		const fetcher = (async (_url: string, init?: RequestInit) => {
			seen.push(headersOf(init));
			return new Response(JSON.stringify({ code: 'K7QXD', seat: 'north', room: room() }), { status: 200 });
		}) as unknown as typeof fetch;
		await createRoom({ name: 'Ann', seat: 'random', timerSeconds: null }, fetcher);
		await createRoom({ name: 'Ann', seat: 'random', timerSeconds: null, bearer: 'jwt' }, fetcher);
		const entered = await joinRoom('K7QXD', 'Ben', fetcher, 'jwt');
		expect(seen[0].authorization).toBeUndefined();
		expect(seen[0]['content-type']).toBe('application/json');
		expect(seen[1].authorization).toBe('Bearer jwt');
		expect(seen[2].authorization).toBe('Bearer jwt');
		expect(entered.token).toBeUndefined();
	});

	it('lists the account rooms', async () => {
		let asked = '';
		const fetcher = (async (url: string, init?: RequestInit) => {
			asked = `${url} ${headersOf(init).authorization}`;
			return new Response(JSON.stringify({ rooms: [{ seat: 'south', room: room() }] }), { status: 200 });
		}) as unknown as typeof fetch;
		const rooms = await myRooms('jwt', fetcher);
		expect(asked).toBe('/stratego/api/me/rooms Bearer jwt');
		expect(rooms.map((entry) => entry.room.code)).toEqual(['K7QXD']);
	});

	it('leaves the token off the socket URL of a signed-in seat', () => {
		expect(socketUrl({ protocol: 'https:', host: 'a.test' }, 'K7QXD', '')).toBe('wss://a.test/stratego/api/rooms/K7QXD/ws');
	});

	it('keeps the account flag of a saved seat', () => {
		const data = new Map<string, string>();
		const store = {
			getItem: (key: string) => data.get(key) ?? null,
			setItem: (key: string, value: string) => void data.set(key, value),
			removeItem: (key: string) => void data.delete(key)
		};
		saveRoom({ code: 'K7QXD', token: '', role: 'south', name: 'Ann', account: true }, store);
		expect(loadSaved(store)).toEqual({ code: 'K7QXD', token: '', role: 'south', name: 'Ann', account: true });
	});

	it('only makes an accounts client when the server names one', () => {
		const make = vi.fn(() => ({}) as AccountsClient);
		const meta = { name: 's', version: '1', online: true, timer_options: [], limits: {} } as never;
		expect(accountsFor(null, make)).toBeNull();
		expect(accountsFor(meta, make)).toBeNull();
		const withAccounts = { ...(meta as object), accounts: { public_url: 'https://accounts.example.test/' } } as never;
		const client = accountsFor(withAccounts, make);
		expect(client).not.toBeNull();
		expect(accountsFor(withAccounts, make)).toBe(client);
		expect(make).toHaveBeenCalledOnce();
	});

	it('plays under the account name only for saved accounts', () => {
		accountStore.account = null;
		expect(accountStore.name).toBeNull();
		accountStore.account = { id: 'a', name: 'Guest-7Q2K', kind: 'guest' };
		expect(accountStore.name).toBeNull();
		accountStore.account = { id: 'a', name: 'Ann', kind: 'full' };
		expect(accountStore.name).toBe('Ann');
		accountStore.account = null;
	});

	function startSignedIn(signIn: () => Promise<string>, extra: { onForget?: () => void; persistent?: boolean } = {}) {
		const session = new OnlineSession({
			code: 'K7QXD',
			token: '',
			role: 'south',
			signIn,
			createSocket: (url) => new FakeSocket(url),
			location: { protocol: 'https:', host: 'example.test' },
			now: () => clockNow,
			random: () => 0.5,
			...extra
		});
		return { session, socket: () => FakeSocket.all[FakeSocket.all.length - 1] };
	}

	it('signs in with a Hello frame on every connection', async () => {
		let n = 0;
		const { session, socket } = startSignedIn(async () => `jwt-${++n}`);
		expect(socket().url).toBe('wss://example.test/stratego/api/rooms/K7QXD/ws');
		socket().open();
		await vi.advanceTimersByTimeAsync(0);
		expect(socket().frames()).toEqual([{ type: 'Hello', token: 'jwt-1' }]);
		socket().push(welcome());
		expect(session.live).toBe(true);

		socket().drop(1012);
		await vi.advanceTimersByTimeAsync(5000);
		socket().open();
		await vi.advanceTimersByTimeAsync(0);
		expect(socket().frames()).toEqual([{ type: 'Hello', token: 'jwt-2' }]);
		session.dispose();
	});

	const signedOut = () => new AccountsError('signed_out');

	it('keeps an account seat and asks for a sign-in when nobody is signed in', async () => {
		for (const persistent of [false, true]) {
			const forget = vi.fn();
			const { session, socket } = startSignedIn(() => Promise.reject(signedOut()), { onForget: forget, persistent });
			const sockets = FakeSocket.all.length;
			socket().open();
			await vi.advanceTimersByTimeAsync(60_000);
			expect(socket().sent).toEqual([]);
			expect(session.connection).toBe('closed');
			expect(session.closed).toMatchObject({ reason: 'sign_in', forget: false });
			expect(session.closed?.message).toMatch(/signed out/i);
			// Being signed out is an answer, not a slow start: nothing is retried.
			expect(FakeSocket.all).toHaveLength(sockets);
			expect(forget).not.toHaveBeenCalled();
			session.dispose();
		}
	});

	it('keeps an account seat when accounts cannot be reached', async () => {
		const forget = vi.fn();
		const { session, socket } = startSignedIn(() => Promise.reject(new Error('unavailable')), { onForget: forget });
		socket().open();
		await vi.advanceTimersByTimeAsync(0);
		expect(session.closed).toMatchObject({ reason: 'sign_in', forget: false });
		expect(session.closed?.message).not.toMatch(/signed out/i);
		expect(forget).not.toHaveBeenCalled();
		session.dispose();
	});

	it('keeps an account seat when the session is revoked, and forgets one the server denies', async () => {
		const forget = vi.fn();
		const { session, socket } = startSignedIn(async () => 'jwt', { onForget: forget });
		socket().open();
		await vi.advanceTimersByTimeAsync(0);
		socket().push(welcome());
		socket().drop(4401);
		expect(session.closed?.reason).toBe('sign_in');
		expect(forget).not.toHaveBeenCalled();
		session.dispose();

		const other = startSignedIn(async () => 'jwt', { onForget: forget });
		other.socket().open();
		await vi.advanceTimersByTimeAsync(0);
		other.socket().push({ type: 'error', code: 'bad_token', message: 'x' });
		other.socket().drop(4401);
		expect(other.session.closed?.reason).toBe('invalid');
		expect(forget).toHaveBeenCalledExactlyOnceWith('invalid');
	});

	it('keeps trying while the server or the page cannot reach accounts', async () => {
		const forget = vi.fn();
		let down = false;
		const { session, socket } = startSignedIn(async () => (down ? Promise.reject(new Error('unavailable')) : 'jwt'), { onForget: forget });
		const reopen = async () => {
			const before = FakeSocket.all.length;
			await vi.advanceTimersByTimeAsync(20_000);
			expect(FakeSocket.all).toHaveLength(before + 1);
			socket().open();
			await vi.advanceTimersByTimeAsync(0);
		};
		socket().open();
		await vi.advanceTimersByTimeAsync(0);
		for (let i = 0; i < 6; i++) {
			socket().push({ type: 'error', code: 'accounts_unavailable', message: 'x' });
			socket().drop(1013);
			expect(session.connection).toBe('connecting');
			expect(session.notice).toBeNull();
			await reopen();
		}
		// The page's own token has run out, and accounts are still away.
		down = true;
		socket().drop(1013);
		for (let i = 0; i < 6; i++) await reopen();
		expect(session.closed).toBeNull();
		down = false;
		await reopen();
		socket().push(welcome());
		expect(session.live).toBe(true);
		expect(forget).not.toHaveBeenCalled();
		session.dispose();
	});

	it('asks again while the server cannot check a sign-in', async () => {
		const answers = [503, 503, 200];
		const fetcher = vi.fn(async () => {
			const status = answers.shift()!;
			return new Response(JSON.stringify(status === 200 ? { rooms: [] } : { code: 'accounts_unavailable', message: 'x' }), { status });
		});
		const rooms = myRooms('jwt', fetcher as unknown as typeof fetch);
		await vi.advanceTimersByTimeAsync(3000);
		expect(await rooms).toEqual([]);
		expect(fetcher).toHaveBeenCalledTimes(3);

		const away = vi.fn(async () => new Response(JSON.stringify({ code: 'accounts_unavailable', message: 'x' }), { status: 503 }));
		const refused = expect(myRooms('jwt', away as unknown as typeof fetch)).rejects.toMatchObject({ code: 'accounts_unavailable' });
		await vi.advanceTimersByTimeAsync(10_000);
		await refused;
		expect(away).toHaveBeenCalledTimes(4);

		const full = vi.fn(async () => new Response(JSON.stringify({ code: 'server_full', message: 'x' }), { status: 503 }));
		await expect(myRooms('jwt', full as unknown as typeof fetch)).rejects.toMatchObject({ code: 'server_full' });
		expect(full).toHaveBeenCalledOnce();
	});

	it('takes a seat by name unless there is an account to lose', async () => {
		const client = (account: object | null, status: string, getToken: () => Promise<string>) =>
			({ getState: () => ({ account, status }), getToken }) as unknown as AccountsClient;
		const refuse = () => Promise.reject(signedOut());
		const ann = { id: 'a', name: 'Ann', kind: 'full' };
		expect(await seatToken(client(ann, 'ready', async () => 'jwt'))).toBe('jwt');
		expect(await seatToken(client(null, 'connecting', async () => 'jwt'))).toBe('jwt');
		expect(await seatToken(client(null, 'ready', refuse))).toBeNull();
		const unasked = vi.fn(refuse);
		expect(await seatToken(client(null, 'unavailable', unasked))).toBeNull();
		expect(unasked).not.toHaveBeenCalled();
		// Never quietly by name for someone who was shown as signed in.
		await expect(seatToken(client(ann, 'ready', refuse))).rejects.toSatisfy(isSignedOut);
		await expect(seatToken(client(ann, 'unavailable', () => Promise.reject(new Error('down'))))).rejects.toThrow('down');
		expect(isSignedOut(new Error('down'))).toBe(false);
		expect(isSignedOut(null)).toBe(false);
	});

	it('gives a party seat a few tries when the account is slow to wake up', async () => {
		const forget = vi.fn();
		let ready = false;
		const session = new OnlineSession({
			code: 'K7QXD',
			token: '',
			role: 'south',
			signIn: async () => {
				if (!ready) throw new Error('session changed');
				return 'jwt';
			},
			persistent: true,
			onForget: forget,
			createSocket: (url) => new FakeSocket(url),
			location: { protocol: 'https:', host: 'example.test' },
			now: () => clockNow,
			random: () => 0.5
		});
		const last = () => FakeSocket.all[FakeSocket.all.length - 1];
		last().open();
		await vi.advanceTimersByTimeAsync(1000);
		expect(session.connection).toBe('connecting');
		expect(FakeSocket.all).toHaveLength(2);
		ready = true;
		last().open();
		await vi.advanceTimersByTimeAsync(0);
		last().push(welcome());
		expect(session.live).toBe(true);
		// A refusal after signing in is the server's answer, not a slow start.
		last().push({ type: 'error', code: 'bad_token', message: 'x' });
		last().drop(4401);
		expect(session.connection).toBe('closed');
		expect(forget).toHaveBeenCalledExactlyOnceWith('invalid');
	});

	it('never sends a Hello for a seat with a room token', async () => {
		const session = new OnlineSession({
			code: 'K7QXD',
			token: 'secret-token',
			role: 'south',
			signIn: async () => 'jwt',
			createSocket: (url) => new FakeSocket(url),
			location: { protocol: 'https:', host: 'example.test' }
		});
		const socket = FakeSocket.all[FakeSocket.all.length - 1];
		socket.open();
		await vi.advanceTimersByTimeAsync(0);
		expect(socket.sent).toEqual([]);
		session.dispose();
	});
});
