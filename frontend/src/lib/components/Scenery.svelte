<script lang="ts">
	// The Field Tactics board: merged base camps, a river and two bridges. Stratego has its own
	// scenery (`StrategoScenery`), so everything here reads the Field Tactics geometry.
	import type { Player } from '#lib/engine/types.ts';
	import { CELL, geometryFor, MARGIN } from '#lib/geometry.ts';
	import { type BoardStyle, noise, paletteFor } from '#lib/palettes.ts';

	let {
		style,
		palette,
		perspective = 'south'
	}: {
		style: BoardStyle;
		/** A `BOARD_PALETTES` id for this style. */
		palette?: string;
		perspective?: Player;
	} = $props();

	const geometry = geometryFor('field_tactics');
	const { isHq, bridgeRect, cellRect } = geometry;
	const BOARD_WIDTH = geometry.width;
	const BOARD_HEIGHT = geometry.height;
	const BRIDGE_COLS = geometry.bridgeCols;
	const RIVER = geometry.river;
	const ROWS = geometry.rows;
	const uid = $props.id();
	const cells = geometry.allCells();
	const riverY = (ROWS / 2) * CELL;
	const pal = $derived(paletteFor(style, palette));
	const pixel = $derived(style === '8bit');

	/** A sine path that repeats every `period`, so sliding it by one period loops seamlessly. */
	function wave(y: number, amplitude: number, period: number): string {
		let d = `M ${-2 * period} ${y} q ${period / 4} ${-amplitude} ${period / 2} 0`;
		for (let x = -2 * period + period / 2; x < BOARD_WIDTH + 2 * period; x += period / 2) {
			d += ` t ${period / 2} 0`;
		}
		return d;
	}

	const snap = (n: number, step: number) => Math.round(n / step) * step;

	// Grass and flowers, placed once from the cell so they never jump.
	const tufts = $derived(
		cells
			.filter((cell) => !isHq(cell))
			.flatMap((cell) => {
				const rect = cellRect(cell, perspective);
				const count = noise(cell.row, cell.col, 9) > 0.45 ? 2 : 1;
				return Array.from({ length: count }, (_, i) => {
					const x = rect.x + 8 + noise(cell.row, cell.col, 20 + i) * 84;
					const y = rect.y + 38 + noise(cell.row, cell.col, 40 + i) * 52;
					return {
						key: `${cell.row},${cell.col},${i}`,
						x: pixel ? snap(x, 4) : x,
						y: pixel ? snap(y, 4) : y,
						delay: -noise(cell.row, cell.col, 60 + i) * 6
					};
				});
			})
	);

	const FLOWERS = ['#ffffff', '#ffe066', '#ff9ecb', '#ffffff', '#c4a3ff'];
	const flowers = $derived(
		cells
			.filter((cell) => !isHq(cell) && noise(cell.row, cell.col, 5) > 0.72)
			.map((cell) => {
				const rect = cellRect(cell, perspective);
				return {
					key: `${cell.row},${cell.col}`,
					x: rect.x + 12 + noise(cell.row, cell.col, 70) * 76,
					y: rect.y + 14 + noise(cell.row, cell.col, 71) * 70,
					color: FLOWERS[Math.floor(noise(cell.row, cell.col, 72) * FLOWERS.length)]
				};
			})
	);

	const pebbles = $derived(
		[0, ROWS - 1].flatMap((row) => {
			const rect = cellRect({ row, col: 2 }, perspective);
			return Array.from({ length: 9 }, (_, i) => ({
				key: `${row},${i}`,
				x: rect.x + 14 + noise(row, 2, 80 + i) * (rect.width - 28),
				y: rect.y + 12 + noise(row, 2, 90 + i) * (rect.height - 24),
				r: 1.6 + noise(row, 2, 100 + i) * 2
			}));
		})
	);

	const sparkles = [
		{ x: 70, y: 12, d: 0 },
		{ x: 190, y: 28, d: -1.1 },
		{ x: 300, y: 14, d: -2.2 },
		{ x: 410, y: 27, d: -0.6 },
		{ x: 520, y: 13, d: -1.7 },
		{ x: 580, y: 29, d: -2.6 }
	];

	const planks = [0, 1, 2, 3, 4, 5];
</script>

<defs>
	<linearGradient id={`${uid}-water`} x1="0" y1="0" x2="0" y2="1">
		<stop offset="0" stop-color={pal.water} />
		<stop offset="1" stop-color={pal.waterDeep} />
	</linearGradient>
	<linearGradient id={`${uid}-shimmer`} x1="0" y1="0" x2="1" y2="0">
		<stop offset="0" stop-color={pal.waterLight} stop-opacity="0" />
		<stop offset="0.5" stop-color={pal.waterLight} stop-opacity="0.32" />
		<stop offset="1" stop-color={pal.waterLight} stop-opacity="0" />
	</linearGradient>
	<radialGradient id={`${uid}-camp`} cx="0.5" cy="0.5" r="0.7">
		<stop offset="0" stop-color={pal.campGlow} />
		<stop offset="1" stop-color={pal.camp} />
	</radialGradient>
	<clipPath id={`${uid}-river`}>
		<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} />
	</clipPath>
</defs>

<rect
	x={-MARGIN}
	y={-MARGIN}
	width={BOARD_WIDTH + 2 * MARGIN}
	height={BOARD_HEIGHT + 2 * MARGIN}
	fill={pal.frame}
	rx={style === '2d' ? 18 : 0}
/>
{#if style === '2d'}
	<rect x="-2" y="-2" width={BOARD_WIDTH + 4} height={BOARD_HEIGHT + 4} fill="none" stroke="#e3b970" stroke-width="3" rx="4" />
{/if}

<!-- Ground. Each base camp is a single tile spanning two columns, with no seam. -->
{#each cells as cell (`${cell.row},${cell.col}`)}
	{@const rect = cellRect(cell, perspective)}
	{#if isHq(cell)}
		<g class="camp" shape-rendering={pixel ? 'crispEdges' : 'auto'}>
			{#if style === 'minimal'}
				<rect x={rect.x} y={rect.y} width={rect.width} height={rect.height} fill={pal.camp} />
				<rect x={rect.x + 7} y={rect.y + 7} width={rect.width - 14} height={rect.height - 14} rx="10" fill="none" stroke={pal.campEdge} stroke-opacity="0.6" stroke-width="2" />
			{:else if style === '2d'}
				<rect x={rect.x} y={rect.y} width={rect.width} height={rect.height} fill={`url(#${uid}-camp)`} />
				<rect x={rect.x + 6} y={rect.y + 6} width={rect.width - 12} height={rect.height - 12} rx="14" fill="none" stroke={pal.campEdge} stroke-opacity="0.75" stroke-width="3" />
				<rect x={rect.x + 6} y={rect.y + 6} width={rect.width - 12} height={rect.height - 12} rx="14" fill="none" stroke="#fff" stroke-opacity="0.35" stroke-width="1" transform="translate(1.5 1.5)" />
			{:else}
				<rect x={rect.x} y={rect.y} width={rect.width} height={rect.height} fill={pal.camp} />
				<rect x={rect.x} y={rect.y} width={rect.width} height="4" fill="#fff" fill-opacity="0.18" />
				<rect x={rect.x} y={rect.y + rect.height - 4} width={rect.width} height="4" fill="#000" fill-opacity="0.2" />
				<rect x={rect.x + 8} y={rect.y + 8} width={rect.width - 16} height={rect.height - 16} fill="none" stroke={pal.campEdge} stroke-width="4" />
			{/if}
			{#each [31, rect.width - 31] as x}
				<g transform={`translate(${rect.x + x} ${rect.y + 50})`} fill={pal.campEdge}>
					{#if style === 'minimal'}
						<path d="M0 -12L10 0 0 12 -10 0Z" fill="none" stroke={pal.campEdge} stroke-width="3" />
					{:else if pixel}
						<path d="M-12 12V-12H-6V-6H-3V-12H3V-6H6V-12H12V12H4V4H-4V12Z" />
					{:else}
						<path d="M-13 12V-14H-7V-7H-3V-14H3V-7H7V-14H13V12H5V7A5 5 0 0 0 -5 7V12Z" stroke={pal.campGlow} stroke-width="2" />
					{/if}
				</g>
			{/each}
		</g>
	{:else}
		<rect
			x={rect.x}
			y={rect.y}
			width={rect.width}
			height={rect.height}
			fill={(cell.row + cell.col) % 2 ? pal.b : pal.a}
			stroke={pal.line}
			stroke-width={pixel ? 2 : 1}
			shape-rendering={pixel ? 'crispEdges' : 'auto'}
		/>
		{#if pixel}
			<rect x={rect.x + 1} y={rect.y + 1} width={rect.width - 2} height="4" fill="#fff" fill-opacity="0.1" shape-rendering="crispEdges" />
			<rect x={rect.x + 1} y={rect.y + rect.height - 5} width={rect.width - 2} height="4" fill="#000" fill-opacity="0.09" shape-rendering="crispEdges" />
		{:else if style === '2d'}
			<path transform={`translate(${rect.x} ${rect.y})`} d="M1 99V1H99L93 6H6V93Z" fill="#fff9b9" opacity="0.25" />
		{/if}
	{/if}
{/each}

{#if style === '2d'}
	{#each pebbles as p (p.key)}
		<circle cx={p.x} cy={p.y} r={p.r} fill={pal.campEdge} fill-opacity="0.35" />
	{/each}
	{#each flowers as f (f.key)}
		<g transform={`translate(${f.x} ${f.y})`} pointer-events="none">
			{#each [0, 72, 144, 216, 288] as angle}
				<circle cx="0" cy="-3.2" r="2.4" fill={f.color} transform={`rotate(${angle})`} />
			{/each}
			<circle r="1.8" fill="#f59e0b" />
		</g>
	{/each}
	{#each tufts as t (t.key)}
		<g transform={`translate(${t.x} ${t.y})`} pointer-events="none">
			<g class="blade" style={`--d: ${t.delay}s`}>
				<path d="M0 0 l-4 -8 M0 0 l1 -11 M0 0 l5 -7" stroke={pal.grass} stroke-width="2.2" fill="none" stroke-linecap="round" />
			</g>
		</g>
	{/each}
{:else if style === '8bit'}
	{#each pebbles as p (p.key)}
		<rect x={snap(p.x, 4)} y={snap(p.y, 4)} width="4" height="4" fill={pal.campEdge} shape-rendering="crispEdges" />
	{/each}
	{#each tufts as t (t.key)}
		<g transform={`translate(${t.x} ${t.y})`} pointer-events="none" shape-rendering="crispEdges">
			<rect x="0" y="0" width="4" height="4" fill={pal.grass} />
			<rect x="-4" y="-4" width="4" height="4" fill={pal.grass} />
			<rect x="4" y="-4" width="4" height="4" fill={pal.grass} />
			<rect class="tip" x="0" y="-8" width="4" height="4" fill={pal.grass} style={`--d: ${t.delay}s`} />
		</g>
	{/each}
{/if}

<!-- River: the main ambient animation. Every layer flows the same way, at different speeds. -->
{#if style === 'minimal'}
	<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill={pal.water} />
	<rect x="0" y={riverY} width={BOARD_WIDTH} height="5" fill={pal.waterDeep} />
	<rect x="0" y={riverY + RIVER - 5} width={BOARD_WIDTH} height="5" fill={pal.waterDeep} />
	<g clip-path={`url(#${uid}-river)`}>
		<g class="flow" style="--p: 80px; --t: 13s">
			<path d={wave(riverY + 11, 4, 80)} fill="none" stroke={pal.waterLight} stroke-opacity="0.35" stroke-width="2" />
		</g>
		<g class="flow" style="--p: 60px; --t: 8.5s">
			<path d={wave(riverY + 21, 5, 60)} fill="none" stroke={pal.waterLight} stroke-opacity="0.6" stroke-width="2" />
		</g>
		<g class="flow" style="--p: 44px; --t: 5.5s">
			<path d={wave(riverY + 31, 4, 44)} fill="none" stroke={pal.waterLight} stroke-opacity="0.4" stroke-width="2" />
		</g>
		<rect class="shimmer" x="-180" y={riverY} width="180" height={RIVER} fill={`url(#${uid}-shimmer)`} />
	</g>
{:else if style === '2d'}
	<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill={`url(#${uid}-water)`} />
	<rect x="0" y={riverY} width={BOARD_WIDTH} height="5" fill={pal.waterDeep} fill-opacity="0.55" />
	<rect x="0" y={riverY + RIVER - 5} width={BOARD_WIDTH} height="5" fill={pal.waterDeep} fill-opacity="0.55" />
	<g clip-path={`url(#${uid}-river)`}>
		<g class="flow" style="--p: 72px; --t: 9s">
			<path d={wave(riverY + 11, 4, 72)} fill="none" stroke={pal.waterLight} stroke-opacity="0.45" stroke-width="3" stroke-linecap="round" />
		</g>
		<g class="flow" style="--p: 54px; --t: 6s">
			<path d={wave(riverY + 21, 5, 54)} fill="none" stroke={pal.waterLight} stroke-opacity="0.7" stroke-width="3" stroke-linecap="round" />
		</g>
		<g class="flow" style="--p: 40px; --t: 3.8s">
			<path d={wave(riverY + 31, 4, 40)} fill="none" stroke={pal.waterLight} stroke-opacity="0.5" stroke-width="3" stroke-linecap="round" />
		</g>
		<g class="flow" style="--p: 120px; --t: 4.4s">
			{#each Array.from({ length: 8 }, (_, i) => i * 120 - 120) as x}
				<line x1={x + 10} y1={riverY + 16} x2={x + 34} y2={riverY + 16} stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-opacity="0.85" />
				<line x1={x + 68} y1={riverY + 27} x2={x + 86} y2={riverY + 27} stroke="#fff" stroke-width="3" stroke-linecap="round" stroke-opacity="0.7" />
			{/each}
		</g>
		{#each sparkles as s}
			<path class="twinkle" style={`--d: ${s.d}s`} d={`M${s.x} ${riverY + s.y - 4} v8 M${s.x - 4} ${riverY + s.y} h8`} stroke="#fff" stroke-width="2" stroke-linecap="round" />
		{/each}
	</g>
{:else}
	<g shape-rendering="crispEdges">
		<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill={pal.water} />
		<rect x="0" y={riverY} width={BOARD_WIDTH} height="8" fill={pal.waterDeep} />
		<rect x="0" y={riverY + RIVER - 8} width={BOARD_WIDTH} height="8" fill={pal.waterDeep} />
		<g clip-path={`url(#${uid}-river)`}>
			<g class="flow-pixel" style="--p: 80px; --s: 10; --t: 5s">
				{#each Array.from({ length: 10 }, (_, i) => i * 80 - 80) as x}
					<rect x={x} y={riverY + 16} width="16" height="4" fill={pal.waterDeep} />
					<rect x={x + 40} y={riverY + 28} width="24" height="4" fill={pal.waterDeep} />
				{/each}
			</g>
			<g class="flow-pixel" style="--p: 64px; --s: 8; --t: 2.6s">
				{#each Array.from({ length: 11 }, (_, i) => i * 64 - 64) as x}
					<rect x={x} y={riverY + 12} width="24" height="4" fill={pal.waterLight} />
					<rect x={x + 8} y={riverY + 16} width="8" height="4" fill={pal.waterLight} fill-opacity="0.55" />
				{/each}
			</g>
			<g class="flow-pixel" style="--p: 48px; --s: 6; --t: 1.8s">
				{#each Array.from({ length: 14 }, (_, i) => i * 48 - 48) as x}
					<rect x={x + 16} y={riverY + 24} width="16" height="4" fill={pal.waterLight} />
				{/each}
			</g>
		</g>
	</g>
{/if}

<!-- Bridges: wide decks with a rail down each side -->
{#each BRIDGE_COLS as col}
	{@const b = bridgeRect(col)}
	{#if style === 'minimal'}
		<rect x={b.x} y={b.y} width={b.width} height={b.height} fill={pal.deck} stroke={pal.deckDark} stroke-width="2" />
		{#each planks as plank}
			<line x1={b.x + 12} y1={b.y + 8 + plank * 6.4} x2={b.x + b.width - 12} y2={b.y + 8 + plank * 6.4} stroke={pal.deckDark} stroke-opacity="0.25" stroke-width="1.5" />
		{/each}
		<line x1={b.x + 6} y1={b.y + 2} x2={b.x + 6} y2={b.y + b.height - 2} stroke={pal.deckDark} stroke-width="3" stroke-linecap="round" />
		<line x1={b.x + b.width - 6} y1={b.y + 2} x2={b.x + b.width - 6} y2={b.y + b.height - 2} stroke={pal.deckDark} stroke-width="3" stroke-linecap="round" />
		{#each [b.y + 5, b.y + b.height - 5] as y}
			<circle cx={b.x + 6} cy={y} r="4" fill={pal.deckLight} stroke={pal.deckDark} stroke-width="2" />
			<circle cx={b.x + b.width - 6} cy={y} r="4" fill={pal.deckLight} stroke={pal.deckDark} stroke-width="2" />
		{/each}
	{:else if style === '2d'}
		<rect x={b.x + 3} y={b.y + 7} width={b.width} height={b.height} rx="5" fill="#0b2a44" fill-opacity="0.28" />
		<rect x={b.x} y={b.y} width={b.width} height={b.height} rx="4" fill={pal.deckDark} />
		<rect x={b.x + 3} y={b.y + 3} width={b.width - 6} height={b.height - 6} fill={pal.deck} />
		{#each planks as plank}
			<line x1={b.x + 3} y1={b.y + 8 + plank * 6.4} x2={b.x + b.width - 3} y2={b.y + 8 + plank * 6.4} stroke={pal.deckDark} stroke-opacity="0.55" stroke-width="2" />
		{/each}
		<rect x={b.x + 3} y={b.y + 3} width={b.width - 6} height="6" fill={pal.deckLight} fill-opacity="0.35" />
		<rect x={b.x} y={b.y - 3} width="9" height={b.height + 6} rx="3" fill="#7a5230" stroke={pal.deckDark} stroke-width="1.5" />
		<rect x={b.x + b.width - 9} y={b.y - 3} width="9" height={b.height + 6} rx="3" fill="#7a5230" stroke={pal.deckDark} stroke-width="1.5" />
		<rect x={b.x + 1.5} y={b.y - 1} width="2.5" height={b.height + 2} rx="1.2" fill={pal.deckLight} fill-opacity="0.7" />
		<rect x={b.x + b.width - 7.5} y={b.y - 1} width="2.5" height={b.height + 2} rx="1.2" fill={pal.deckLight} fill-opacity="0.7" />
		{#each [b.y - 3, b.y + b.height / 3 - 2, b.y + (2 * b.height) / 3 - 2, b.y + b.height - 1] as y}
			<rect x={b.x - 2} y={y} width="13" height="6" rx="2.5" fill={pal.deckDark} />
			<rect x={b.x + b.width - 11} y={y} width="13" height="6" rx="2.5" fill={pal.deckDark} />
		{/each}
	{:else}
		<g shape-rendering="crispEdges">
			<rect x={b.x + 4} y={b.y + 8} width={b.width} height={b.height} fill="#000" fill-opacity="0.25" />
			<rect x={b.x} y={b.y - 4} width={b.width} height={b.height + 8} fill={pal.deckDark} />
			<rect x={b.x + 8} y={b.y} width={b.width - 16} height={b.height} fill={pal.deck} />
			{#each planks as plank}
				<rect x={b.x + 8} y={b.y + 6 + plank * 8} width={b.width - 16} height="2" fill={pal.deckDark} />
			{/each}
			<rect x={b.x} y={b.y - 4} width="8" height={b.height + 8} fill={pal.deckDark} />
			<rect x={b.x + b.width - 8} y={b.y - 4} width="8" height={b.height + 8} fill={pal.deckDark} />
			<rect x={b.x + 2} y={b.y - 4} width="4" height={b.height + 8} fill={pal.deckLight} />
			<rect x={b.x + b.width - 6} y={b.y - 4} width="4" height={b.height + 8} fill={pal.deckLight} />
			{#each [b.y - 4, b.y + 12, b.y + 28, b.y + b.height - 4] as y}
				<rect x={b.x - 4} y={y} width="16" height="8" fill={pal.deckDark} />
				<rect x={b.x + b.width - 12} y={y} width="16" height="8" fill={pal.deckDark} />
				<rect x={b.x - 2} y={y} width="6" height="4" fill={pal.deckLight} />
				<rect x={b.x + b.width - 4} y={y} width="6" height="4" fill={pal.deckLight} />
			{/each}
		</g>
	{/if}
{/each}

<style>
	.flow {
		animation: flow var(--t, 8s) linear infinite;
	}

	.flow-pixel {
		animation: flow var(--t, 3s) steps(var(--s, 8)) infinite;
	}

	@keyframes flow {
		to {
			transform: translateX(var(--p));
		}
	}

	.shimmer {
		transform: translateX(360px);
		animation: shimmer 14s linear infinite;
	}

	@keyframes shimmer {
		from {
			transform: translateX(0);
		}
		to {
			transform: translateX(820px);
		}
	}

	.twinkle {
		animation: twinkle 3s ease-in-out var(--d, 0s) infinite;
	}

	@keyframes twinkle {
		0%,
		100% {
			opacity: 0.05;
		}
		50% {
			opacity: 0.95;
		}
	}

	/* Optional, very subtle: grass leans a few degrees; pixel grass flips its tip. */
	.blade {
		transform-box: fill-box;
		transform-origin: 50% 100%;
		animation: sway 6s ease-in-out var(--d, 0s) infinite alternate;
	}

	@keyframes sway {
		from {
			transform: rotate(-3deg);
		}
		to {
			transform: rotate(3deg);
		}
	}

	.tip {
		animation: flip 4s steps(1) var(--d, 0s) infinite;
	}

	@keyframes flip {
		50% {
			transform: translateX(4px);
		}
	}

	@media (prefers-reduced-motion: reduce) {
		.flow,
		.flow-pixel,
		.shimmer,
		.twinkle,
		.blade,
		.tip {
			animation: none;
		}
		.twinkle {
			opacity: 0.6;
		}
	}

	:global([data-motion='reduce']) .flow,
	:global([data-motion='reduce']) .flow-pixel,
	:global([data-motion='reduce']) .shimmer,
	:global([data-motion='reduce']) .twinkle,
	:global([data-motion='reduce']) .blade,
	:global([data-motion='reduce']) .tip {
		animation: none;
	}

	:global([data-motion='reduce']) .twinkle {
		opacity: 0.6;
	}
</style>
