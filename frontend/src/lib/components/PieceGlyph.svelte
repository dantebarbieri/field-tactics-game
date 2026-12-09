<script lang="ts">
	import type { PieceKind } from '#lib/engine/types.ts';
	import { STAR_LAYOUT, STRIPES, starPoints, starRadius, stripeOffsets } from '#lib/glyphs.ts';

	let { kind }: { kind: PieceKind } = $props();

	const stars = $derived(STAR_LAYOUT[kind] ?? null);
	const stripes = $derived(STRIPES[kind] ?? null);
</script>

<!-- Original insignia, drawn to fit a 100x100 token with the picture in the upper 70%. -->
<g class="glyph" fill="currentColor" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round">
	{#if stars}
		{#each stars as [cx, cy]}
			<polygon points={starPoints(cx, cy, starRadius(stars.length))} stroke-width="1" />
		{/each}
	{:else if stripes && stripes.shape === 'bar'}
		{#each stripeOffsets(stripes.count, stripes.count === 1 ? 0 : 17) as y}
			<rect x="26" y={y - 5} width="48" height="10" rx="3" stroke="none" />
		{/each}
	{:else if stripes}
		{#each stripeOffsets(stripes.count, 15, 40) as y}
			<polyline points={`27,${y - 7} 50,${y + 8} 73,${y - 7}`} fill="none" stroke-width="8" />
		{/each}
	{:else if kind === 'st_marshal'}
		<!-- A star held in a laurel wreath. -->
		<polygon points={starPoints(50, 38, 19)} stroke-width="1" />
		<path d="M27 66 Q10 44 26 18" fill="none" stroke-width="5" />
		<path d="M73 66 Q90 44 74 18" fill="none" stroke-width="5" />
		{#each [[19, 53], [17, 40], [21, 28]] as [lx, ly]}
			<ellipse cx={lx + 2} cy={ly} rx="5" ry="2.8" stroke="none" transform={`rotate(-35 ${lx + 2} ${ly})`} />
			<ellipse cx={100 - lx - 2} cy={ly} rx="5" ry="2.8" stroke="none" transform={`rotate(35 ${100 - lx - 2} ${ly})`} />
		{/each}
	{:else if kind === 'st_miner'}
		<!-- A pickaxe: curved steel head across the top of a slanted handle. -->
		<g transform="rotate(32 50 40)">
			<rect x="46" y="12" width="8" height="60" rx="3" stroke="none" />
			<path d="M13 32 Q50 2 87 32 L80 38 Q50 16 20 38 Z" stroke="none" />
		</g>
	{:else if kind === 'st_scout'}
		<!-- Binoculars. -->
		<rect x="16" y="22" width="24" height="42" rx="9" stroke="none" />
		<rect x="60" y="22" width="24" height="42" rx="9" stroke="none" />
		<rect x="37" y="34" width="26" height="12" rx="3" stroke="none" />
		<rect x="19" y="14" width="18" height="10" rx="3" stroke="none" />
		<rect x="63" y="14" width="18" height="10" rx="3" stroke="none" />
		<circle cx="28" cy="52" r="7" class="cut" stroke="none" />
		<circle cx="72" cy="52" r="7" class="cut" stroke="none" />
	{:else if kind === 'st_bomb'}
		<circle cx="46" cy="48" r="22" stroke="none" />
		<path d="M60 30 Q68 20 76 22" fill="none" stroke-width="5" />
		<polygon points={starPoints(79, 17, 9)} stroke-width="1" />
		<circle cx="38" cy="40" r="5" class="cut" stroke="none" />
	{:else if kind === 'airplane'}
		<path
			d="M50 12 L56 30 L84 48 L84 55 L56 49 L54 62 L63 68 L63 73 L50 70 L37 73 L37 68 L46 62 L44 49 L16 55 L16 48 L44 30 Z"
			stroke-width="1.5"
		/>
	{:else if kind === 'tank'}
		<rect x="16" y="50" width="68" height="14" rx="7" stroke="none" />
		<rect x="28" y="38" width="38" height="14" rx="4" stroke="none" />
		<rect x="62" y="41" width="26" height="5" rx="2" stroke="none" />
		<circle cx="26" cy="57" r="3" class="cut" stroke="none" />
		<circle cx="42" cy="57" r="3" class="cut" stroke="none" />
		<circle cx="58" cy="57" r="3" class="cut" stroke="none" />
		<circle cx="74" cy="57" r="3" class="cut" stroke="none" />
	{:else if kind === 'cavalry'}
		<path d="M30 16 V44 a20 20 0 0 0 40 0 V16" fill="none" stroke-width="10" />
		<circle cx="30" cy="30" r="2.6" class="cut" stroke="none" />
		<circle cx="70" cy="30" r="2.6" class="cut" stroke="none" />
		<circle cx="35" cy="50" r="2.6" class="cut" stroke="none" />
		<circle cx="65" cy="50" r="2.6" class="cut" stroke="none" />
	{:else if kind === 'engineer'}
		<!-- A spanner: ring end below left, open jaw above right. -->
		<g transform="rotate(-45 50 40)">
			<rect x="28" y="35.5" width="44" height="9" rx="2" stroke="none" />
			<circle cx="24" cy="40" r="13.5" stroke="none" />
			<circle cx="24" cy="40" r="5.5" class="cut" stroke="none" />
			<circle cx="76" cy="40" r="13.5" stroke="none" />
			<rect x="76" y="33" width="20" height="14" class="cut" stroke="none" />
		</g>
	{:else if kind === 'spy' || kind === 'st_spy'}
		<path d="M14 40 Q50 8 86 40 Q50 72 14 40 Z" fill="none" stroke-width="6" />
		<circle cx="50" cy="40" r="13" stroke="none" />
		<circle cx="45" cy="35" r="4" class="cut" stroke="none" />
	{:else if kind === 'mine'}
		<circle cx="50" cy="42" r="17" stroke="none" />
		{#each [0, 45, 90, 135, 180, 225, 270, 315] as angle}
			<line x1="50" y1="42" x2="50" y2="14" stroke-width="7" transform={`rotate(${angle} 50 42)`} />
		{/each}
		<circle cx="43" cy="36" r="4" class="cut" stroke="none" />
	{:else if kind === 'flag' || kind === 'st_flag'}
		<line x1="32" y1="12" x2="32" y2="72" stroke-width="7" />
		<path class="cloth" d="M32 14 L78 26 L32 42 Z" stroke-width="2" />
		<line x1="22" y1="72" x2="46" y2="72" stroke-width="6" />
	{/if}
</g>

<style>
	.glyph :global(.cut) {
		fill: var(--plate, #1d2b24);
	}

	.cloth {
		transform-box: fill-box;
		transform-origin: 0 50%;
		animation: wave 1.5s ease-in-out infinite alternate;
	}

	@keyframes wave {
		from {
			transform: scaleX(1) skewY(-7deg);
		}
		to {
			transform: scaleX(0.82) skewY(7deg);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.cloth {
			animation: none;
		}
	}

	:global([data-motion='reduce']) .cloth {
		animation: none;
	}
</style>
