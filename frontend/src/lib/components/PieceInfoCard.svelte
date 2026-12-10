<script lang="ts">
	import type { CombatChart, PieceKind, Player } from '#lib/engine/types.ts';
	import { orderFor, PIECES } from '#lib/pieces.ts';
	import { matchupsFor } from '#lib/play/chart.ts';
	import type { CellInfo } from '#lib/play/inspect.ts';
	import PieceToken from './PieceToken.svelte';
	import RankIcon from './RankIcon.svelte';
	import StampFace from './StampFace.svelte';

	let {
		info,
		chart,
		behind,
		paint,
		style,
		variant,
		model = null,
		hint,
		onstamp,
		possible = null
	}: {
		/** What may be said about the selected cell, or `null` when nothing is selected. */
		info: CellInfo | null;
		chart: CombatChart;
		/** What stands behind your Regiment, for its live chart column. */
		behind?: PieceKind | null;
		/** The paint of the piece on the cell, as the viewer sees it. */
		paint: Player;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
		model?: string | null;
		/** A line of guidance when nothing is selected. */
		hint: string;
		/** Set when the piece is a hidden enemy: puts, changes or clears the private stamp. */
		onstamp?: ((kind: PieceKind | null) => void) | null;
		/** Beginner hints: what this hidden piece could still be, strongest first. */
		possible?: readonly PieceKind[] | null;
	} = $props();

	const matchups = $derived(info?.kind ? matchupsFor(chart, info.kind, behind) : null);
	const lists = $derived(
		matchups
			? ([
					['Beats', matchups.wins],
					['Loses to', matchups.loses],
					['Trades with', matchups.ties]
				] as const).filter(([, kinds]) => kinds.length > 0)
			: []
	);
</script>

<section class="card" aria-label="Selected piece">
	{#if !info || info.id === null}
		<p class="hint">{info ? info.title + '. ' : ''}{hint}</p>
	{:else}
		<div class="top">
			<div class="face" class:pixel={style === '8bit'} aria-hidden="true">
				{#if info.stamp}
					<StampFace kind={info.stamp} owner={paint} {style} {variant} {model} />
				{:else}
					<svg viewBox="0 0 100 100"><PieceToken kind={info.kind} owner={paint} {style} {variant} /></svg>
				{/if}
			</div>
			<div class="text">
				<p class="title">{info.title}</p>
				{#if info.detail}<p class="detail">{info.detail}</p>{/if}
			</div>
		</div>

		{#if possible && possible.length > 0}
			<div class="could" data-testid="could-be">
				<span>{possible.length === 1 ? 'Must be' : `Could be (${possible.length})`}</span>
				<ul>
					{#each possible as kind (kind)}
						<li><RankIcon {kind} size={22} title={PIECES[kind].name} /></li>
					{/each}
				</ul>
			</div>
		{/if}

		{#if onstamp}
			<label class="stamp">
				<span>Stamp as</span>
				<select
					value={info.stamp ?? ''}
					onchange={(event) => {
						const value = event.currentTarget.value;
						onstamp(value === '' ? null : (value as PieceKind));
					}}
				>
					<option value="">No stamp</option>
					{#each orderFor(chart.variant) as kind (kind)}
						<option value={kind}>{PIECES[kind].name}</option>
					{/each}
				</select>
			</label>
		{/if}

		{#if lists.length > 0}
			<dl class="matchups">
				{#each lists as [label, kinds] (label)}
					<div>
						<dt>{label}</dt>
						<dd>
							<ul>
								{#each kinds as kind (kind)}
									<li><RankIcon {kind} size={22} title={PIECES[kind].name} /></li>
								{/each}
							</ul>
						</dd>
					</div>
				{/each}
			</dl>
		{/if}
	{/if}
</section>

<style>
	.could {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.3rem 0.5rem;
		margin-top: 0.55rem;
		font-size: 0.82rem;
		color: var(--muted);
	}

	.could span {
		font-weight: 650;
		color: #9be28f;
	}

	.could ul {
		display: flex;
		flex-wrap: wrap;
		gap: 3px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.card {
		min-height: 5.5rem;
		padding: 0.7rem 0.8rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
		min-width: 0;
	}

	.hint {
		margin: 0;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.top {
		display: flex;
		gap: 0.7rem;
		align-items: flex-start;
	}

	.face {
		flex: none;
		width: 3.2rem;
		height: 3.2rem;
	}

	/* Pixel pieces are drawn without a ground, so the card gives them the board's grass. */
	.face.pixel {
		border: 2px solid #1a1c2c;
		border-radius: 6px;
		background: #3c9a5c;
	}

	.face :global(svg),
	.face :global(img) {
		display: block;
		width: 100%;
		height: 100%;
	}

	.text {
		min-width: 0;
	}

	.title {
		margin: 0;
		font-weight: 650;
		font-size: 0.95rem;
	}

	.detail {
		margin: 0.15rem 0 0;
		color: var(--muted);
		font-size: 0.85rem;
	}

	.stamp {
		display: flex;
		align-items: center;
		gap: 0.6rem;
		margin-top: 0.6rem;
		font-size: 0.85rem;
		color: var(--muted);
	}

	select {
		min-height: 2.4rem;
		flex: 1;
		min-width: 0;
		padding: 0 0.5rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel-2);
		color: var(--text);
	}

	.matchups {
		display: grid;
		gap: 0.35rem;
		margin: 0.6rem 0 0;
	}

	.matchups div {
		display: flex;
		align-items: center;
		gap: 0.6rem;
	}

	dt {
		flex: none;
		width: 5.4rem;
		color: var(--muted);
		font-size: 0.8rem;
	}

	dd {
		margin: 0;
		min-width: 0;
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 0.2rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}
</style>
