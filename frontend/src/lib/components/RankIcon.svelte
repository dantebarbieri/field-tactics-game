<script lang="ts">
	import type { PieceKind } from '#lib/engine/types.ts';
	import PieceGlyph from './PieceGlyph.svelte';

	let {
		kind,
		size = 28,
		color = 'currentColor',
		plate = 'transparent',
		title
	}: {
		kind: PieceKind;
		size?: number;
		color?: string;
		/** The colour the glyph's cut-outs (eyes, wheel hubs) show through to. */
		plate?: string;
		title?: string;
	} = $props();
</script>

<!-- The glyph art is drawn in the upper part of a 100x100 box; this frame centres it. -->
<svg class="icon" viewBox="0 -8 100 100" width={size} height={size} role={title ? 'img' : undefined} aria-label={title} aria-hidden={title ? undefined : 'true'} style={`color:${color};--plate:${plate}`}>
	<PieceGlyph {kind} />
</svg>

<style>
	.icon {
		display: block;
		flex: none;
	}
</style>
