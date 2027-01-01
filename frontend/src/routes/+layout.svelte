<script lang="ts">
	import type { Snippet } from 'svelte';
	import { onMount } from 'svelte';
	import { colors } from '#lib/colors.svelte.ts';
	import AccountHeader from '#lib/components/AccountHeader.svelte';
	import PieceDefs from '#lib/components/PieceDefs.svelte';
	import PwaBanner from '#lib/components/PwaBanner.svelte';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { pwa } from '#lib/pwa/pwa.svelte.ts';
	import { style } from '#lib/style.svelte.ts';

	let { children }: { children: Snippet } = $props();

	// The app is a client-only SPA (ssr = false), so the saved choice is read before any page renders.
	colors.init();
	style.init();
	gameChoice.init();
	onMount(() => {
		pwa.init();
		return motion.init();
	});
</script>

<PieceDefs />
<div class="app" data-motion={motion.setting === 'reduce' ? 'reduce' : undefined}>
	<AccountHeader />
	<PwaBanner />
	{@render children()}
</div>

<style>
	:global(:root) {
		--bg: #0e1319;
		--panel: #161d26;
		--panel-2: #1e2834;
		--text: #e8edf2;
		--muted: #9aa7b4;
		--accent: #ffcd75;
		--line: #2c3a49;
		/* The dialog behind "Share replay" follows the OS theme; this app is always dark. */
		--share-surface: var(--panel);
		--share-text: var(--text);
		--share-muted: var(--muted);
		--share-line: #6b7d90;
		--share-accent: var(--accent);
		--share-on-accent: #1b1405;
		--share-error: #f0a29a;
		color-scheme: dark;
	}

	:global(html) {
		background: var(--bg);
	}

	:global(body) {
		margin: 0;
		background: var(--bg);
		color: var(--text);
		font:
			15px/1.5 system-ui,
			-apple-system,
			'Segoe UI',
			sans-serif;
	}

	:global(h1, h2, h3) {
		line-height: 1.2;
	}

	:global(a) {
		color: var(--accent);
	}

	:global(button) {
		font: inherit;
	}

	:global(.sr-only) {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: -1px;
		padding: 0;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
		border: 0;
	}

	:global(:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.app {
		box-sizing: border-box;
		min-height: 100vh;
		padding: env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
	}
</style>
