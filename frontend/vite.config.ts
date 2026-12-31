import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

const BASE = '/stratego';

export default defineConfig({
	plugins: [
		// Pure SPA: every route is client-rendered and `index.html` is the shell that
		// nginx serves for any unknown path so client-side routing can take over.
		sveltekit({
			preprocess: vitePreprocess(),
			// The path on games.danteb.com. static/manifest.webmanifest repeats it.
			paths: { base: BASE },
			// src/service-worker/index.ts is registered by src/lib/pwa/pwa.svelte.ts, which also handles updates.
			serviceWorker: { register: false },
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				fallback: 'index.html',
				strict: true
			})
		})
	],
	server: {
		fs: {
			// The generated WASM package lives under src/lib/pkg; allow the
			// workspace root so shared files outside the project can be served.
			allow: ['..']
		},
		proxy: {
			// `pnpm dev` talks to a locally running field-tactics-server, without the base path as in production.
			[`${BASE}/api`]: {
				target: 'http://127.0.0.1:8080',
				ws: true,
				rewrite: (path) => path.slice(BASE.length)
			}
		}
	},
	worker: {
		// The bot worker dynamically imports the generated WASM glue, which
		// needs ES module workers (Vite's IIFE default has no code splitting).
		format: 'es'
	},
	test: {
		include: ['src/**/*.test.ts'],
		environment: 'node'
	}
});
