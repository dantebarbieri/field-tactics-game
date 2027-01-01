import { describe, expect, it } from 'vitest';
import { staleCaches, strategyFor, usableNavigation, type RequestInfo } from './policy';

const ORIGIN = 'https://games.example';
const PRECACHED = new Set(['/stratego/', '/stratego/favicon.svg', '/stratego/_app/immutable/entry/start.abc.js']);

const request = (overrides: Partial<RequestInfo>): RequestInfo => ({
	method: 'GET',
	mode: 'cors',
	origin: ORIGIN,
	pathname: '/stratego/',
	...overrides
});
const strategy = (overrides: Partial<RequestInfo>) => strategyFor(request(overrides), ORIGIN, PRECACHED);

describe('service worker routing', () => {
	it('never touches the live game API, including the WebSocket upgrade path', () => {
		expect(strategy({ pathname: '/stratego/api/rooms' })).toBe('bypass');
		expect(strategy({ pathname: '/stratego/api/rooms/ABCD/ws' })).toBe('bypass');
		// Even a navigation to an API path is the browser's business, not the cache's.
		expect(strategy({ pathname: '/stratego/api/meta', mode: 'navigate' })).toBe('bypass');
	});

	it('leaves shared replays to the network', () => {
		const token = '0123456789abcdef0123456789abcdef01234567';
		for (const pathname of [`/stratego/shared/${token}`, '/stratego/shared/', `/stratego/api/shared/${token}`]) {
			expect(strategy({ pathname, mode: 'navigate' })).toBe('bypass');
			expect(strategy({ pathname })).toBe('bypass');
		}
	});

	it('leaves writes and other origins alone', () => {
		expect(strategy({ method: 'POST', pathname: '/stratego/api/rooms' })).toBe('bypass');
		expect(strategy({ method: 'POST', pathname: '/stratego/api/party/3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90' })).toBe('bypass');
		expect(strategy({ method: 'POST', pathname: '/stratego/play', mode: 'navigate' })).toBe('bypass');
		expect(strategy({ origin: 'https://elsewhere.example', pathname: '/stratego/favicon.svg' })).toBe('bypass');
	});

	it('loads pages network-first so any route can fall back to the shell', () => {
		for (const pathname of ['/', '/play', '/rules', '/online/ABCD', '/rooms/ABCD', '/party/3f2b8c1e-7a4d-4e0b-9c55-0d1f6a2b7e90']) {
			expect(strategy({ pathname: `/stratego${pathname}`, mode: 'navigate' })).toBe('navigate');
		}
	});

	it('leaves the portal, accounts and the other games on the host alone', () => {
		for (const pathname of ['/', '/accounts/v1/session/ensure', '/skyjo/', '/skyjo/_app/immutable/entry/start.abc.js', '/strategos/']) {
			expect(strategy({ pathname })).toBe('bypass');
			expect(strategy({ pathname, mode: 'navigate' })).toBe('bypass');
		}
	});

	it('serves build assets from the cache, including hashed files first seen at runtime', () => {
		expect(strategy({ pathname: '/stratego/favicon.svg' })).toBe('asset');
		expect(strategy({ pathname: '/stratego/_app/immutable/chunks/never-listed.js' })).toBe('asset');
	});

	it('does not cache unlisted requests such as the version probe', () => {
		expect(strategy({ pathname: '/stratego/_app/version.json' })).toBe('bypass');
		expect(strategy({ pathname: '/stratego/healthz' })).toBe('bypass');
	});
});

describe('service worker housekeeping', () => {
	it('falls back to the shell only when the server is unreachable or failing', () => {
		expect(usableNavigation(200)).toBe(true);
		expect(usableNavigation(404)).toBe(true);
		expect(usableNavigation(502)).toBe(false);
		expect(usableNavigation(503)).toBe(false);
	});

	it('drops only this app’s caches from older builds', () => {
		const names = ['stratego-1', 'stratego-2', 'skyjo-1', 'games-portal-1'];
		expect(staleCaches(names, 'stratego-2', 'stratego-')).toEqual(['stratego-1']);
	});
});
