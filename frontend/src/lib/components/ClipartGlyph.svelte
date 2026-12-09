<script lang="ts">
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { STAR_LAYOUT, STRIPES, starPoints, starRadius, stripeOffsets } from '#lib/glyphs.ts';
	import { TEAM } from '#lib/themes.ts';

	let { kind, owner }: { kind: PieceKind; owner: Player } = $props();

	const team = $derived(TEAM[owner]);
	const stars = $derived(STAR_LAYOUT[kind] ?? null);
	const stripes = $derived(STRIPES[kind] ?? null);

	const GOLD = '#ffc933';
	const GOLD_DARK = '#a8691a';
	const INK = '#2b2118';
</script>

<!-- Original full-colour clipart in a 100x100 box, with the picture in the upper 75%. -->
<g class="clip" stroke-linecap="round" stroke-linejoin="round">
	{#if stars}
		{@const radius = starRadius(stars.length)}
		{#each stars as [cx, cy]}
			<polygon points={starPoints(cx, cy + 1.5, radius + 2)} fill={GOLD_DARK} stroke={INK} stroke-width="3" />
			<polygon points={starPoints(cx, cy, radius + 1)} fill={GOLD} stroke={GOLD_DARK} stroke-width="1.5" />
			<polygon points={starPoints(cx - 1, cy - 1.5, radius / 2 + 0.5)} fill="#fff3b0" fill-opacity="0.8" />
		{/each}
	{:else if stripes && stripes.shape === 'bar'}
		{#each stripeOffsets(stripes.count, stripes.count === 1 ? 0 : 18) as y}
			<rect x="24" y={y - 6.5} width="52" height="13" rx="4" fill={GOLD} stroke={INK} stroke-width="3" />
			<rect x="28" y={y - 4} width="44" height="3" rx="1.5" fill="#fff3b0" />
		{/each}
	{:else if stripes}
		{#each stripeOffsets(stripes.count, 15, 40) as y}
			<polyline points={`26,${y - 7} 50,${y + 9} 74,${y - 7}`} fill="none" stroke={INK} stroke-width="14" />
			<polyline points={`26,${y - 7} 50,${y + 9} 74,${y - 7}`} fill="none" stroke={GOLD} stroke-width="8.5" />
			<polyline points={`28,${y - 8} 50,${y + 5} 72,${y - 8}`} fill="none" stroke="#fff3b0" stroke-width="2" />
		{/each}
	{:else if kind === 'st_marshal'}
		{#each [-1, 1] as side}
			<g transform={side === 1 ? 'translate(100 0) scale(-1 1)' : undefined}>
				<path d="M27 68 Q8 44 25 16" fill="none" stroke={INK} stroke-width="11" />
				<path d="M27 68 Q8 44 25 16" fill="none" stroke="#4f9d4b" stroke-width="6" />
				{#each [[19, 54], [16, 41], [21, 28]] as [lx, ly]}
					<ellipse cx={lx + 3} cy={ly} rx="7" ry="3.8" fill="#6cbf55" stroke={INK} stroke-width="2" transform={`rotate(-35 ${lx + 3} ${ly})`} />
				{/each}
			</g>
		{/each}
		<polygon points={starPoints(50, 40, 22)} fill={GOLD_DARK} stroke={INK} stroke-width="3" />
		<polygon points={starPoints(50, 38.5, 20.5)} fill={GOLD} stroke={GOLD_DARK} stroke-width="1.5" />
		<polygon points={starPoints(49, 37, 9)} fill="#fff3b0" fill-opacity="0.8" />
	{:else if kind === 'st_miner'}
		<g transform="rotate(32 50 40)">
			<rect x="45" y="12" width="10" height="62" rx="4" fill="#b9793d" stroke={INK} stroke-width="3" />
			<rect x="47.5" y="14" width="2.5" height="56" rx="1" fill="#e2a766" />
			<path d="M10 34 Q50 -2 90 34 L82 42 Q50 16 18 42 Z" fill="#aab6bf" stroke={INK} stroke-width="3" />
			<path d="M22 34 Q50 10 78 34" fill="none" stroke="#f6f9fb" stroke-width="2.2" />
			<rect x="43" y="14" width="14" height="9" rx="2" fill="#6e7a84" stroke={INK} stroke-width="2.4" />
		</g>
	{:else if kind === 'st_scout'}
		<rect x="14" y="20" width="28" height="46" rx="11" fill="#3b4652" stroke={INK} stroke-width="3" />
		<rect x="58" y="20" width="28" height="46" rx="11" fill="#3b4652" stroke={INK} stroke-width="3" />
		<rect x="36" y="33" width="28" height="14" rx="4" fill="#5b6877" stroke={INK} stroke-width="3" />
		<rect x="18" y="11" width="20" height="12" rx="4" fill="#2a323b" stroke={INK} stroke-width="2.6" />
		<rect x="62" y="11" width="20" height="12" rx="4" fill="#2a323b" stroke={INK} stroke-width="2.6" />
		<circle cx="28" cy="53" r="9" fill="#4a90c8" stroke={INK} stroke-width="2.6" />
		<circle cx="72" cy="53" r="9" fill="#4a90c8" stroke={INK} stroke-width="2.6" />
		<circle cx="25" cy="50" r="2.8" fill="#fff" fill-opacity="0.85" />
		<circle cx="69" cy="50" r="2.8" fill="#fff" fill-opacity="0.85" />
	{:else if kind === 'st_bomb'}
		<circle cx="46" cy="50" r="24" fill="#2f343c" stroke={INK} stroke-width="3" />
		<ellipse cx="38" cy="41" rx="8" ry="5" fill="#fff" fill-opacity="0.3" transform="rotate(-30 38 41)" />
		<rect x="53" y="22" width="12" height="9" rx="2" fill="#7a838c" stroke={INK} stroke-width="2.4" transform="rotate(35 59 26)" />
		<path d="M63 26 Q70 16 78 20" fill="none" stroke={INK} stroke-width="6" />
		<path d="M63 26 Q70 16 78 20" fill="none" stroke="#c89a5a" stroke-width="3" />
		<polygon points={starPoints(80, 16, 10)} fill="#ff8a1f" stroke={INK} stroke-width="2" />
		<polygon points={starPoints(80, 16, 5.5)} fill={GOLD} />
	{:else if kind === 'airplane'}
		<path
			d="M50 10 L56 29 L85 48 L85 56 L56 50 L54 62 L64 69 L64 74 L50 71 L36 74 L36 69 L46 62 L44 50 L15 56 L15 48 L44 29 Z"
			fill="#eef3f6"
			stroke={INK}
			stroke-width="3"
		/>
		<polygon points="15,48 24,42.9 24,53.3 15,56" fill={team.main} />
		<polygon points="85,48 76,42.9 76,53.3 85,56" fill={team.main} />
		<ellipse cx="50" cy="27" rx="4.2" ry="8" fill="#4a90c8" stroke={INK} stroke-width="2" />
		<line x1="50" y1="38" x2="50" y2="66" stroke="#b6c3cc" stroke-width="2.5" />
	{:else if kind === 'tank'}
		<rect x="34" y="32" width="32" height="15" rx="6" fill="#7f9c46" stroke={INK} stroke-width="3" />
		<rect x="62" y="36" width="30" height="6" rx="3" fill="#55662d" stroke={INK} stroke-width="2.5" />
		<rect x="18" y="44" width="64" height="12" rx="3" fill="#6f8a3c" stroke={INK} stroke-width="3" />
		<rect x="14" y="52" width="72" height="19" rx="9.5" fill="#3a3f44" stroke={INK} stroke-width="3" />
		{#each [25, 37.5, 50, 62.5, 75] as x}
			<circle cx={x} cy="61.5" r="5" fill="#9aa5ad" stroke={INK} stroke-width="1.8" />
		{/each}
		<polygon points={starPoints(50, 39.5, 6.5)} fill={team.main} stroke="#fff" stroke-width="1" />
	{:else if kind === 'cavalry'}
		<path d="M30 16 V46 a20 20 0 0 0 40 0 V16" fill="none" stroke={INK} stroke-width="17" />
		<path d="M30 16 V46 a20 20 0 0 0 40 0 V16" fill="none" stroke="#cdd6dc" stroke-width="11" />
		<path d="M26.5 18 V46" fill="none" stroke="#f6f9fb" stroke-width="2.5" />
		{#each [[30, 28], [70, 28], [32.5, 50], [67.5, 50], [43, 62], [57, 62]] as [cx, cy]}
			<circle {cx} {cy} r="2.4" fill={INK} />
		{/each}
	{:else if kind === 'engineer'}
		<!-- A spanner: ring end below left, open jaw above right. -->
		<g transform="rotate(-45 50 40)" fill="#cdd6dc" stroke={INK} stroke-width="3">
			<rect x="28" y="34.5" width="44" height="11" rx="3" />
			<circle cx="24" cy="40" r="14" />
			<circle cx="76" cy="40" r="14" />
			<circle cx="24" cy="40" r="5.6" fill="var(--plate, #fff6dc)" />
			<rect x="76" y="32.5" width="22" height="15" fill="var(--plate, #fff6dc)" stroke="none" />
			<path d="M77 32.5 H90 M77 47.5 H90" stroke={INK} stroke-width="3" fill="none" />
			<line x1="30" y1="37.5" x2="70" y2="37.5" stroke="#f6f9fb" stroke-width="2" />
		</g>
	{:else if kind === 'spy' || kind === 'st_spy'}
		<path d="M31 42 Q29 14 50 14 Q71 14 69 42 Z" fill="#3b424b" stroke={INK} stroke-width="3" />
		<rect x="31" y="31" width="38" height="8" fill={team.main} stroke={INK} stroke-width="2" />
		<rect x="38" y="44" width="24" height="20" rx="9" fill="#f2c9a0" stroke={INK} stroke-width="2.5" />
		<ellipse cx="50" cy="43.5" rx="31" ry="6.5" fill="#2a2f36" stroke={INK} stroke-width="3" />
		<ellipse cx="43.5" cy="54" rx="4.4" ry="3.8" fill="#fff" stroke={INK} stroke-width="1.5" />
		<ellipse cx="56.5" cy="54" rx="4.4" ry="3.8" fill="#fff" stroke={INK} stroke-width="1.5" />
		<circle cx="44.5" cy="54.5" r="1.9" fill={INK} />
		<circle cx="57.5" cy="54.5" r="1.9" fill={INK} />
		<path d="M24 76 L38 64 L50 72 L62 64 L76 76 Z" fill="#4a525c" stroke={INK} stroke-width="2.5" />
		<path d="M44 66 L50 72 L56 66 Z" fill="#fff" />
	{:else if kind === 'mine'}
		{#each [0, 45, 90, 135, 180, 225, 270, 315] as angle}
			<g transform={`rotate(${angle} 50 41)`}>
				<rect x="46.5" y="10" width="7" height="18" rx="2.5" fill="#7a838c" stroke={INK} stroke-width="2.2" />
				<circle cx="50" cy="11.5" r="3.4" fill={GOLD} stroke={INK} stroke-width="1.6" />
			</g>
		{/each}
		<circle cx="50" cy="41" r="19" fill="#2f343c" stroke={INK} stroke-width="3" />
		<ellipse cx="43" cy="33" rx="7" ry="4.5" fill="#fff" fill-opacity="0.28" transform="rotate(-30 43 33)" />
		<circle cx="50" cy="42" r="5" fill="#e8453c" stroke={INK} stroke-width="1.8" />
	{:else if kind === 'flag' || kind === 'st_flag'}
		<rect x="29" y="12" width="6" height="62" rx="2" fill="#e8e1cc" stroke={INK} stroke-width="2.5" />
		<circle cx="32" cy="11" r="4.6" fill={GOLD} stroke={INK} stroke-width="2" />
		<g class="cloth">
			<path d="M35 15 L82 27 L35 46 Z" fill={team.main} stroke={INK} stroke-width="2.8" />
			<polygon points={starPoints(52, 30, 6.5)} fill="#fff" />
		</g>
		<rect x="18" y="71" width="30" height="8" rx="3" fill="#8a4b2c" stroke={INK} stroke-width="2.5" />
	{/if}
</g>

<style>
	.cloth {
		transform-box: fill-box;
		transform-origin: 0 50%;
		animation: wave 1.6s ease-in-out infinite alternate;
	}

	@keyframes wave {
		from {
			transform: scaleX(1) skewY(-5deg);
		}
		to {
			transform: scaleX(0.86) skewY(5deg);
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
