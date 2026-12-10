<script lang="ts" module>
	import { registerAccountHeader, type AccountHeaderElement } from '@danteb/accounts-client/header';

	// The element must be defined before it is created and given its client.
	registerAccountHeader();
</script>

<script lang="ts">
	import { onMount } from 'svelte';
	import { accountStore } from '#lib/online/account.svelte.ts';

	let element = $state<AccountHeaderElement | null>(null);
	let height = $state(0);

	onMount(() => {
		void accountStore.load();
	});

	$effect(() => {
		const el = element;
		const client = accountStore.client;
		if (!el || !client) return;
		el.client = client;
		// Detach only; the client is shared with the online lobby and is never destroyed here.
		return () => (el.client = null);
	});

	// Full-height game screens subtract the header, which wraps onto more lines on narrow phones.
	$effect(() => {
		const root = document.documentElement;
		root.style.setProperty('--topbar', `${accountStore.client ? height : 0}px`);
		return () => root.style.removeProperty('--topbar');
	});
</script>

{#if accountStore.client}
	<header class="topbar" aria-label="Account" bind:offsetHeight={height}>
		<accounts-header bind:this={element}></accounts-header>
	</header>
{/if}

<style>
	.topbar {
		box-sizing: border-box;
		display: flex;
		justify-content: flex-end;
		align-items: center;
		min-width: 0;
		max-width: 100%;
		padding: 0.15rem 0.5rem;
		border-bottom: 1px solid var(--line);
		background: var(--panel);
	}

	accounts-header {
		/* The widget follows the OS theme; this app is always dark. */
		color: var(--text);
		--account-header-surface: transparent;
		--account-header-accent: var(--accent);
		display: block;
		min-width: 0;
		max-width: 100%;
	}
</style>
