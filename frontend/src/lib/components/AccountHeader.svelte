<script lang="ts" module>
	import { registerAccountHeader, type AccountHeaderElement } from '@danteb/accounts-client/header';

	// The element must be defined before it is created and given its client.
	registerAccountHeader();
</script>

<script lang="ts">
	import { page } from '$app/state';
	import { ALL_GAMES_URL } from '#lib/games.ts';
	import { accountStore } from '#lib/online/account.svelte.ts';

	let element = $state<AccountHeaderElement | null>(null);
	let height = $state(0);
	// A game on this device is not saved, so nothing here may take its player away by accident. An
	// online seat is kept, and /online offers to rejoin it.
	const allGames = $derived(page.route.id !== '/play');
	/** Someone who follows a public link is not asked who they are. */
	const asks = $derived(page.route.id !== '/shared/[token]');
	const client = $derived(asks ? accountStore.client : null);
	const shown = $derived(allGames || client !== null);

	$effect(() => {
		if (asks) void accountStore.load();
	});

	$effect(() => {
		const el = element;
		if (!el || !client) return;
		el.client = client;
		// Detach only; the client is shared with the online lobby and is never destroyed here.
		return () => (el.client = null);
	});

	// Full-height game screens subtract the header, which wraps onto more lines on narrow phones.
	$effect(() => {
		const root = document.documentElement;
		root.style.setProperty('--topbar', `${shown ? height : 0}px`);
		return () => root.style.removeProperty('--topbar');
	});
</script>

{#if shown}
	<header class="topbar" aria-label="Site" bind:offsetHeight={height}>
		{#if allGames}<a class="all-games" href={ALL_GAMES_URL}>All games</a>{/if}
		{#if client}<accounts-header bind:this={element}></accounts-header>{/if}
	</header>
{/if}

<style>
	.topbar {
		box-sizing: border-box;
		display: flex;
		gap: 0.5rem;
		align-items: center;
		min-width: 0;
		max-width: 100%;
		padding: 0.15rem 0.5rem;
		border-bottom: 1px solid var(--line);
		background: var(--panel);
	}

	.all-games {
		display: inline-flex;
		align-items: center;
		min-height: 2.75rem;
		padding: 0 0.4rem;
		font-size: 0.9rem;
		white-space: nowrap;
	}

	accounts-header {
		margin-left: auto;
		/* The widget follows the OS theme; this app is always dark. */
		color: var(--text);
		--account-header-surface: transparent;
		--account-header-accent: var(--accent);
		display: block;
		min-width: 0;
		max-width: 100%;
	}
</style>
