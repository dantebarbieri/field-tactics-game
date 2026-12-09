<script lang="ts">
	import type { Variant } from '#lib/engine/types.ts';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { GAMES, gameInfo } from '#lib/games.ts';

	let {
		legend = 'Game',
		value = gameChoice.variant,
		onchange
	}: {
		legend?: string;
		value?: Variant;
		onchange?: (game: Variant) => void;
	} = $props();

	function pick(game: Variant) {
		gameChoice.set(game);
		onchange?.(game);
	}
</script>

<fieldset class="games">
	<legend>{legend}</legend>
	<div class="row">
		{#each GAMES as game (game.id)}
			<label class="chip" class:on={value === game.id}>
				<input type="radio" name="game" value={game.id} checked={value === game.id} onchange={() => pick(game.id)} />
				{game.label}
			</label>
		{/each}
	</div>
	<p class="hint">{gameInfo(value).blurb}</p>
</fieldset>

<style>
	.games {
		margin: 0;
		padding: 0.8rem 0.9rem 0.9rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	legend {
		padding: 0 0.3rem;
		color: var(--muted);
		font-size: 0.8rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.chip {
		display: inline-flex;
		align-items: center;
		min-height: 2.6rem;
		padding: 0 0.95rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--panel-2);
		cursor: pointer;
	}

	.chip.on {
		border-color: var(--accent);
		color: var(--accent);
	}

	.chip input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}

	.chip:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.hint {
		margin: 0.6rem 0 0;
		color: var(--muted);
		font-size: 0.88rem;
	}
</style>
