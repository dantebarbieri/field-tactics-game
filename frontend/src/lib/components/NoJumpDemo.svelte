<script lang="ts">
	import { colours } from '#lib/colours.svelte.ts';
	import { paintFor } from '#lib/colours.ts';
	import PieceToken from './PieceToken.svelte';

	let { style = '2d', variant }: { style?: 'minimal' | '2d' | '8bit'; variant?: string } = $props();

	// The diagram is drawn from South's seat, so the Tank and Major are the viewer's own.
	const own = $derived(paintFor('south', 'south', colours.mode));
	const foe = $derived(paintFor('north', 'south', colours.mode));
</script>

<!-- A tiny diagram of the no-jump rule: the second cell is out of reach whenever the first is occupied. -->
<div class="demo">
	<figure>
		<svg viewBox="0 0 180 330" role="img" aria-label="A Tank with a friendly piece in front of it cannot move at all in that direction">
			{#each [0, 1, 2] as row}
				<rect x="40" y={row * 105 + 6} width="100" height="100" rx="8" fill="#243241" stroke="#3a4b5e" stroke-width="2" />
			{/each}
			<rect x="40" y="6" width="100" height="100" rx="8" fill="none" stroke="#e5604a" stroke-width="4" stroke-dasharray="10 8" />
			<text x="90" y="72" class="mark bad">✕</text>
			<g transform="translate(40 111)"><PieceToken kind="major" owner={own} {style} {variant} /></g>
			<g transform="translate(40 216)"><PieceToken kind="tank" owner={own} {style} {variant} /></g>
			<path d="M90 214 L90 176" stroke="#e5604a" stroke-width="6" stroke-linecap="round" />
			<text x="90" y="170" class="mark bad small">✕</text>
		</svg>
		<figcaption>Friendly piece in the way: the Tank can't pass it or land beyond it.</figcaption>
	</figure>
	<figure>
		<svg viewBox="0 0 180 330" role="img" aria-label="A Tank with an enemy piece in front can attack it, but cannot reach the cell behind it">
			{#each [0, 1, 2] as row}
				<rect x="40" y={row * 105 + 6} width="100" height="100" rx="8" fill="#243241" stroke="#3a4b5e" stroke-width="2" />
			{/each}
			<rect x="40" y="6" width="100" height="100" rx="8" fill="none" stroke="#e5604a" stroke-width="4" stroke-dasharray="10 8" />
			<text x="90" y="72" class="mark bad">✕</text>
			<g transform="translate(40 111)"><PieceToken kind={null} owner={foe} {style} {variant} /></g>
			<g transform="translate(40 216)"><PieceToken kind="tank" owner={own} {style} {variant} /></g>
			<path d="M90 214 L90 182" stroke="#5fcf80" stroke-width="6" stroke-linecap="round" />
			<path d="M78 192 L90 176 L102 192" stroke="#5fcf80" stroke-width="6" fill="none" stroke-linecap="round" stroke-linejoin="round" />
		</svg>
		<figcaption>Enemy piece in the way: the Tank may attack it, and the move ends there.</figcaption>
	</figure>
</div>

<style>
	.demo {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: 0.75rem;
		margin: 0;
	}

	figure {
		margin: 0;
	}

	svg {
		display: block;
		width: 100%;
		height: auto;
		background: #121a23;
		border-radius: 8px;
	}

	figcaption {
		margin-top: 0.4rem;
		font-size: 0.8rem;
		color: var(--muted);
	}

	.mark {
		text-anchor: middle;
		font: 700 56px system-ui, sans-serif;
	}

	.mark.small {
		font-size: 28px;
	}

	.bad {
		fill: #e5604a;
	}
</style>
