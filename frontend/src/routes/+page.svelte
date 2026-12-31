<script lang="ts">
	import { resolve } from '$app/paths';
	import GamePicker from '#lib/components/GamePicker.svelte';
	import StylePicker from '#lib/components/StylePicker.svelte';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { gameInfo } from '#lib/games.ts';
	import { loadSaved } from '#lib/online/saved.ts';
	import { pwa } from '#lib/pwa/pwa.svelte.ts';

	const saved = loadSaved();
	const game = $derived(gameChoice.variant);
	const info = $derived(gameInfo(game));
</script>

<svelte:head>
	<title>Stratego</title>
</svelte:head>

<main class="home">
	<header>
		<p class="eyebrow">Hidden-army board games</p>
		<h1>Stratego</h1>
		<p class="lede">{info.lede}</p>
	</header>

	<div class="pick">
		<GamePicker value={game} />
	</div>

	<nav class="menu" aria-label="Game menu">
		{#if saved}
			<a class="card resume" href={resolve('/online')}>
				<strong>Rejoin your game</strong>
				<span>Room {saved.code}. Pick up where you left off.</span>
			</a>
		{/if}
		<a class="card primary" href={resolve('/play')}>
			<strong>Play the computer</strong>
			<span>{info.computer}</span>
		</a>
		<a class="card" href={resolve('/online')}>
			<strong>Play with a friend</strong>
			<span>Make a private room and share a code or link. No account, not rated.</span>
		</a>
		<a class="card" href={resolve('/play?mode=hotseat')}>
			<strong>Pass and play</strong>
			<span>Two people, one device, with a screen between turns.</span>
		</a>
		<a class="card" href={resolve(`/rules?game=${game}`)}>
			<strong>How to play</strong>
			<span>Pieces, movement, battles and how a game is won.</span>
		</a>
		<a class="card" href={resolve('/replay')}>
			<strong>Watch a replay</strong>
			<span>Step through a finished game, from either side or with every piece shown.</span>
		</a>
		{#if game === 'field_tactics'}
			<a class="card" href={resolve('/themes')}>
				<strong>Board styles</strong>
				<span>Minimal, 2D, 8-bit and 3D, with variants of each.</span>
			</a>
		{/if}
	</nav>

	<section class="style" aria-labelledby="style-head">
		<h2 id="style-head">Your style</h2>
		<StylePicker {game} />
	</section>

	{#if pwa.installable || pwa.offlineReady}
		<section class="app-note" aria-label="App">
			{#if pwa.installable}
				<button type="button" onclick={() => pwa.install()}>Install the app</button>
			{/if}
			{#if pwa.offlineReady}
				<p>Ready to play offline. Games against the computer and pass-and-play need no connection.</p>
			{/if}
		</section>
	{/if}
</main>

<style>
	.home {
		max-width: 40rem;
		margin: 0 auto;
		padding: 2rem 1rem 3rem;
	}

	.eyebrow {
		margin: 0;
		color: var(--accent);
		font-size: 0.8rem;
		font-weight: 700;
		letter-spacing: 0.1em;
		text-transform: uppercase;
	}

	h1 {
		margin: 0.2rem 0 0.6rem;
		font-size: 2.4rem;
	}

	.lede {
		margin: 0;
		color: var(--muted);
	}

	.menu {
		display: grid;
		gap: 0.6rem;
		margin: 1rem 0 2rem;
	}

	.pick {
		margin-top: 1.25rem;
	}

	.card {
		display: grid;
		gap: 0.15rem;
		padding: 0.9rem 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
		color: var(--text);
		text-decoration: none;
	}

	.card:hover {
		border-color: #46607b;
	}

	.card.primary {
		border-color: transparent;
		background: var(--accent);
		color: #1b1405;
	}

	.card.resume {
		border-color: var(--accent);
	}

	.card span {
		font-size: 0.9rem;
		opacity: 0.8;
	}

	.style {
		padding: 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	h2 {
		margin: 0 0 0.6rem;
		font-size: 1rem;
	}

	.app-note {
		display: flex;
		flex-wrap: wrap;
		gap: 0.75rem;
		align-items: center;
		margin-top: 1rem;
		color: var(--muted);
		font-size: 0.85rem;
	}

	.app-note p {
		margin: 0;
	}

	.app-note button {
		min-height: 2.5rem;
		padding: 0 1rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
		cursor: pointer;
	}
</style>
