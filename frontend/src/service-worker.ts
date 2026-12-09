/// <reference types="@sveltejs/kit" />
/// <reference no-default-lib="true"/>
/// <reference lib="esnext" />
/// <reference lib="webworker" />

// Makes the app installable and playable offline. Games against the computer and pass-and-play run
// entirely in the browser (the rules engine is WebAssembly), so the app shell, the engine and the
// 3D board are cached on install. Online games talk to /api/ and are never cached or queued: see
// ./lib/pwa/policy.ts for the routing rules.

import { base, build, files, version } from '$service-worker';
import { staleCaches, strategyFor, usableNavigation } from './lib/pwa/policy';

const worker = self as unknown as ServiceWorkerGlobalScope;

const CACHE_PREFIX = 'field-tactics-';
const CACHE = `${CACHE_PREFIX}${version}`;
const SHELL = `${base}/`;
const NAVIGATION_TIMEOUT_MS = 5000;

const assets = [...build, ...files].filter((path) => !path.endsWith('/version.json'));
const precached = new Set(assets);

/** Files the client build list misses (the bot worker bundle); written by scripts/list-worker-assets.mjs. */
async function extraAssets(): Promise<string[]> {
	const response = await fetch(`${base}/precache-extra.json`, { cache: 'reload' });
	// Only the dev server lacks the list, and it never registers this worker.
	if (response.status === 404) return [];
	if (!response.ok) throw new Error(`precache list: HTTP ${response.status}`);
	const urls = (await response.json()) as string[];
	return urls.map((path) => `${base}${path}`);
}

worker.addEventListener('install', (event) => {
	event.waitUntil(
		(async () => {
			const cache = await caches.open(CACHE);
			const extra = await extraAssets();
			// `reload` skips the HTTP cache so a half-stale shell is never frozen into the new cache.
			await cache.addAll([SHELL, ...assets, ...extra].map((path) => new Request(path, { cache: 'reload' })));
			// The new worker waits until the page asks for it (see the SKIP_WAITING message), so an
			// update never swaps the app out from under a game in progress.
		})()
	);
});

worker.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			for (const name of staleCaches(await caches.keys(), CACHE, CACHE_PREFIX)) await caches.delete(name);
			await worker.clients.claim();
		})()
	);
});

worker.addEventListener('message', (event) => {
	if (event.data?.type === 'SKIP_WAITING') void worker.skipWaiting();
});

worker.addEventListener('fetch', (event) => {
	const { request } = event;
	const url = new URL(request.url);
	const strategy = strategyFor(
		{ method: request.method, mode: request.mode, origin: url.origin, pathname: url.pathname },
		worker.location.origin,
		precached
	);
	if (strategy === 'navigate') event.respondWith(navigate(request));
	else if (strategy === 'asset') event.respondWith(asset(request));
});

async function navigate(request: Request): Promise<Response> {
	const controller = new AbortController();
	const timer = setTimeout(() => controller.abort(), NAVIGATION_TIMEOUT_MS);
	try {
		const response = await fetch(request, { signal: controller.signal });
		if (usableNavigation(response.status)) return response;
	} catch {
		// Offline, unreachable or too slow: fall through to the cached shell.
	} finally {
		clearTimeout(timer);
	}
	return (await (await caches.open(CACHE)).match(SHELL)) ?? Response.error();
}

async function asset(request: Request): Promise<Response> {
	const cache = await caches.open(CACHE);
	const cached = await cache.match(request);
	if (cached) return cached;
	const response = await fetch(request);
	if (response.ok) void cache.put(request, response.clone());
	return response;
}
