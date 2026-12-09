<script lang="ts">
	import type { PieceKind, Player, PoolEntry, Variant } from '#lib/engine/types.ts';
	import { orderFor, PIECES } from '#lib/pieces.ts';
	import PieceToken from './PieceToken.svelte';

	let {
		game = 'field_tactics',
		pool,
		armed = null,
		onarm,
		owner,
		style,
		variant
	}: {
		game?: Variant;
		pool: PoolEntry[];
		armed?: PieceKind | null;
		onarm: (kind: PieceKind | null) => void;
		/** Your army colour, as the viewer sees it. */
		owner: Player;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
	} = $props();

	const order = $derived(orderFor(game));
	const remaining = (kind: PieceKind) => pool.find((entry) => entry.kind === kind)?.remaining ?? 0;
	const left = $derived(order.reduce((sum, kind) => sum + remaining(kind), 0));
</script>

<section class="pool" aria-label="Pieces to place">
	<div class="head">
		<h3>Your pieces</h3>
		<span class="sub">{left === 0 ? 'All placed' : `${left} left to place`}</span>
	</div>
	<ul>
		{#each order as kind (kind)}
			{@const count = remaining(kind)}
			<li>
				<button
					type="button"
					class="item"
					class:armed={armed === kind}
					disabled={count === 0}
					aria-pressed={armed === kind}
					aria-label={`${PIECES[kind].name}: ${count} left to place`}
					title={`${PIECES[kind].name}: ${count} left`}
					draggable={count > 0}
					ondragstart={(event) => event.dataTransfer?.setData('text/plain', `place:${kind}`)}
					onclick={() => onarm(armed === kind ? null : kind)}
				>
					<svg viewBox="0 0 100 100" aria-hidden="true"><PieceToken {kind} {owner} {style} {variant} /></svg>
					<span class="count" aria-hidden="true">×{count}</span>
				</button>
			</li>
		{/each}
	</ul>
</section>

<style>
	.pool {
		min-width: 0;
	}

	.head {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 0.6rem;
		margin-bottom: 0.4rem;
	}

	h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--muted);
	}

	.sub {
		color: var(--muted);
		font-size: 0.8rem;
	}

	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(3.2rem, 1fr));
		gap: 0.35rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.item {
		display: flex;
		flex-direction: column;
		align-items: center;
		width: 100%;
		padding: 0.2rem 0 0.15rem;
		border: 1px solid transparent;
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 0.75rem;
		cursor: grab;
		touch-action: manipulation;
	}

	.item svg {
		display: block;
		width: 2.6rem;
		height: 2.6rem;
	}

	.item:disabled {
		opacity: 0.35;
		cursor: default;
	}

	.item.armed {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 18%, var(--panel-2));
	}

	.count {
		color: var(--muted);
		font-weight: 700;
	}
</style>
