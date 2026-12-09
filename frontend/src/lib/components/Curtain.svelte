<script lang="ts">
	import { onMount } from 'svelte';
	import type { Player } from '#lib/engine/types.ts';

	let {
		next,
		name,
		ondone
	}: {
		/** The seat about to take the device. */
		next: Player;
		name: string;
		ondone: () => void;
	} = $props();

	let button = $state<HTMLButtonElement>();

	onMount(() => button?.focus());
</script>

<div class="curtain" role="dialog" aria-modal="true" aria-labelledby="curtain-title">
	<div class="card">
		<h2 id="curtain-title">Pass the device to {name}</h2>
		<p>The board is hidden. Press the button when {name} is ready to see their pieces.</p>
		<button bind:this={button} type="button" onclick={ondone} data-next={next}>I am {name}</button>
	</div>
</div>

<style>
	.curtain {
		position: fixed;
		inset: 0;
		z-index: 60;
		display: grid;
		place-items: center;
		padding: 1rem;
		background: var(--bg);
	}

	.card {
		box-sizing: border-box;
		width: min(26rem, 100%);
		padding: 1.5rem;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: var(--panel);
		text-align: center;
	}

	h2 {
		margin: 0 0 0.5rem;
		font-size: 1.25rem;
	}

	p {
		margin: 0 0 1.2rem;
		color: var(--muted);
	}

	button {
		min-height: 3rem;
		padding: 0 1.6rem;
		border: 0;
		border-radius: 10px;
		background: var(--accent);
		color: #1b1405;
		font-weight: 700;
		cursor: pointer;
	}
</style>
