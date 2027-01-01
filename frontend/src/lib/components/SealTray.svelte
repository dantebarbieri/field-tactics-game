<script lang="ts">
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { PIECE_ORDER, PIECES } from '#lib/pieces.ts';
	import StampFace from './StampFace.svelte';

	let {
		armed = null,
		onarm,
		owner,
		style,
		variant,
		model = null
	}: {
		armed?: PieceKind | null;
		onarm: (kind: PieceKind | null) => void;
		/** The enemy's army color as the viewer sees it. */
		owner: Player;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
		model?: string | null;
	} = $props();

	let strip: HTMLUListElement | undefined = $state();

	function scroll(direction: -1 | 1) {
		strip?.scrollBy({ left: direction * 180, behavior: 'smooth' });
	}
</script>

<section class="tray" aria-label="Stamp tray">
	<h3>Stamps <span>private notes, only you see them</span></h3>
	<div class="row">
		<button type="button" class="arrow" aria-label="Scroll stamps left" onclick={() => scroll(-1)}>‹</button>
		<ul bind:this={strip}>
			{#each PIECE_ORDER as kind}
				<li>
					<button
						type="button"
						class="seal"
						class:armed={armed === kind}
						aria-pressed={armed === kind}
						aria-label={`${PIECES[kind].name} stamp`}
						title={PIECES[kind].name}
						draggable="true"
						ondragstart={(event) => {
							event.dataTransfer?.setData('text/plain', kind);
							onarm(kind);
						}}
						onclick={() => onarm(armed === kind ? null : kind)}
					>
						<StampFace {kind} {owner} {style} {variant} {model} />
					</button>
				</li>
			{/each}
		</ul>
		<button type="button" class="arrow" aria-label="Scroll stamps right" onclick={() => scroll(1)}>›</button>
	</div>
	<p class="hint">
		{#if armed}
			<strong>{PIECES[armed].name}</strong> stamp in hand. Tap a hidden enemy piece to stick it on, or tap the piece again to peel it off.
		{:else}
			Pick a stamp, then tap a hidden enemy piece, or drag a stamp onto one.
		{/if}
	</p>
</section>

<style>
	.tray {
		min-width: 0;
	}

	h3 {
		margin: 0 0 0.35rem;
		font-size: 0.78rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--muted);
	}

	h3 span {
		margin-left: 0.4rem;
		font-weight: 500;
		text-transform: none;
		letter-spacing: 0;
	}

	.row {
		display: flex;
		align-items: center;
		gap: 4px;
	}

	ul {
		display: flex;
		flex: 1;
		gap: 6px;
		margin: 0;
		padding: 4px 2px;
		overflow-x: auto;
		list-style: none;
		scrollbar-width: none;
	}

	.seal {
		display: block;
		width: 46px;
		height: 46px;
		padding: 0;
		border: 0;
		border-radius: 10px;
		background: none;
		cursor: grab;
	}

	.seal.armed {
		outline: 3px solid var(--accent);
		outline-offset: 2px;
	}

	.arrow {
		flex-shrink: 0;
		width: 40px;
		height: 46px;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 1.3rem;
		cursor: pointer;
	}

	.hint {
		margin: 0.35rem 0 0;
		font-size: 0.85rem;
		color: var(--muted);
	}
</style>
