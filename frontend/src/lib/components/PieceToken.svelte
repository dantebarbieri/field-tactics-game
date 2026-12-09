<script lang="ts">
	import type { PieceKind, Player } from '$lib/engine/types';
	import { PIECES } from '$lib/pieces';
	import { PIXEL, TEAM } from '$lib/themes';
	import { questionRuns, spriteRuns, SPRITE_H, SPRITE_W, QUESTION_W } from '$lib/sprites';
	import PieceGlyph from './PieceGlyph.svelte';

	type Style = 'minimal' | '2d' | '8bit';

	let {
		kind,
		owner,
		style,
		seal = null,
		selected = false
	}: {
		/** `null` for a piece whose identity the viewer cannot see. */
		kind: PieceKind | null;
		owner: Player;
		style: Style;
		/** The viewer's own private guess, shown as a sticker. */
		seal?: PieceKind | null;
		selected?: boolean;
	} = $props();

	const team = $derived(TEAM[owner]);
	const runs = $derived(kind ? spriteRuns(kind) : questionRuns());
	const px = 5;
	const spriteW = $derived(kind ? SPRITE_W : QUESTION_W);
	const spriteX = $derived(Math.round((100 - spriteW * px) / 2));
	const spriteY = $derived(kind ? 12 : 17);
</script>

<g class="token" class:selected>
	{#if style === 'minimal'}
		<rect x="7" y="7" width="86" height="86" rx="16" fill={team.main} />
		{#if kind}
			<g style={`color:#fff;--plate:${team.main}`}><PieceGlyph {kind} /></g>
			<text x="50" y="86" class="label" fill="#fff" font-size="15">{PIECES[kind].short}</text>
		{:else}
			<rect x="7" y="7" width="86" height="86" rx="16" fill="url(#stripes-{owner})" />
			<text x="50" y="64" class="label" fill="#fff" fill-opacity="0.9" font-size="44">?</text>
		{/if}
		<rect x="7" y="7" width="86" height="86" rx="16" fill="none" stroke={team.dark} stroke-width="2" />
	{:else if style === '2d'}
		<rect x="10" y="12" width="86" height="86" rx="18" fill="#000" fill-opacity="0.32" />
		<rect x="6" y="6" width="88" height="88" rx="18" fill="url(#grad-{owner})" stroke={team.dark} stroke-width="3" />
		<rect x="10" y="10" width="80" height="80" rx="14" fill="none" stroke="#fff" stroke-opacity="0.28" stroke-width="2" />
		{#if kind}
			<g style={`color:#fff6dc;--plate:${team.dark}`}><PieceGlyph {kind} /></g>
			<text x="50" y="86" class="label" fill="#fff6dc" font-size="15">{PIECES[kind].short}</text>
		{:else}
			<rect x="14" y="14" width="72" height="72" rx="10" fill="url(#stripes-{owner})" />
			<text x="50" y="66" class="label" fill="#fff6dc" font-size="46">?</text>
		{/if}
	{:else}
		<g shape-rendering="crispEdges">
			<rect x="5" y="5" width="90" height="90" fill={PIXEL.cut} />
			<rect x="10" y="10" width="80" height="80" fill={team.pixel} />
			<rect x="10" y="10" width="80" height="5" fill="#fff" fill-opacity="0.22" />
			<g transform={`translate(${spriteX} ${spriteY})`}>
				{#each runs as run}
					<rect
						class={run.kind === 'cloth' ? 'pixel-cloth' : undefined}
						x={run.x * px}
						y={run.y * px}
						width={run.width * px}
						height={px}
						fill={run.kind === 'cut' ? PIXEL.cut : run.kind === 'accent' ? PIXEL.accent : PIXEL.ink}
					/>
				{/each}
			</g>
			{#if kind}
				<text x="50" y="86" class="pixel-label" fill={PIXEL.ink} font-size="14">{PIECES[kind].short}</text>
			{/if}
		</g>
	{/if}

	{#if seal}
		<g class="seal">
			<circle cx="82" cy="18" r="15" fill="#ffd84d" stroke="#2b2200" stroke-width="2.5" />
			<g transform="translate(58 -7) scale(0.48)" style="color:#2b2200;--plate:#ffd84d"><PieceGlyph kind={seal} /></g>
		</g>
	{/if}
	{#if selected}
		<rect x="2" y="2" width="96" height="96" rx="20" fill="none" stroke={PIXEL.accent} stroke-width="5" />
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

	.pixel-label {
		text-anchor: middle;
		font-family: ui-monospace, 'Courier New', monospace;
		font-weight: 800;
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
