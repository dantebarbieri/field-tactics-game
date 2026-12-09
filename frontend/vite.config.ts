import { sveltekit } from '@sveltejs/kit/vite';
import { defineConfig } from 'vitest/config';

export default defineConfig({
	plugins: [sveltekit()],
	server: {
		fs: {
			// The generated WASM package lives under src/lib/pkg; allow the
			// workspace root so shared files outside the project can be served.
			allow: ['..']
		},
		proxy: {
			// `pnpm dev` talks to a locally running field-tactics-server.
			'/api': {
				target: 'http://127.0.0.1:8080',
				ws: true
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
