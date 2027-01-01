<script lang="ts">
	import type { PieceKind } from '#lib/engine/types.ts';
	import PieceGlyph from './PieceGlyph.svelte';

	let {
		kind,
		size = 28,
		color = 'currentColor',
		title
	}: {
		kind: PieceKind;
		size?: number;
		color?: string;
		title?: string;
	} = $props();
</script>

<!-- The glyph art is drawn in the upper part of a 100x100 box; this frame centers it. -->
<svg class="icon" viewBox="5 -3 90 90" width={size} height={size} role={title ? 'img' : undefined} aria-label={title} aria-hidden={title ? undefined : 'true'} style:color>
	{#if title}<title>{title}</title>{/if}
	<PieceGlyph {kind} />
</svg>

<style>
	.icon {
		display: block;
		flex: none;
	}
</style>
