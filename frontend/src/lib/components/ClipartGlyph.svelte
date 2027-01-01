<script lang="ts">
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { insigniaPath, starPoints } from '#lib/glyphs.ts';
	import { TEAM } from '#lib/themes.ts';

	let { kind, owner }: { kind: PieceKind; owner: Player } = $props();
	const team = $derived(TEAM[owner]);
	const insignia = $derived(insigniaPath(kind));
	const INK = '#252131';
</script>

<!-- Gilt rank pins and painted miniatures, centered at (50,42). -->
<g stroke={INK} stroke-width="3.5" stroke-linecap="round" stroke-linejoin="round">
	{#if insignia}
		<path d={insignia} transform="translate(0 2.5)" fill="#b16921" stroke-width="4" />
		<path d={insignia} fill="url(#gilt)" stroke="#fff3b0" stroke-width="1.3" />
	{:else if kind === 'st_marshal'}
		{#each [false, true] as flip}
			<g transform={flip ? 'translate(100 0) scale(-1 1)' : undefined}>
				<path d="M50 74Q14 66 19 27" stroke="#356043" stroke-width="5" fill="none" />
				{#each [[22, 31, 0], [23, 47, -32], [34, 63, -58]] as [x, y, angle]}
					<path transform={`translate(${x} ${y}) rotate(${angle})`} d="M0 6Q-12 -2 -4 -15Q6 -11 0 6Z" fill="#66ac5a" stroke-width="2" />
				{/each}
			</g>
		{/each}
		<polygon points={starPoints(50, 37, 26, 13)} fill="url(#gilt)" />
		<polygon points={starPoints(50, 37, 13)} fill="#fff6b2" stroke="none" />
	{:else if kind === 'st_miner'}
		<g transform="rotate(42 50 42)">
			<rect x="44" y="5" width="12" height="75" rx="4" fill="#be6c37" />
			<path d="M13 40Q17 9 50 11Q83 9 87 40L60 26H40Z" fill="#7894ad" />
			<path d="M21 28Q50 2 79 28" stroke="#fff" stroke-width="3" fill="none" />
			<rect x="41" y="10" width="18" height="19" rx="3" fill="url(#gilt)" />
		</g>
	{:else if kind === 'st_scout'}
		<path d="M30 33H70V49H30Z" fill="#435475" />
		{#each [29, 71] as x}
			<g transform={`translate(${x} 0)`}>
				<rect x="-10" y="12" width="20" height="19" rx="5" fill={INK} />
				<path d="M-18 49L-11 22H11L18 49Z" fill="#627c98" />
				<circle cy="51" r="18" fill="#405472" />
				<circle cy="51" r="11.5" fill="#48c7de" />
				<path d="M-6 50Q-6 45 0 45" fill="none" stroke="white" />
			</g>
		{/each}
	{:else if kind === 'st_bomb'}
		<path d="M53 31Q59 11 72 17" fill="none" stroke-width="7" />
		<circle cx="44" cy="46" r="28" fill="#414054" />
		<path d="M21 50Q54 71 68 34Q72 67 43 71Q26 70 21 50" fill={INK} stroke="none" />
		<path d="M26 44Q28 31 40 30" stroke="#cedce6" stroke-width="6" fill="none" />
		<polygon points={starPoints(76, 18, 13, 7)} fill="url(#gilt)" stroke="#b94220" />
	{:else if kind === 'airplane'}
		<path d="M42 28L10 43V54L43 48 45 60 34 67V75L50 72 66 75V67L55 60 57 48 90 54V43L58 28C57 1 43 1 42 28Z" fill="#e6f3f7" />
		<path d="M13 45L23 40V49L13 51ZM87 45L77 40V49L87 51ZM45 17Q50 5 55 17Z" fill={team.main} stroke="none" />
		<path d="M50 36V68M30 43L43 39M70 43L57 39" stroke="#85a1b7" />
		<ellipse cx="50" cy="29" rx="5.5" ry="9" fill="#41b7e4" />
	{:else if kind === 'tank'}
		<path d="M34 15H50V26H34Z" fill="#5f753c" />
		<path d="M50 24H89V34H50Z" fill="#6b8260" />
		<path d="M18 44L28 21H55L66 44Z" fill="#9aca5c" />
		<path d="M11 51L18 39H73L82 51V57H11Z" fill="#618a45" />
		<rect x="11" y="49" width="71" height="21" rx="10" fill="#3b424a" />
		{#each [23, 39, 55, 71] as x}
			<circle cx={x} cy="59" r="6.5" fill="#aec1ae" stroke-width="2.5" />
		{/each}
		<polygon points={starPoints(41, 30, 8)} fill="#fffbce" stroke="none" />
	{:else if kind === 'cavalry'}
		<path d="M26 72L49 14Q77 16 85 44L77 41 88 63 76 60 81 74Z" fill="#492e32" />
		<path d="M22 73Q23 56 38 47L42 36 28 49Q19 55 11 41L34 16 32 7 47 15Q73 14 70 71Z" fill="#c67840" />
		<path d="M49 29Q62 46 39 62L60 61Q68 44 49 29" fill="#834235" stroke="none" />
		<path d="M21 31L34 43M25 62L68 60 74 73H20Z" fill={team.main} />
		<circle cx="41" cy="26" r="3" fill={INK} stroke-width="1" />
		<circle cx="33" cy="42" r="5" fill="url(#gilt)" stroke-width="2" />
	{:else if kind === 'engineer'}
		<path d="M66 10L56 21 60 32 71 36 82 25Q86 49 62 48L40 70A14 14 0 1 1 24 49L44 29Q45 8 66 10Z" fill="#8daac1" />
		<path d="M26 52L47 31Q47 19 55 17M63 40L73 39" fill="none" stroke="#fff" />
		<circle cx="28" cy="62" r="6.5" fill="url(#ivory)" />
	{:else if kind === 'spy' || kind === 'st_spy'}
		<path d="M27 34L32 11 50 15 68 11 73 34Z" fill="#4c516b" />
		<path d="M29 22L50 25 71 22V36H29Z" fill={team.main} stroke-width="2" />
		<path d="M15 34H85L71 44 66 63H34L29 44Z" fill={INK} />
		<path d="M34 46L48 49Q41 59 34 46M66 46L52 49Q59 59 66 46" fill="#fff6bd" stroke="none" />
		<path d="M20 53L50 64 80 53 69 74H31Z" fill="#4c516b" />
		<path d="M50 64L40 73" />
	{:else if kind === 'mine'}
		{#each [0, 45, 90, 135, 180, 225, 270, 315] as angle}
			<path transform={`rotate(${angle} 50 42)`} d="M45 8H55L54 26H46Z" fill="#8694a1" />
		{/each}
		<circle cx="50" cy="42" r="24" fill="#49495b" />
		<path d="M33 39Q35 28 46 26" stroke="#b4c9d9" fill="none" />
		<circle cx="50" cy="42" r="9" fill="#fb513d" />
	{:else if kind === 'flag' || kind === 'st_flag'}
		<path d="M22 12H30V65H41L46 74H12L17 65H22Z" fill="url(#gilt)" />
		<circle cx="26" cy="11" r="5" fill="url(#gilt)" />
		<g class="cloth">
			<path d="M31 17Q46 9 60 17T88 17L80 34 88 51Q72 58 60 51T31 51Z" fill={team.main} />
			<path d="M60 22Q72 29 82 24L76 34 82 48Q72 52 60 46Z" fill={team.dark} stroke="none" />
			<polygon points={starPoints(46, 31, 11)} fill="#fff6ce" stroke="none" />
		</g>
	{/if}
</g>

<style>
	.cloth {
		transform-box: fill-box;
		transform-origin: 0 50%;
		animation: wave 1.6s ease-in-out infinite alternate;
	}
	@keyframes wave {
		to { transform: scaleX(0.86) skewY(5deg); }
	}
	@media (prefers-reduced-motion: reduce) {
		.cloth { animation: none; }
	}
	:global([data-motion='reduce']) .cloth { animation: none; }
</style>
