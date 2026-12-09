// Runs after `vite build`. The bot worker (and the copy of the engine it loads) is built as its own
// bundle; without it the app could not start a game against the computer offline. Listing it here
// lets the service worker precache it on install even if `$app/manifest`'s `immutable` list omits
// it (SvelteKit 2's build list did), and fails the build if the worker or its .wasm is missing.
import { readFileSync, readdirSync, statSync, writeFileSync, existsSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../build/', import.meta.url));
const workers = join(root, '_app', 'immutable', 'workers');

function walk(dir) {
	return readdirSync(dir).flatMap((name) => {
		const path = join(dir, name);
		return statSync(path).isDirectory() ? walk(path) : [path];
	});
}

if (!existsSync(workers)) {
	console.error(`precache list: ${workers} not found; did the build emit the engine worker?`);
	process.exit(1);
}

const urls = walk(workers)
	.map((file) => '/' + relative(root, file).split(sep).join('/'))
	.sort();
if (!urls.some((url) => url.endsWith('.js')) || !urls.some((url) => url.endsWith('.wasm'))) {
	console.error('precache list: expected a worker script and a .wasm file, found:', urls);
	process.exit(1);
}

writeFileSync(join(root, 'precache-extra.json'), JSON.stringify(urls, null, '\t') + '\n');
console.log(`precache list: ${urls.length} worker files`);

// src/lib/pwa/pwa.svelte.ts registers the service worker as a classic script, which browsers without
// module service workers (Firefox before 147) can still run. That breaks if the bundle gains
// top-level `import`/`export`.
const serviceWorker = readFileSync(join(root, 'service-worker.js'), 'utf8');
if (/(?:^|[;}\n])\s*(?:import\s*["'`{*]|import\s+[\w$]|export\s*[{*]|export\s+[\w$])|\bimport\.meta\b/.test(serviceWorker)) {
	console.error('service worker: build/service-worker.js is an ES module; register it with { type: "module" }');
	process.exit(1);
}
