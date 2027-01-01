<script lang="ts">
	// The classic Stratego board: ten by ten, with two two-by-two lakes in the middle. The
	// lakes are the animated water; the ground is a plain checker so the insignia stay legible.
	import type { Player } from '#lib/engine/types.ts';
	import { geometryFor, MARGIN } from '#lib/geometry.ts';
	import { type BoardStyle, noise, paletteFor } from '#lib/palettes.ts';

	let {
		style,
		palette,
		perspective = 'south'
	}: {
		style: BoardStyle;
		palette?: string;
		perspective?: Player;
	} = $props();

	const geometry = geometryFor('stratego');
	const cells = geometry.allCells();
	const uid = $props.id();
	const pal = $derived(paletteFor(style, palette));
	const pixel = $derived(style === '8bit');
	const snap = (n: number, step: number) => Math.round(n / step) * step;

	/** A sine path that repeats every `period`, so sliding it by one period loops seamlessly. */
	function wave(x0: number, width: number, y: number, amplitude: number, period: number): string {
		let d = `M ${x0 - 2 * period} ${y} q ${period / 4} ${-amplitude} ${period / 2} 0`;
		for (let x = x0 - 2 * period + period / 2; x < x0 + width + 2 * period; x += period / 2) {
			d += ` t ${period / 2} 0`;
		}
		return d;
	}

	const tufts = $derived(
		style === 'minimal'
			? []
			: cells.flatMap((cell) => {
					const rect = geometry.cellRect(cell, perspective);
					return Array.from({ length: noise(cell.row, cell.col, 9) > 0.55 ? 2 : 1 }, (_, i) => {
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

	const W = geometry.width;
	const H = geometry.height;
</script>

<defs>
	<linearGradient id={`${uid}-water`} x1="0" y1="0" x2="0" y2="1">
		<stop offset="0" stop-color={pal.water} />
		<stop offset="1" stop-color={pal.waterDeep} />
	</linearGradient>
	{#each geometry.lakes as lake, i (i)}
		<clipPath id={`${uid}-lake-${i}`}>
			<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} rx={style === 'minimal' ? 0 : style === '2d' ? 22 : 0} />
		</clipPath>
	{/each}
</defs>

<rect x={-MARGIN} y={-MARGIN} width={W + 2 * MARGIN} height={H + 2 * MARGIN} fill={pal.frame} rx={style === '2d' ? 18 : 0} />
{#if style === '2d'}
	<rect x="-2" y="-2" width={W + 4} height={H + 4} fill="none" stroke="#e3b970" stroke-width="3" rx="4" />
{/if}

{#each cells as cell (`${cell.row},${cell.col}`)}
	{@const rect = geometry.cellRect(cell, perspective)}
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
{/each}

{#if style === '2d'}
	{#each tufts as t (t.key)}
		<g transform={`translate(${t.x} ${t.y})`} pointer-events="none">
			<g class="blade" style={`--d: ${t.delay}s`}>
				<path d="M0 0 l-4 -8 M0 0 l1 -11 M0 0 l5 -7" stroke={pal.grass} stroke-width="2.2" fill="none" stroke-linecap="round" />
			</g>
		</g>
	{/each}
{:else if style === '8bit'}
	{#each tufts as t (t.key)}
		<g transform={`translate(${t.x} ${t.y})`} pointer-events="none" shape-rendering="crispEdges">
			<rect x="0" y="0" width="4" height="4" fill={pal.grass} />
			<rect x="-4" y="-4" width="4" height="4" fill={pal.grass} />
			<rect x="4" y="-4" width="4" height="4" fill={pal.grass} />
			<rect class="tip" x="0" y="-8" width="4" height="4" fill={pal.grass} style={`--d: ${t.delay}s`} />
		</g>
	{/each}
{/if}

<!-- Lakes: the one ambient animation, a slow drift of ripples. -->
{#each geometry.lakes as lake, i (i)}
	<g clip-path={`url(#${uid}-lake-${i})`} shape-rendering={pixel ? 'crispEdges' : 'auto'}>
		{#if style === 'minimal'}
			<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} fill={pal.water} />
			<g class="flow" style="--p: 70px; --t: 11s">
				<path d={wave(lake.x, lake.width, lake.y + 55, 5, 70)} fill="none" stroke={pal.waterLight} stroke-opacity="0.45" stroke-width="2" />
			</g>
			<g class="flow" style="--p: 50px; --t: 7s">
				<path d={wave(lake.x, lake.width, lake.y + 105, 5, 50)} fill="none" stroke={pal.waterLight} stroke-opacity="0.6" stroke-width="2" />
			</g>
			<g class="flow" style="--p: 40px; --t: 5s">
				<path d={wave(lake.x, lake.width, lake.y + 155, 4, 40)} fill="none" stroke={pal.waterLight} stroke-opacity="0.4" stroke-width="2" />
			</g>
		{:else if style === '2d'}
			<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} fill={`url(#${uid}-water)`} />
			<g class="flow" style="--p: 66px; --t: 9s">
				<path d={wave(lake.x, lake.width, lake.y + 50, 5, 66)} fill="none" stroke={pal.waterLight} stroke-opacity="0.5" stroke-width="3" stroke-linecap="round" />
			</g>
			<g class="flow" style="--p: 48px; --t: 6s">
				<path d={wave(lake.x, lake.width, lake.y + 100, 5, 48)} fill="none" stroke={pal.waterLight} stroke-opacity="0.7" stroke-width="3" stroke-linecap="round" />
			</g>
			<g class="flow" style="--p: 38px; --t: 4s">
				<path d={wave(lake.x, lake.width, lake.y + 150, 4, 38)} fill="none" stroke={pal.waterLight} stroke-opacity="0.5" stroke-width="3" stroke-linecap="round" />
			</g>
			{#each [[34, 38], [66, 28], [164, 156], [137, 177]] as [x, y], index}
				<g transform={`translate(${lake.x + x} ${lake.y + y}) rotate(${index * 80})`}>
					<path d="M0 0L17 -7A18 17 0 1 0 17 6Z" fill="#5ca559" stroke="#307753" stroke-width="3" />
					{#if index === 1 || index === 2}
						<path d="M0 1Q-20 -2 -15 -11L-6 -8Q0 -26 6 -8L15 -11Q20 -2 0 1" fill="#fff4e6" stroke="#ee91a0" stroke-width="2" />
						<circle cy="-4" r="4" fill="#ffc768" />
					{/if}
				</g>
			{/each}
		{:else}
			<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} fill={pal.water} />
			<g class="flow-pixel" style="--p: 64px; --s: 8; --t: 3.4s">
				{#each Array.from({ length: 6 }, (_, k) => lake.x + k * 64 - 64) as x}
					<rect x={x} y={lake.y + 44} width="24" height="4" fill={pal.waterLight} />
					<rect x={x + 32} y={lake.y + 92} width="16" height="4" fill={pal.waterDeep} />
					<rect x={x + 8} y={lake.y + 140} width="24" height="4" fill={pal.waterLight} />
				{/each}
			</g>
			<g class="flow-pixel" style="--p: 48px; --s: 6; --t: 2.2s">
				{#each Array.from({ length: 8 }, (_, k) => lake.x + k * 48 - 48) as x}
					<rect x={x + 16} y={lake.y + 68} width="16" height="4" fill={pal.waterLight} />
					<rect x={x} y={lake.y + 116} width="16" height="4" fill={pal.waterDeep} />
					<rect x={x + 24} y={lake.y + 164} width="16" height="4" fill={pal.waterLight} />
				{/each}
			</g>
		{/if}
	</g>
	<!-- The shore -->
	{#if style === 'minimal'}
		<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} fill="none" stroke={pal.waterDeep} stroke-width="5" />
	{:else if style === '2d'}
		<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} rx="22" fill="none" stroke={pal.deckDark} stroke-width="6" />
		<rect x={lake.x + 3} y={lake.y + 3} width={lake.width - 6} height={lake.height - 6} rx="19" fill="none" stroke="#fff" stroke-opacity="0.35" stroke-width="2" />
	{:else}
		<rect x={lake.x} y={lake.y} width={lake.width} height={lake.height} fill="none" stroke={pal.deckDark} stroke-width="8" shape-rendering="crispEdges" />
		<rect x={lake.x + 4} y={lake.y + 4} width={lake.width - 8} height={lake.height - 8} fill="none" stroke={pal.waterDeep} stroke-width="4" shape-rendering="crispEdges" />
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
		.blade,
		.tip {
			animation: none;
		}
	}

	:global([data-motion='reduce']) .flow,
	:global([data-motion='reduce']) .flow-pixel,
	:global([data-motion='reduce']) .blade,
	:global([data-motion='reduce']) .tip {
		animation: none;
	}
</style>
