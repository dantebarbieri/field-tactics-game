<script lang="ts">
	import type { CombatChart, Outcome, PieceKind } from '#lib/engine/types.ts';
	import { chartCell, OUTCOME_TEXT, regimentColumn } from '#lib/play/chart.ts';
	import { pieceName } from '#lib/pieces.ts';
	import RankIcon from './RankIcon.svelte';

	let {
		chart,
		behind,
		attacker = null,
		defenders = []
	}: {
		chart: CombatChart;
		/**
		 * What stands directly behind your Regiment: it fights as that piece, so its column
		 * follows your layout. `undefined` when you have no Regiment to read it from.
		 */
		behind?: PieceKind | null;
		/** Row to highlight: the piece you have selected. */
		attacker?: PieceKind | null;
		/** Columns to highlight: kinds the selected target could be. */
		defenders?: readonly PieceKind[];
	} = $props();

	const regiment = $derived(regimentColumn(chart, behind));
	const cell = (row: number, column: number): Outcome | null => chartCell(chart, regiment, row, column);
	const sentence = (attackerKind: PieceKind, target: PieceKind, outcome: Outcome | null) => {
		if (!outcome) return `${pieceName(attackerKind)} attacking ${pieceName(target)}: depends on your layout`;
		return `${pieceName(attackerKind)} attacking ${pieceName(target)}: ${OUTCOME_TEXT[outcome].label.toLowerCase()}`;
	};
</script>

<div class="chart" role="region" aria-label="Strength chart" tabindex="-1">
	<table>
		<caption class="sr-only">
			Rows are the attacking piece and columns the defending piece. ● the attacker wins, ✕ the attacker loses, ◆ both are removed.
		</caption>
		<thead>
			<tr>
				<th scope="col" class="corner"><span class="sr-only">Attacker</span><span aria-hidden="true">↘</span></th>
				{#each chart.kinds as kind (kind)}
					<th scope="col" class:hot={defenders.includes(kind)} title={pieceName(kind)}>
						<RankIcon {kind} size={22} title={pieceName(kind)} />
					</th>
				{/each}
			</tr>
		</thead>
		<tbody>
			{#each chart.rows as row, r (row.attacker)}
				<tr class:hot={attacker === row.attacker}>
					<th scope="row" title={pieceName(row.attacker)}>
						<RankIcon kind={row.attacker} size={22} title={pieceName(row.attacker)} />
					</th>
					{#each chart.kinds as kind, c (kind)}
						{@const outcome = cell(r, c)}
						<td
							class={outcome ?? 'unknown'}
							class:hot={defenders.includes(kind)}
							class:both={(attacker === row.attacker) && defenders.includes(kind)}
							aria-label={sentence(row.attacker, kind, outcome)}
							title={sentence(row.attacker, kind, outcome)}
						>
							<span aria-hidden="true">{outcome ? OUTCOME_TEXT[outcome].symbol : '·'}</span>
						</td>
					{/each}
				</tr>
			{/each}
		</tbody>
	</table>
</div>

<ul class="legend" aria-label="Key">
	{#each Object.entries(OUTCOME_TEXT) as [outcome, info] (outcome)}
		<li><span class={outcome} aria-hidden="true">{info.symbol}</span> {info.label}</li>
	{/each}
</ul>
{#if chart.variant === 'stratego'}
	<p class="note">
		Equal ranks remove each other. A Spy beats the Marshal only when the Spy attacks. A Miner defuses a Bomb; any other attacker that hits a Bomb is destroyed. Any piece that reaches the Flag captures it and wins.
	</p>
{:else if behind === undefined}
	<p class="note">Your Regiment is gone, so its column is blank.</p>
{:else}
	<p class="note">
		The Regiment column follows your layout: it fights as the piece directly behind it ({behind ? pieceName(behind) : 'nothing, so it loses'}).
	</p>
{/if}

<style>
	.chart {
		overflow: auto;
		border: 1px solid var(--line);
		border-radius: 10px;
		max-height: min(60vh, 34rem);
	}

	table {
		border-collapse: separate;
		border-spacing: 0;
		width: 100%;
		min-width: 30rem;
		table-layout: fixed;
		font-size: 0.85rem;
	}

	th,
	td {
		height: 1.9rem;
		padding: 0;
		border-right: 1px solid var(--line);
		border-bottom: 1px solid var(--line);
		text-align: center;
	}

	thead th {
		position: sticky;
		top: 0;
		z-index: 2;
		background: var(--panel-2);
	}

	tbody th,
	.corner {
		position: sticky;
		left: 0;
		z-index: 1;
		width: 2.4rem;
		background: var(--panel-2);
	}

	.corner {
		z-index: 3;
		color: var(--muted);
	}

	th :global(svg) {
		margin: 0 auto;
	}

	td.attacker_wins {
		color: #8fe39a;
	}

	td.defender_wins {
		color: #ff8c8c;
	}

	td.both_removed {
		color: #ffd27a;
	}

	td.unknown {
		color: var(--muted);
	}

	td span {
		font-weight: 700;
	}

	/* The selected piece's row and the candidate columns stand out; where they cross, the cell is boxed. */
	tr.hot th,
	tr.hot td,
	th.hot,
	td.hot {
		background: color-mix(in srgb, var(--accent) 16%, var(--panel));
	}

	thead th.hot {
		background: color-mix(in srgb, var(--accent) 30%, var(--panel-2));
	}

	tbody tr.hot th {
		background: color-mix(in srgb, var(--accent) 30%, var(--panel-2));
	}

	td.both {
		background: color-mix(in srgb, var(--accent) 38%, var(--panel));
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}

	.legend {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem 1.2rem;
		margin: 0.7rem 0 0;
		padding: 0;
		list-style: none;
		color: var(--muted);
		font-size: 0.85rem;
	}

	.legend span {
		font-weight: 700;
	}

	.legend .attacker_wins {
		color: #8fe39a;
	}

	.legend .defender_wins {
		color: #ff8c8c;
	}

	.legend .both_removed {
		color: #ffd27a;
	}

	.note {
		margin: 0.5rem 0 0;
		color: var(--muted);
		font-size: 0.85rem;
	}
</style>
