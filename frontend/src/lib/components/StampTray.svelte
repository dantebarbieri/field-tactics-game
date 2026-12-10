<script lang="ts">
	import type { PieceKind, Player, Variant } from '#lib/engine/types.ts';
	import { orderFor, PIECES } from '#lib/pieces.ts';
	import StampFace from './StampFace.svelte';

	let {
		game = 'field_tactics',
		armed = null,
		onarm,
		placed,
		left,
		onclear,
		owner,
		style,
		variant,
		model = null,
		possible = null
	}: {
		game?: Variant;
		armed?: PieceKind | null;
		onarm: (kind: PieceKind | null) => void;
		/** How many hidden enemy pieces carry each stamp right now. */
		placed: Partial<Record<PieceKind, number>>;
		/** How many of each rank the enemy still has, going by the starting roster and what you have seen captured. */
		left: Partial<Record<PieceKind, number>>;
		onclear?: () => void;
		/** The enemy's army colour as the viewer sees it; stamps are drawn like the pieces they guess at. */
		owner: Player;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
		/** The 3D model set while the 3D theme is active. */
		model?: string | null;
		/** Beginner hints for the piece being looked at: stamps outside this set cannot be right. */
		possible?: ReadonlySet<PieceKind> | null;
	} = $props();

	const order = $derived(orderFor(game));
	const total = $derived(order.reduce((sum, kind) => sum + (placed[kind] ?? 0), 0));
	const remaining = (kind: PieceKind) => left[kind] ?? 0;
	const over = (kind: PieceKind) => (placed[kind] ?? 0) > remaining(kind);
	const label = (kind: PieceKind) => {
		const count = placed[kind] ?? 0;
		const base = `${PIECES[kind].name} stamp: ${count} placed, ${remaining(kind)} left in the enemy army`;
		const ruled = possible && !possible.has(kind) ? '. The hints rule this out for the piece you are looking at' : '';
		return (over(kind) ? `${base}. More stamps than pieces left; that is allowed.` : base) + ruled;
	};
</script>

<section class="tray" aria-label="Stamp tray">
	<div class="head">
		<h3>Stamps</h3>
		<span class="sub">Private notes. Only you see them.</span>
		{#if onclear && total > 0}
			<button type="button" class="link" onclick={onclear}>Clear all</button>
		{/if}
	</div>
	<ul>
		{#each order as kind (kind)}
			<li>
				<button
					type="button"
					class="stamp"
					class:armed={armed === kind}
					class:over={over(kind)}
					class:ruled={possible !== null && !possible.has(kind)}
					aria-pressed={armed === kind}
					aria-label={label(kind)}
					title={`${PIECES[kind].name}: ${placed[kind] ?? 0} placed, ${remaining(kind)} left`}
					draggable="true"
					ondragstart={(event) => event.dataTransfer?.setData('text/plain', kind)}
					onclick={() => onarm(armed === kind ? null : kind)}
				>
					<span class="face"><StampFace {kind} {owner} {style} {variant} {model} /></span>
					<span class="count" aria-hidden="true"><b>{placed[kind] ?? 0}</b>/{remaining(kind)}</span>
				</button>
			</li>
		{/each}
	</ul>
	<p class="hint" role="status">
		{#if armed}
			<strong>{PIECES[armed].name}</strong> in hand. Tap hidden enemy pieces to stamp them; tap a stamped piece again to peel it off.
		{:else}
			Pick a stamp, then tap an enemy piece. Counts read “stamped / left”.
		{/if}
	</p>
</section>

<style>
	/* Beginner hints: this rank is impossible for the piece being looked at. */
	.stamp.ruled {
		opacity: 0.35;
	}

	.tray {
		min-width: 0;
	}

	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0.15rem 0.6rem;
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
		flex: 1;
		color: var(--muted);
		font-size: 0.8rem;
	}

	.link {
		border: 0;
		background: none;
		color: var(--accent);
		font-size: 0.82rem;
		cursor: pointer;
		text-decoration: underline;
	}

	ul {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(3.1rem, 1fr));
		gap: 0.35rem;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	.stamp {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 0.1rem;
		width: 100%;
		padding: 0.2rem 0 0.1rem;
		border: 1px solid transparent;
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--muted);
		font-size: 0.72rem;
		cursor: grab;
		touch-action: manipulation;
	}

	.face {
		display: block;
		width: 2.6rem;
		height: 2.6rem;
	}

	.count b {
		color: var(--text);
		font-size: 0.82rem;
	}

	.stamp.armed {
		border-color: var(--accent);
		background: color-mix(in srgb, var(--accent) 18%, var(--panel-2));
	}

	.stamp.over {
		border-color: #ff9b5d;
	}

	.stamp.over .count b {
		color: #ffb27d;
	}

	.hint {
		margin: 0.45rem 0 0;
		font-size: 0.82rem;
		color: var(--muted);
	}
</style>
