<script lang="ts">
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import RulesContent from '#lib/components/RulesContent.svelte';
	import type { Variant } from '#lib/engine/types.ts';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { isVariant } from '#lib/games.ts';

	const asked = page.url.searchParams.get('game');
	let game = $state<Variant>(isVariant(asked) ? asked : gameChoice.variant);
</script>

<svelte:head>
	<title>Rules · Stratego</title>
</svelte:head>

<main class="rules">
	<a class="back" href={resolve('/')}>← Menu</a>
	<h1>How to play</h1>
	<div class="tabs" role="group" aria-label="Game">
		<button type="button" aria-pressed={game === 'field_tactics'} onclick={() => (game = 'field_tactics')}>Field Tactics</button>
		<button type="button" aria-pressed={game === 'stratego'} onclick={() => (game = 'stratego')}>Classic Stratego</button>
	</div>
	<RulesContent {game} />
</main>

<style>
	.rules {
		max-width: 44rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	.back {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		margin-bottom: 0.25rem;
		color: var(--muted);
		text-decoration: none;
	}

	h1 {
		margin: 0 0 1rem;
		font-size: 1.6rem;
	}

	.tabs {
		display: inline-flex;
		margin-bottom: 1rem;
		padding: 0.2rem;
		gap: 0.2rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel);
	}

	.tabs button {
		min-height: 2.4rem;
		padding: 0 0.9rem;
		border: 0;
		border-radius: 8px;
		background: transparent;
		color: var(--muted);
		font: inherit;
		cursor: pointer;
	}

	.tabs button[aria-pressed='true'] {
		background: color-mix(in srgb, var(--accent) 20%, var(--panel-2));
		color: var(--text);
	}
</style>
