<script lang="ts">
	import type { PieceKind, Player } from '$lib/engine/types';
	import { DEFAULT_CHOICES, PIXEL, TEAM } from '$lib/themes';
	import { PIXEL_FILL, QUESTION_W, SPRITE_W, questionRuns, spriteRuns, type PixelClass } from '$lib/sprites';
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

	const CREAM = '#fff6dc';
	const DARK_TILE = '#161d19';
	const RANKS = new Set<PieceKind>([
		'general',
		'lt_general',
		'major_general',
		'colonel',
		'lt_colonel',
		'major',
		'captain',
		'first_lieutenant',
		'second_lieutenant'
	]);
	const px = 5;
	const GLYPH_MID = 42;

	const team = $derived(TEAM[owner]);
	const design = $derived(variant ?? DEFAULT_CHOICES[style].piece);
	const bare = $derived(style === '8bit' && design === 'bare');
	const runs = $derived(kind ? spriteRuns(kind) : questionRuns());
	const isRank = $derived(kind !== null && RANKS.has(kind));
	// Rank insignia are thin strokes: a drop shadow keeps them legible where a full outline would clog them.
	const outline = $derived<[number, number][]>(isRank ? [[0, px]] : [[-px, 0], [px, 0], [0, -px], [0, px]]);
	const bareFill = (cls: PixelClass) => (isRank && cls === 'accent' ? team.pixel : PIXEL_FILL[cls]);
	const spriteW = $derived(kind ? SPRITE_W : QUESTION_W);
	const spriteX = $derived(Math.round((100 - spriteW * px) / 2));
	const spriteY = $derived(bare ? (kind ? 12 : 14) : kind ? 22 : 17);

	/** The glyph art sits in the upper part of a 100x100 box; this centres it on the token. */
	const centred = (scale: number) => `translate(50 50) scale(${scale}) translate(-50 -${GLYPH_MID})`;
</script>

<g class="token" class:selected class:stamped filter={stamped ? 'url(#stamp-tint)' : undefined}>
	{#if style === 'minimal' && design === 'disc'}
		<circle cx="50" cy="50" r="44" fill={team.main} stroke={team.dark} stroke-width="2.5" />
		{#if kind}
			<g transform={centred(1)} style={`color:#fff;--plate:${team.main}`}><PieceGlyph {kind} /></g>
		{:else}
			<circle cx="50" cy="50" r="44" fill="url(#stripes-{owner})" />
			<text x="50" y="64" class="label" fill="#fff" fill-opacity="0.9" font-size="44">?</text>
		{/if}
	{:else if style === 'minimal' && design === 'outline'}
		<rect x="7" y="7" width="86" height="86" rx="16" fill={DARK_TILE} stroke={team.main} stroke-width="3.5" />
		{#if kind}
			<g transform={centred(1.12)} style={`color:${team.light};--plate:${DARK_TILE}`}><PieceGlyph {kind} /></g>
		{:else}
			<rect x="15" y="15" width="70" height="70" rx="10" fill="none" stroke={team.main} stroke-width="2" stroke-dasharray="6 6" />
			<text x="50" y="64" class="label" fill={team.light} font-size="44">?</text>
		{/if}
	{:else if style === 'minimal'}
		<rect x="7" y="7" width="86" height="86" rx="16" fill={team.main} />
		{#if kind}
			<g transform={centred(1.12)} style={`color:#fff;--plate:${team.main}`}><PieceGlyph {kind} /></g>
		{:else}
			<rect x="7" y="7" width="86" height="86" rx="16" fill="url(#stripes-{owner})" />
			<text x="50" y="64" class="label" fill="#fff" fill-opacity="0.9" font-size="44">?</text>
		{/if}
		<rect x="7" y="7" width="86" height="86" rx="16" fill="none" stroke={team.dark} stroke-width="2" />
	{:else if style === '2d' && design === 'badge'}
		<circle cx="53" cy="55" r="43" fill="#000" fill-opacity="0.3" />
		<circle cx="50" cy="50" r="44" fill="url(#grad-{owner})" stroke={team.dark} stroke-width="3" />
		<circle cx="50" cy="50" r="36" fill={CREAM} stroke={team.dark} stroke-width="2.5" />
		{#if kind}
			<g transform={centred(0.8)} style={`--plate:${CREAM}`}><ClipartGlyph {kind} {owner} /></g>
		{:else}
			<circle cx="50" cy="50" r="36" fill="url(#stripes-{owner})" />
			<text x="50" y="66" class="label" fill={team.dark} font-size="46">?</text>
		{/if}
	{:else if style === '2d'}
		<rect x="10" y="11" width="86" height="86" rx="17" fill="#000" fill-opacity="0.3" />
		<rect x="6" y="6" width="88" height="88" rx="17" fill={kind ? CREAM : team.main} stroke="#fff" stroke-width="3" />
		<rect x="6" y="6" width="88" height="88" rx="17" fill="none" stroke={team.main} stroke-width="1.5" />
		{#if kind}
			<g transform={centred(1)} style={`--plate:${CREAM}`}><ClipartGlyph {kind} {owner} /></g>
		{:else}
			<rect x="6" y="6" width="88" height="88" rx="17" fill="url(#stripes-{owner})" />
			<rect x="13" y="13" width="74" height="74" rx="11" fill="none" stroke={CREAM} stroke-opacity="0.6" stroke-width="2" stroke-dasharray="7 5" />
			<text x="50" y="66" class="label" fill={CREAM} font-size="46">?</text>
		{/if}
	{:else if bare}
		<g shape-rendering="crispEdges">
			<g transform={`translate(${spriteX} ${spriteY})`}>
				{#each outline as [dx, dy]}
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
						fill={bareFill(run.kind)}
					/>
				{/each}
			</g>
			<rect x="15" y="74" width="70" height="18" fill={PIXEL.cut} />
			<rect x="10" y="79" width="80" height="8" fill={PIXEL.cut} />
			<rect x="15" y="77" width="70" height="12" fill={team.pixel} />
			<rect x="15" y="77" width="70" height="3" fill="#fff" fill-opacity="0.25" />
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
	.label {
		text-anchor: middle;
		font-family: system-ui, sans-serif;
		font-weight: 800;
		letter-spacing: 0.02em;
		pointer-events: none;
	}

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
