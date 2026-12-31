import { describe, expect, it, vi } from 'vitest';
import { ApiError, openParty } from './api';
import { comeback, heldSeat, nameFromHash, pickName, takeSeat, within } from './party';
import { loadSaved, saveEntered, type SavedRoom } from './saved';

const PARTY = '3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90';
const answer = (status: number, body: object) => vi.fn(async () => new Response(JSON.stringify(body), { status })) as unknown as typeof fetch;

describe('party names', () => {
	it('reads the name in the link', () => {
		expect(nameFromHash('#name=Mom')).toBe('Mom');
		expect(nameFromHash('#name=%20Zo%C3%AB%20%26%20Al%20')).toBe('Zoë & Al');
		expect(nameFromHash('#name=%E0%A4%A')).not.toBeNull();
		expect(nameFromHash('')).toBe('');
	});

	it('takes the first real name and cuts it to the limit', () => {
		expect(pickName([null, '  ', 'Mom', 'Ann'], 24)).toBe('Mom');
		expect(pickName(['🙂🙂🙂🙂'], 3)).toBe('🙂🙂🙂');
		expect(pickName([null, ''], 24)).toBeNull();
	});
});

describe('waiting for the account', () => {
	it('gives up when it is late or fails', async () => {
		vi.useFakeTimers();
		const late = within(new Promise<string>(() => {}), 2000);
		await vi.advanceTimersByTimeAsync(2000);
		expect(await late).toBeNull();
		vi.useRealTimers();
		expect(await within(Promise.resolve('jwt'), 2000)).toBe('jwt');
		expect(await within(Promise.reject(new Error('blocked')), 2000)).toBeNull();
	});
});

describe('opening a party', () => {
	it('posts the name and game and returns the room', async () => {
		const fetcher = answer(200, { room_code: 'K7QXD', created: true, token: 'tok', seat: 'north', room: {} });
		const entered = await openParty(PARTY, { name: 'Mom', variant: 'stratego', bearer: 'jwt' }, fetcher);
		expect(entered).toMatchObject({ code: 'K7QXD', token: 'tok', seat: 'north', created: true });
		const [url, init] = vi.mocked(fetcher).mock.calls[0];
		expect(url).toBe(`/stratego/api/party/${PARTY}`);
		expect(JSON.parse(init!.body as string)).toEqual({ player_name: 'Mom', variant: 'stratego' });
		expect((init!.headers as Record<string, string>).authorization).toBe('Bearer jwt');
	});

	it('drops a sign-in the server turns down, once', async () => {
		const sent: (string | undefined)[] = [];
		const refuse = (code: string) =>
			(async (_url: string, init?: RequestInit) => {
				sent.push((init?.headers as Record<string, string>).authorization);
				return new Response(JSON.stringify({ code, message: 'x' }), { status: 401 });
			}) as unknown as typeof fetch;
		await expect(takeSeat(PARTY, { name: 'Mom', bearer: 'old' }, refuse('sign_in_required'))).rejects.toThrow();
		expect(sent).toEqual(['Bearer old', undefined]);
		await expect(takeSeat(PARTY, { name: 'Mom' }, refuse('sign_in_required'))).rejects.toThrow();
		await expect(takeSeat(PARTY, { name: 'Mom', bearer: 'jwt' }, refuse('room_full'))).rejects.toThrow();
		expect(sent).toHaveLength(4);
	});

	it('says which room is full so it can be watched', async () => {
		const refused = openParty(PARTY, { name: 'Sis' }, answer(409, { code: 'room_full', message: 'x', room_code: 'K7QXD' }));
		await expect(refused).rejects.toMatchObject({ code: 'room_full', roomCode: 'K7QXD' });
	});
});

describe('coming back to a party', () => {
	const seat: SavedRoom = { code: 'K7QXD', token: 'tok', role: 'south', name: 'Mom', party: PARTY };
	const gone = async () => {
		throw new ApiError('room_not_found', 'gone', 404);
	};

	it('remembers the party with the seat', () => {
		const data = new Map<string, string>();
		const store = {
			getItem: (key: string) => data.get(key) ?? null,
			setItem: (key: string, value: string) => void data.set(key, value),
			removeItem: (key: string) => void data.delete(key)
		};
		saveEntered({ code: 'K7QXD', token: 'tok', room: {} as never }, 'south', 'Mom', { party: PARTY, game: 'stratego', waiting: true }, store);
		expect(loadSaved(store)).toEqual({ ...seat, game: 'stratego', waiting: true });
	});

	it('returns to the seat it holds in a live room', async () => {
		const forget = vi.fn();
		expect(await heldSeat(PARTY, seat, async () => ({}) as never, forget)).toBe('K7QXD');
		expect(forget).not.toHaveBeenCalled();
	});

	it('ignores other rooms and places that are not seats', async () => {
		const lookUp = vi.fn();
		expect(await heldSeat(PARTY, null, lookUp)).toBeNull();
		expect(await heldSeat(PARTY, { ...seat, party: undefined }, lookUp)).toBeNull();
		expect(await heldSeat(PARTY, { ...seat, role: 'spectator' }, lookUp)).toBeNull();
		expect(lookUp).not.toHaveBeenCalled();
	});

	it('forgets a seat whose room is gone, but not because of a bad connection', async () => {
		const forget = vi.fn();
		expect(await heldSeat(PARTY, seat, gone, forget)).toBeNull();
		expect(forget).toHaveBeenCalledOnce();
		const offline = async () => {
			throw new ApiError('network', 'offline', 0);
		};
		await expect(heldSeat(PARTY, seat, offline, forget)).rejects.toThrow('offline');
		expect(forget).toHaveBeenCalledOnce();
	});
});

describe('a lobby seat that is gone', () => {
	const seat: SavedRoom = { code: 'K7QXD', token: 'tok', role: 'south', name: 'Mom', party: PARTY, waiting: true };

	it('goes back through the link once', () => {
		expect(comeback(seat, 'gone')).toBe('join');
		expect(comeback(seat, 'invalid')).toBe('join');
		expect(comeback({ ...seat, rejoined: true }, 'gone')).toBe('ask');
	});

	it('leaves ordinary rooms, started games and spectators alone', () => {
		expect(comeback(null, 'gone')).toBeNull();
		expect(comeback({ ...seat, party: undefined }, 'gone')).toBeNull();
		expect(comeback({ ...seat, waiting: undefined }, 'gone')).toBeNull();
		expect(comeback({ ...seat, role: 'spectator' }, 'gone')).toBeNull();
	});

	it('asks before replacing a seat an account may still hold', () => {
		expect(comeback({ ...seat, account: true }, 'invalid')).toBe('ask');
		expect(comeback({ ...seat, account: true }, 'gone')).toBe('join');
	});
});
