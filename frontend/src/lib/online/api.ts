// The REST side of the online protocol: meta, create, join, spectate and look up a room.

import type { AnyRuleSet, Variant } from '#lib/engine/types.ts';
import { REASONS, type Entered, type MyRoom, type RoomSummary, type ServerMeta } from './protocol';

export class ApiError extends Error {
	constructor(
		readonly code: string,
		message: string,
		readonly status: number
	) {
		super(message);
		this.name = 'ApiError';
	}
}

const TIMEOUT_MS = 10_000;

async function call<T>(path: string, init: RequestInit = {}, fetcher: typeof fetch = fetch): Promise<T> {
	const controller = new AbortController();
	const timer = setTimeout(() => controller.abort(), TIMEOUT_MS);
	let response: Response;
	try {
		response = await fetcher(`/api${path}`, {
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
	if (!response.ok) {
		let code = 'http_error';
		let message = `The server answered ${response.status}.`;
		try {
			const body = (await response.json()) as { code?: string; message?: string };
			if (body.code) code = body.code;
			if (body.message) message = body.message;
		} catch {
			// not JSON: keep the generic wording
		}
		throw new ApiError(code, REASONS[code] ?? message, response.status);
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

export const spectateRoom = (code: string, name: string, fetcher?: typeof fetch) =>
	call<Entered>(`/rooms/${encodeURIComponent(code)}/spectate`, post({ name }), fetcher).then((entered) => ({
		...entered,
		code
	}));

export const lookUpRoom = (code: string, fetcher?: typeof fetch) => call<RoomSummary>(`/rooms/${encodeURIComponent(code)}`, {}, fetcher);

/** The rooms a signed-in player holds a seat in. */
export const myRooms = (bearer: string, fetcher?: typeof fetch) =>
	call<{ rooms: MyRoom[] }>('/me/rooms', { headers: { authorization: `Bearer ${bearer}` } }, fetcher).then((body) => body.rooms);
