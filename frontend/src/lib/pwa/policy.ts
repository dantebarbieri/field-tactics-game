// Routing decisions for the service worker, kept free of worker globals so they can be unit-tested.
//
// The rules that matter:
//   * The host is shared with the portal and the other games: anything outside this game's base path
//     is none of this worker's business.
//   * Anything under the game's /api/ is live game state and is never cached or answered from a cache.
//   * So is a replay someone shared: it needs the server, and is not to be kept on the device.
//   * Non-GET and cross-origin requests are left to the browser.
//   * Page loads try the network first so a new deploy is picked up, and fall back to the cached
//     app shell only when the network is unreachable. The shell is just the app; game state is
//     always fetched live, so a stale shell never shows stale online state.
//   * Build assets are content-hashed, so they are served cache-first.

import { API, BASE } from '#lib/paths.ts';

export type Strategy = 'bypass' | 'navigate' | 'asset';

export interface RequestInfo {
	method: string;
	mode: string;
	origin: string;
	pathname: string;
}

export const API_PREFIX = `${API}/`;
export const SHARED_PREFIX = `${BASE}/shared/`;
export const IMMUTABLE_PREFIX = `${BASE}/_app/immutable/`;

export function strategyFor(request: RequestInfo, selfOrigin: string, precached: ReadonlySet<string>): Strategy {
	if (request.method !== 'GET') return 'bypass';
	if (request.origin !== selfOrigin) return 'bypass';
	if (!request.pathname.startsWith(`${BASE}/`)) return 'bypass';
	if (request.pathname.startsWith(API_PREFIX)) return 'bypass';
	if (request.pathname.startsWith(SHARED_PREFIX)) return 'bypass';
	if (request.mode === 'navigate') return 'navigate';
	if (precached.has(request.pathname) || request.pathname.startsWith(IMMUTABLE_PREFIX)) return 'asset';
	return 'bypass';
}

/** Whether a page response is good enough to show, rather than falling back to the cached shell. */
export function usableNavigation(status: number): boolean {
	return status < 500;
}

/** Cache names that belong to this app but not to the current build. */
export function staleCaches(names: readonly string[], current: string, prefix: string): string[] {
	return names.filter((name) => name.startsWith(prefix) && name !== current);
}
