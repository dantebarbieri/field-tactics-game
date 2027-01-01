<script lang="ts">
	import type { PieceKind } from '#lib/engine/types.ts';
	import { insigniaPath, starPoints } from '#lib/glyphs.ts';

	let { kind }: { kind: PieceKind } = $props();
	const insignia = $derived(insigniaPath(kind));
</script>

<!-- The counters and the score sheet share these silhouettes. Holes are transparent even on patterned grounds. -->
<g fill="currentColor" fill-rule="evenodd">
	{#if insignia}
		<path d={insignia} />
	{:else if kind === 'st_marshal'}
		<polygon points={starPoints(50, 35, 23, 11)} />
		{#each [false, true] as flip}
			<path transform={flip ? 'translate(100 0) scale(-1 1)' : undefined}
				d="M48 73Q29 74 22 60L32 62Q15 57 13 41L23 48Q11 34 21 16Q31 27 26 40L32 34Q30 52 38 56L38 48Q49 58 48 73Z" />
		{/each}
	{:else if kind === 'st_miner'}
		<path d="M13 34Q31 6 62 18L68 11 78 20 72 27Q86 41 82 66L65 42 60 38 30 73Q24 79 16 70Q13 66 18 61L50 30Q35 24 13 34Z" />
	{:else if kind === 'st_scout'}
		<path d="M12 45L23 19H41L44 32H56L59 19H77L88 45Q94 68 72 70Q53 71 54 49H46Q47 71 28 70Q6 68 12 45Z
			M20 52a9 9 0 1 0 18 0 9 9 0 1 0 -18 0M62 52a9 9 0 1 0 18 0 9 9 0 1 0 -18 0" />
	{:else if kind === 'st_bomb'}
		<path d="M51 20L56 12 73 22 68 31A29 29 0 1 1 51 20ZM22 47H31Q31 37 42 35V26Q24 28 22 47Z" />
		<path d="M79 4L82 12 90 15 82 18 79 26 76 18 68 15 76 12Z" />
	{:else if kind === 'airplane'}
		<path d="M43 30C43 0 57 0 57 30L88 46V56L57 48 55 62 67 69V76L50 72 33 76V69L45 62 43 48 12 56V46Z" />
	{:else if kind === 'tank'}
		<path d="M12 41L23 32 28 21H37V15H50V21H57L62 27H87V36H62L76 41 81 45H12Z" />
		<path d="M23 50H73a10 10 0 0 1 0 20H23a10 10 0 0 1 0 -20Z
			M19 60a5 5 0 1 0 10 0 5 5 0 1 0 -10 0M35 60a5 5 0 1 0 10 0 5 5 0 1 0 -10 0
			M51 60a5 5 0 1 0 10 0 5 5 0 1 0 -10 0M67 60a5 5 0 1 0 10 0 5 5 0 1 0 -10 0" />
	{:else if kind === 'cavalry'}
		<!-- A knight in profile, with the mane cut into the back of the neck. -->
		<path d="M21 74Q20 57 34 49Q45 43 43 35L31 46Q25 54 17 48L11 41 34 15 33 7 46 15Q69 12 83 35L73 34 86 54 76 52 82 74Z
			M38 25a4 4 0 1 0 8 0 4 4 0 1 0 -8 0M53 24Q70 42 49 61Q79 47 53 24Z" />
	{:else if kind === 'engineer'}
		<path d="M66 10L56 21 60 32 71 36 82 25Q86 49 62 48L40 70A14 14 0 1 1 24 49L44 29Q45 8 66 10Z
			M22 62a6 6 0 1 0 12 0 6 6 0 1 0 -12 0" />
	{:else if kind === 'spy' || kind === 'st_spy'}
		<path d="M27 30L33 12 50 16 67 12 73 30ZM11 35H89L76 44H24Z
			M29 48H71L67 56 84 52 68 73H32L16 52 33 56Z
			M35 52L48 55Q40 65 35 52ZM65 52L52 55Q60 65 65 52Z" />
	{:else if kind === 'mine'}
		<path d="M28 42a22 22 0 1 0 44 0 22 22 0 1 0 -44 0M41 42a9 9 0 1 0 18 0 9 9 0 1 0 -18 0" />
		{#each [0, 45, 90, 135, 180, 225, 270, 315] as angle}
			<path d="M44 7H56L54 23H46Z" transform={`rotate(${angle} 50 42)`} />
		{/each}
	{:else if kind === 'flag' || kind === 'st_flag'}
		<path d="M22 10H31V66H44L49 75H10L15 66H22Z" />
		<path class="cloth" d="M36 14Q49 7 61 14T88 14L80 31 88 47Q74 54 61 47T36 47Z" />
	{/if}
</g>

<style>
	:global(.token) .cloth {
		transform-box: fill-box;
		transform-origin: 0 50%;
		animation: wave 1.5s ease-in-out infinite alternate;
	}
	@keyframes wave {
		to { transform: scaleX(0.86) skewY(6deg); }
	}
	@media (prefers-reduced-motion: reduce) {
		:global(.token) .cloth { animation: none; }
	}
	:global([data-motion='reduce']) .cloth { animation: none; }
</style>
