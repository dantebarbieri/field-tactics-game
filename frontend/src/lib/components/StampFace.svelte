<script lang="ts">
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { stampArt } from '#lib/stampArt.svelte.ts';
	import PieceToken from './PieceToken.svelte';

	let {
		kind,
		owner,
		style,
		variant,
		model = null
	}: {
		kind: PieceKind;
		/** The army colour the stamped piece would be drawn in: the enemy's, as the viewer sees it. */
		owner: Player;
		/** The flat style to draw with. */
		style: 'minimal' | '2d' | '8bit';
		variant?: string;
		/** The 3D model set, when the 3D theme is active: the stamp is then a render of that model. */
		model?: string | null;
	} = $props();

	const picture = $derived(model ? stampArt.url(model, owner, kind) : null);

	$effect(() => {
		if (model) void stampArt.ensure(model, owner);
	});
</script>

<!-- The same art as a real piece of the active style or model set, in gold, so a stamp reads as a note and never as an identity. -->
{#if picture}
	<img src={picture} alt="" draggable="false" />
{:else}
	<svg viewBox="0 0 100 100" aria-hidden="true">
		<PieceToken {kind} {owner} {style} {variant} stamped />
	</svg>
{/if}

<style>
	svg,
	img {
		display: block;
		width: 100%;
		height: 100%;
		object-fit: contain;
		pointer-events: none;
	}
</style>
