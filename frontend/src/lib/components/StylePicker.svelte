<script lang="ts">
	import { COLOUR_MODES } from '#lib/colours.ts';
	import { colours } from '#lib/colours.svelte.ts';
	import type { Variant } from '#lib/engine/types.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { style } from '#lib/style.svelte.ts';
	import { BOARD_PALETTES, PIECE_VARIANTS, THEMES } from '#lib/themes.ts';

	let { game = 'field_tactics' }: { game?: Variant } = $props();

	// Stratego has no 3D board, so it offers the flat themes and shows the one it falls back to.
	const stratego = $derived(game === 'stratego');
	const themes = $derived(stratego ? THEMES.filter((theme) => theme.id !== '3d') : THEMES);
	const active = $derived(stratego ? style.flat : style.theme);
	const choice = $derived(style.choices[active]);
	const pieces = $derived(PIECE_VARIANTS[active]);
	const boards = $derived(BOARD_PALETTES[active]);
</script>

<div class="picker">
	<fieldset>
		<legend>Style</legend>
		<div class="row">
			{#each themes as theme (theme.id)}
				<label class="chip" class:on={active === theme.id}>
					<input type="radio" name="theme" value={theme.id} checked={active === theme.id} onchange={() => style.setTheme(theme.id)} />
					{theme.label}
				</label>
			{/each}
		</div>
		<p class="hint">{THEMES.find((theme) => theme.id === active)?.blurb}</p>
	</fieldset>

	{#if pieces.length > 1}
		<fieldset>
			<legend>Pieces</legend>
			<div class="row">
				{#each pieces as piece (piece.id)}
					<label class="chip" class:on={choice.piece === piece.id} title={piece.blurb}>
						<input type="radio" name="piece" value={piece.id} checked={choice.piece === piece.id} onchange={() => style.setPiece(piece.id, active)} />
						{piece.label}
					</label>
				{/each}
			</div>
		</fieldset>
	{/if}

	{#if boards.length > 1}
		<fieldset>
			<legend>Ground</legend>
			<div class="row">
				{#each boards as board (board.id)}
					<label class="chip" class:on={choice.board === board.id} title={board.blurb}>
						<input type="radio" name="board" value={board.id} checked={choice.board === board.id} onchange={() => style.setBoard(board.id, active)} />
						{board.label}
					</label>
				{/each}
			</div>
		</fieldset>
	{/if}

	{#if stratego}
		<p class="hint">Classic Stratego keeps fixed armies: red moves first, blue second.</p>
	{:else}
		<fieldset>
			<legend>Army colours</legend>
			<div class="row">
				{#each COLOUR_MODES as mode (mode.id)}
					<label class="chip" class:on={colours.mode === mode.id} title={mode.blurb}>
						<input type="radio" name="colours" value={mode.id} checked={colours.mode === mode.id} onchange={() => colours.set(mode.id)} />
						{mode.label}
					</label>
				{/each}
			</div>
			<p class="hint">{COLOUR_MODES.find((mode) => mode.id === colours.mode)?.blurb}</p>
		</fieldset>
	{/if}

	<fieldset>
		<legend>Motion</legend>
		<label class="check">
			<input type="checkbox" checked={motion.reduced} disabled={motion.system} onchange={(event) => (motion.setting = event.currentTarget.checked ? 'reduce' : 'system')} />
			Reduce motion
			{#if motion.system}<span class="hint">(your device already asks for this)</span>{/if}
		</label>
	</fieldset>
</div>

<style>
	.picker {
		display: grid;
		gap: 0.9rem;
	}

	fieldset {
		margin: 0;
		padding: 0;
		border: 0;
		min-width: 0;
	}

	legend {
		padding: 0;
		margin-bottom: 0.35rem;
		font-size: 0.78rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--muted);
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.chip {
		position: relative;
		display: inline-flex;
		align-items: center;
		min-height: 2.4rem;
		padding: 0 0.85rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--panel-2);
		cursor: pointer;
		font-size: 0.9rem;
	}

	.chip.on {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 18%, var(--panel-2));
	}

	.chip input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}

	.chip:focus-within {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.hint {
		margin: 0.35rem 0 0;
		color: var(--muted);
		font-size: 0.85rem;
	}

	.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 2.4rem;
	}
</style>
