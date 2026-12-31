// The REST side of the online protocol: meta, create, join, spectate and look up a room.

import type { AnyRuleSet, Variant } from '#lib/engine/types.ts';
import { API } from '#lib/paths.ts';
import { REASONS, type Entered, type MyRoom, type RoomSummary, type ServerMeta } from './protocol';

export class ApiError extends Error {
	constructor(
		readonly code: string,
		message: string,
		readonly status: number,
		/** The room behind a party link that could not seat this player. */
		readonly roomCode: string | null = null
	) {
		super(message);
		this.name = 'ApiError';
	}
}

const TIMEOUT_MS = 10_000;

const ACCOUNTS_RETRY_MS = [1000, 2000, 4000];

/** Asks again, for a few seconds, while the server cannot check a sign-in. Nothing was done with the request then. */
export async function askWithAccounts(send: () => Promise<Response>): Promise<Response> {
	for (const ms of ACCOUNTS_RETRY_MS) {
		const response = await send();
		if (response.status !== 503) return response;
		const body = (await response.clone().json().catch(() => null)) as { code?: string } | null;
		if (body?.code !== 'accounts_unavailable') return response;
		await new Promise((resolve) => setTimeout(resolve, ms));
	}
	return send();
}

async function call<T>(path: string, init: RequestInit = {}, fetcher: typeof fetch = fetch): Promise<T> {
	const send = async () => {
		const controller = new AbortController();
		const timer = setTimeout(() => controller.abort(), TIMEOUT_MS);
		try {
			return await fetcher(`${API}${path}`, {
				...init,
				signal: controller.signal,
				headers: {
					accept: 'application/json',
					...(init.body ? { 'content-type': 'application/json' } : {}),
					...(init.headers as Record<string, string> | undefined)
				}
			});
		} catch {
			throw new ApiError('network', 'Could not reach the game server. Check your connection and try again.', 0);
		} finally {
			clearTimeout(timer);
		}
	};
	const response = await askWithAccounts(send);
	if (!response.ok) {
		let code = 'http_error';
		let roomCode: string | null = null;
		let message = `The server answered ${response.status}.`;
		try {
			const body = (await response.json()) as { code?: string; message?: string; room_code?: string };
			if (body.code) code = body.code;
			if (body.message) message = body.message;
			if (body.room_code) roomCode = body.room_code;
		} catch {
			// not JSON: keep the generic wording
		}
		throw new ApiError(code, REASONS[code] ?? message, response.status, roomCode);
	}
	return (await response.json()) as T;
}

/** `bearer` is a signed-in player's game access token; without one the request is anonymous. */
const post = (body: unknown, bearer?: string | null): RequestInit => ({
	method: 'POST',
	body: JSON.stringify(body),
	...(bearer ? { headers: { authorization: `Bearer ${bearer}` } } : {})
});

export const fetchMeta = (fetcher?: typeof fetch) => call<ServerMeta>('/meta', {}, fetcher);

export interface CreateOptions {
	name: string;
	seat: 'south' | 'north' | 'random';
	variant?: Variant;
	rules?: Partial<AnyRuleSet>;
	timerSeconds: number | null;
	/** Beginner hints for the whole game. Such games are never rated. */
	hints?: boolean;
	bearer?: string | null;
}

export const createRoom = (options: CreateOptions, fetcher?: typeof fetch) =>
	call<Entered>(
		'/rooms',
		post(
			{
				name: options.name,
				seat: options.seat,
				variant: options.variant ?? 'field_tactics',
				rules: options.rules,
				timer_seconds: options.timerSeconds,
				...(options.hints ? { hints: true } : {})
			},
			options.bearer
		),
		fetcher
	);

export const joinRoom = (code: string, name: string, fetcher?: typeof fetch, bearer?: string | null) =>
	call<Entered>(`/rooms/${encodeURIComponent(code)}/join`, post({ name }, bearer), fetcher).then((entered) => ({ ...entered, code }));

/** Takes a seat in a party link's room, creating the room when there is none. `variant` matters only then. */
export const openParty = (
	party: string,
	options: { name: string; variant?: Variant; bearer?: string | null },
	fetcher?: typeof fetch
) =>
	call<Omit<Entered, 'code'> & { room_code: string; created: boolean }>(
		`/party/${encodeURIComponent(party)}`,
		post({ player_name: options.name, variant: options.variant }, options.bearer),
		fetcher
	).then(({ room_code, ...entered }) => ({ ...entered, code: room_code }));

export const spectateRoom = (code: string, name: string, fetcher?: typeof fetch) =>
	call<Entered>(`/rooms/${encodeURIComponent(code)}/spectate`, post({ name }), fetcher).then((entered) => ({
		...entered,
		code
	}));

export const lookUpRoom = (code: string, fetcher?: typeof fetch) => call<RoomSummary>(`/rooms/${encodeURIComponent(code)}`, {}, fetcher);

/** The rooms a signed-in player holds a seat in. */
export const myRooms = (bearer: string, fetcher?: typeof fetch) =>
	call<{ rooms: MyRoom[] }>('/me/rooms', { headers: { authorization: `Bearer ${bearer}` } }, fetcher).then((body) => body.rooms);
