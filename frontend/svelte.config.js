import adapter from '@sveltejs/adapter-static';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';

// Pure SPA: every route is client-rendered and `index.html` is the shell that
// nginx serves for any unknown path so client-side routing can take over.
/** @type {import('@sveltejs/kit').Config} */
const config = {
	preprocess: vitePreprocess(),
	kit: {
		// src/service-worker.ts is registered by src/lib/pwa/pwa.svelte.ts, which also handles updates.
		serviceWorker: { register: false },
		adapter: adapter({
			pages: 'build',
			assets: 'build',
			fallback: 'index.html',
			strict: true
		})
	}
};

export default config;
