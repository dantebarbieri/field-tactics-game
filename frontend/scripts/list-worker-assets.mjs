// Runs after `vite build`. The bot worker (and the copy of the engine it loads) is built as its own
// bundle, so SvelteKit's `$service-worker` `build` list does not include it. Without it the app
// could not start a game against the computer offline. Listing it here lets the service worker
// precache it on install.
import { readdirSync, statSync, writeFileSync, existsSync } from 'node:fs';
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
