import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { ALL_GAMES_URL } from './games';
import { API, BASE } from './paths';

const SRC = fileURLToPath(new URL('../', import.meta.url));

const sources = readdirSync(SRC, { recursive: true, withFileTypes: true })
	.filter((entry) => entry.isFile() && /\.(?:ts|svelte|html|css)$/.test(entry.name) && !entry.name.endsWith('.test.ts'))
	.map((entry) => relative(SRC, join(entry.parentPath, entry.name)))
	.filter((file) => !file.startsWith(join('lib', 'pkg')));

const withoutComments = (text: string) =>
	text.replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/g, '').replace(/(^|\s)\/\/.*$/gm, '$1');

/** Paths that ignore the base path: a quoted `/…`, an origin or host followed by `/…`, or a CSS `url(/…)`. */
function rootAbsolute(source: string): string[] {
	const text = withoutComments(source);
	const found: string[] = [];
	for (const match of text.matchAll(/(["'`])\/(?![/*])[^"'`\n]*|\b(?:origin|host)\}\/[^"'`\s]*|url\(\/(?!\/)[^)]*\)/g)) {
		const before = text.slice(0, match.index);
		// `resolve` adds the base, `call` adds the API address, `endsWith` looks at the end only, and
		// route ids never include the base.
		if (/\b(?:resolve|endsWith|call(?:<[^()]*>)?)\(\s*$|\broute\.id [!=]== $/.test(before)) continue;
		found.push(match[0].replace(/^["'`]/, ''));
	}
	return found;
}

describe('base path', () => {
	it('is where the shared host serves this game', () => {
		expect(BASE).toBe('/stratego');
		expect(API).toBe('/stratego/api');
		expect(ALL_GAMES_URL).toBe('/');
	});

	it('finds root-absolute paths however they are written', () => {
		for (const bad of [
			'<a href="/play">',
			"goto('/online')",
			'goto(`/online?code=${code}`)',
			"fetch('/api/meta')",
			"const PATH = '/api/history/local';",
			'`${location.origin}/party/${id}`',
			'`${scheme}://${location.host}/api/rooms`',
			"page.url.pathname !== '/play'",
			'background: url(/icon.svg);',
			"goto('/')"
		]) {
			expect(rootAbsolute(bad), bad).toHaveLength(1);
		}
		for (const good of ["goto(resolve('/online'))", 'call<Room>(`/rooms/${code}`)', "page.route.id !== '/play'", '// see `/play`', '`${API}/meta`']) {
			expect(rootAbsolute(good), good).toEqual([]);
		}
	});

	it('is in every link, request and address the app builds', () => {
		expect(sources.length).toBeGreaterThan(50);
		const found = sources.flatMap((file) => rootAbsolute(readFileSync(join(SRC, file), 'utf8')).map((path) => `${file}: ${path}`));
		// The games index and the accounts client's service-relative endpoint.
		expect(found.sort()).toEqual([`${join('lib', 'games.ts')}: /`, `${join('lib', 'replay', 'review.ts')}: /v1/me/reviews/stratego/\${id}`]);
	});

	it('is in every address of the manifest', () => {
		const manifest = JSON.parse(readFileSync(join(SRC, '../static/manifest.webmanifest'), 'utf8')) as {
			id: string;
			start_url: string;
			scope: string;
			icons: { src: string }[];
			shortcuts: { url: string; icons: { src: string }[] }[];
		};
		expect([manifest.id, manifest.start_url, manifest.scope]).toEqual([`${BASE}/`, `${BASE}/`, `${BASE}/`]);
		const urls = [...manifest.icons.map((icon) => icon.src), ...manifest.shortcuts.flatMap((entry) => [entry.url, ...entry.icons.map((icon) => icon.src)])];
		for (const url of urls) expect(url.startsWith(`${BASE}/`), url).toBe(true);
	});
});

describe('browser storage', () => {
	it('uses only names that start with the game, because every game on the host shares it', () => {
		const names = sources.flatMap((file) => {
			const text = withoutComments(readFileSync(join(SRC, file), 'utf8'));
			return [
				...text.matchAll(/\b(?:KEY|[A-Z_]+_KEY|STORAGE_PREFIX|CACHE_PREFIX) = ["'`]([^"'`]*)/g),
				...text.matchAll(/\b(?:getItem|setItem|removeItem|read|write|caches\.open|locks\.request|BroadcastChannel|indexedDB\.open)\(\s*["'`]([^"'`]*)/g),
				...text.matchAll(/=> `([a-z]+:)\$\{/g)
			].map((match) => match[1]);
		});
		expect(names.length).toBeGreaterThan(8);
		for (const name of names) expect(name).toMatch(/^stratego[.-]/);
	});

	it('never clears what the other games keep', () => {
		for (const file of sources) expect(readFileSync(join(SRC, file), 'utf8'), file).not.toMatch(/(?:local|session)Storage\.clear\(/);
	});
});
