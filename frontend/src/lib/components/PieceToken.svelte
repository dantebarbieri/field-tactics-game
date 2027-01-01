<script lang="ts">
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { isInsignia } from '#lib/glyphs.ts';
	import { DEFAULT_CHOICES, PIXEL, TEAM } from '#lib/themes.ts';
	import { PIXEL_FILL, QUESTION_W, SPRITE_W, questionRuns, spriteRuns } from '#lib/sprites.ts';
	import ClipartGlyph from './ClipartGlyph.svelte';
	import PieceGlyph from './PieceGlyph.svelte';

	type Style = 'minimal' | '2d' | '8bit';

	let {
		kind,
		owner,
		style,
		variant,
		stamped = false,
		selected = false
	}: {
		/** `null` for a piece whose identity the viewer cannot see. */
		kind: PieceKind | null;
		owner: Player;
		style: Style;
		/** How the piece is drawn within its style; see `PIECE_VARIANTS`. */
		variant?: string;
		/** Draw the piece as one of the viewer's private stamps: the same art in gold, inside a dashed ring. */
		stamped?: boolean;
		selected?: boolean;
	} = $props();

	const CREAM = '#fff4d6';
	const DARK_TILE = '#142432';
	const px = 5;
	const GLYPH_MID = 42;

	const team = $derived(TEAM[owner]);
	const design = $derived(variant ?? DEFAULT_CHOICES[style].piece);
	const bare = $derived(style === '8bit' && design === 'bare');
	const runs = $derived(kind ? spriteRuns(kind) : questionRuns());
	const isRank = $derived(kind !== null && isInsignia(kind));
	const outline = [[-px, 0], [px, 0], [0, -px], [0, px]];
	const spriteW = $derived(kind ? SPRITE_W : QUESTION_W);
	const spriteX = $derived(Math.round((100 - spriteW * px) / 2));
	const spriteY = $derived(bare ? 14 : 22);

	/** The glyph art sits in the upper part of a 100x100 box; this centers it on the token. */
	const centered = (scale: number) => `translate(50 50) scale(${scale}) translate(-50 -${GLYPH_MID})`;
</script>

{#snippet cover(ink: string)}
	<path d="M50 18L76 27V45Q76 67 50 81Q24 67 24 45V27Z" stroke={ink} stroke-width="3" stroke-opacity="0.55" fill={team.dark} fill-opacity="0.5" />
	<path d="M40 41C40 27 62 28 60 41Q60 46 54 49Q50 51 50 55M50 64V65" stroke={ink} fill="none" stroke-width="7" stroke-linecap="round" />
{/snippet}

<g class="token" class:selected class:stamped filter={stamped ? 'url(#stamp-tint)' : undefined}>
	{#if style === 'minimal'}
		{@const ink = design === 'outline' ? team.light : '#fff'}
		{@const radius = design === 'disc' ? 43 : 17}
		<rect x="8" y="10" width="84" height="84" rx={radius} fill={team.dark} />
		<rect x="8" y="6" width="84" height="84" rx={radius} fill={design === 'outline' ? DARK_TILE : team.main} stroke={design === 'outline' ? team.light : team.dark} stroke-width={design === 'outline' ? 4 : 2} />
		{#if design === 'disc'}
			<circle cx="50" cy="48" r="36.5" fill="none" stroke={ink} stroke-opacity="0.45" stroke-width="2" />
		{/if}
		{#if kind}
			<g transform="translate(0 -2) {centered(design === 'disc' ? 0.85 : 0.96)}" style:color={ink}><PieceGlyph {kind} /></g>
		{:else}
			<g transform="translate(0 -2)">{@render cover(ink)}</g>
		{/if}
	{:else if style === '2d'}
		{@const badge = design === 'badge'}
		{@const radius = badge ? 44 : 21}
		<rect x="8" y="11" width="87" height="87" rx={radius} fill="#142128" fill-opacity="0.4" />
		<rect x="6" y="6" width="88" height="88" rx={radius} fill={team.dark} stroke={badge ? '#32202b' : '#fffdf4'} stroke-width="4" />
		<rect x="7" y="5" width="86" height="84" rx={radius} fill="url(#grad-{owner})" stroke={team.dark} stroke-width="2.5" />
		<rect x="13" y="11" width="74" height="72" rx={radius - 6} fill={kind && !isRank ? 'url(#ivory)' : team.dark} stroke={badge ? '#ffdb82' : CREAM} stroke-width={badge ? 3 : 2} />
		{#if kind}
			<g transform="translate(0 -3) {centered(badge ? 0.81 : 0.9)}"><ClipartGlyph {kind} {owner} /></g>
		{:else}
			<rect x="14" y="12" width="72" height="70" rx={radius - 7} fill="url(#stripes-{owner})" />
			<g transform="translate(0 -3)">{@render cover(CREAM)}</g>
		{/if}
		<path d={badge ? 'M24 21Q32 11 49 9' : 'M32 9H64'} stroke="#fff" stroke-width="3" stroke-linecap="round" opacity="0.55" />
	{:else if bare}
		<g shape-rendering="crispEdges">
			{#if isRank || !kind}
				<!-- A hanging standard gives even one stripe a solid field of team color. -->
				<path d="M10 10H15V5H85V10H90V20H85V70H65V65H35V70H15V20H10Z" fill={PIXEL.cut} />
				<path d="M20 15H80V65H70V60H30V65H20Z" fill={team.pixel} />
				<path d="M15 10H85V15H15Z" fill={team.light} />
				<path d="M15 10H25V15H15ZM75 10H85V15H75Z" fill={PIXEL.accent} />
			{:else if stamped}
				<rect x="5" y="5" width="90" height="90" fill="#fcf4d0" />
			{/if}
			<g transform={isRank || !kind ? `translate(50 39) scale(0.8) translate(${-spriteW * px / 2} -27.5)` : `translate(${spriteX} ${spriteY})`}>
				{#each isRank || !kind ? [] : outline as [dx, dy]}
					{#each runs as run}
						<rect x={run.x * px + dx} y={run.y * px + dy} width={run.width * px} height={px} fill={PIXEL.cut} />
					{/each}
				{/each}
				{#each runs as run}
					<rect
						class={run.kind === 'cloth' ? 'pixel-cloth' : undefined}
						x={run.x * px}
						y={run.y * px}
						width={run.width * px}
						height={px}
						fill={PIXEL_FILL[run.kind]}
					/>
				{/each}
			</g>
			<path d="M10 79H20V74H80V79H90V89H80V94H20V89H10Z" fill={PIXEL.cut} />
			<path d="M15 80H85V85H75V90H25V85H15Z" fill={team.pixel} />
			<path d="M25 77H75V82H25Z" fill={team.light} />
			<path d="M25 77H40V82H25Z" fill="#fff" />
		</g>
	{:else}
		<g shape-rendering="crispEdges">
			<rect x="10" y="5" width="80" height="90" fill={PIXEL.cut} />
			<rect x="5" y="10" width="90" height="80" fill={PIXEL.cut} />
			<rect x="15" y="10" width="70" height="80" fill={team.pixel} />
			<rect x="10" y="15" width="80" height="70" fill={team.pixel} />
			<rect x="15" y="10" width="70" height="5" fill="#fff" fill-opacity="0.25" />
			<rect x="10" y="15" width="5" height="70" fill="#fff" fill-opacity="0.12" />
			<rect x="15" y="85" width="70" height="5" fill="#000" fill-opacity="0.28" />
			<rect x="85" y="15" width="5" height="70" fill="#000" fill-opacity="0.18" />
			<g transform={`translate(${spriteX} ${spriteY})`}>
				{#each runs as run}
					<rect
						class={run.kind === 'cloth' ? 'pixel-cloth' : undefined}
						x={run.x * px}
						y={run.y * px}
						width={run.width * px}
						height={px}
						fill={PIXEL_FILL[run.kind]}
					/>
				{/each}
			</g>
		</g>
	{/if}

	{#if stamped}
		{#if style === '8bit'}
			<rect x="1.5" y="1.5" width="97" height="97" fill="none" stroke="#fff" stroke-width="3" stroke-dasharray="9 6" />
		{:else if design === 'disc' || design === 'badge'}
			<circle cx="50" cy="50" r="48" fill="none" stroke="#fff" stroke-width="3" stroke-dasharray="9 6" />
		{:else}
			<rect x="2" y="2" width="96" height="96" rx="20" fill="none" stroke="#fff" stroke-width="3" stroke-dasharray="9 6" />
		{/if}
	{/if}
	{#if selected}
		<rect x="2" y="2" width="96" height="96" rx={style === '8bit' ? 0 : 20} fill="none" stroke={PIXEL.accent} stroke-width="5" />
	{/if}
</g>

<style>
	.pixel-cloth {
		animation: pixel-wave 0.9s steps(1) infinite;
	}

	@keyframes pixel-wave {
		50% {
			transform: translateY(5px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.pixel-cloth {
			animation: none;
		}
	}

	:global([data-motion='reduce']) .pixel-cloth {
		animation: none;
	}
</style>
