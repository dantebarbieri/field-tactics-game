<script lang="ts">
	import type { PieceKind, Player, Variant } from '#lib/engine/types.ts';
	import { paintFor } from '#lib/colours.ts';
	import { colours } from '#lib/colours.svelte.ts';
	import { pieceName } from '#lib/pieces.ts';
	import PieceToken from './PieceToken.svelte';

	let {
		game = 'field_tactics',
		title,
		owner,
		viewer,
		pieces,
		showKinds,
		style,
		variant,
		hidden = null
	}: {
		game?: Variant;
		title: string;
		/** The seat these pieces belong to. */
		owner: Player;
		/** The seat looking at the board, or `null` for a spectator; this decides the army colour. */
		viewer: Player | null;
		pieces: { id: number; kind: PieceKind | null }[];
		/** Whether the viewer may see what these pieces were (captured pieces are face-up in both games). */
		showKinds: boolean;
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
		/** Pieces still flying in from the board: their slot is kept but not drawn yet. */
		hidden?: ReadonlySet<number> | null;
	} = $props();

	const sorted = $derived([...pieces].sort((a, b) => a.id - b.id));
	const paint = $derived(paintFor(owner, viewer, colours.mode, game));
	const nameOf = (piece: { kind: PieceKind | null }) => (showKinds && piece.kind ? pieceName(piece.kind) : 'Hidden piece');
</script>

<section class="bank" aria-label={title}>
	<h3>{title} <span>{pieces.length}</span></h3>
	<ul>
		{#each sorted as piece (piece.id)}
			<li title={nameOf(piece)} data-bank-piece={piece.id} class:landing={hidden?.has(piece.id)}>
				<svg viewBox="0 0 100 100" role="img" aria-label={nameOf(piece)}>
					<PieceToken kind={showKinds ? piece.kind : null} owner={paint} {style} {variant} />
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

	li.landing {
		visibility: hidden;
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
