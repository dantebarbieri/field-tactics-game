<script lang="ts">
	import type { PieceKind, Player } from '$lib/engine/types';
	import { pieceName } from '$lib/pieces';
	import type { PreviewPiece } from '$lib/preview';
	import PieceToken from './PieceToken.svelte';

	let {
		title,
		owner,
		pieces,
		showKinds,
		style,
		variant
	}: {
		title: string;
		owner: Player;
		pieces: PreviewPiece[];
		/** Whether the viewer may see what these pieces were (captured pieces are face-up in the DS). */
		showKinds: boolean;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
	} = $props();

	const sorted = $derived([...pieces].sort((a, b) => a.id - b.id));
</script>

<section class="bank" aria-label={title}>
	<h3>{title} <span>{pieces.length}</span></h3>
	<ul>
		{#each sorted as piece (piece.id)}
			<li title={showKinds ? pieceName(piece.kind) : 'Hidden piece'}>
				<svg viewBox="0 0 100 100" role="img" aria-label={showKinds ? pieceName(piece.kind) : 'Hidden piece'}>
					<PieceToken kind={showKinds ? (piece.kind as PieceKind) : null} {owner} {style} {variant} />
				</svg>
			</li>
		{:else}
			<li class="none">None yet</li>
		{/each}
	</ul>
</section>

<style>
	.bank {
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
		margin-left: 0.3rem;
		padding: 0 0.4rem;
		border-radius: 999px;
		background: var(--panel-2);
		color: var(--text);
	}

	ul {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin: 0;
		padding: 0;
		list-style: none;
	}

	li {
		width: 38px;
		height: 38px;
	}

	li.none {
		width: auto;
		height: auto;
		align-self: center;
		color: var(--muted);
		font-size: 0.82rem;
	}

	svg {
		display: block;
		width: 100%;
		height: 100%;
	}
</style>
