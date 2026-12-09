<script lang="ts">
	import type { PieceKind, Player } from '$lib/engine/types';
	import {
		allCells,
		BOARD_HEIGHT,
		BOARD_WIDTH,
		BRIDGE_COLS,
		bridgeRect,
		cellCenter,
		cellName,
		cellRect,
		CELL,
		isHq,
		MARGIN,
		RIVER,
		ROWS
	} from '$lib/geometry';
	import { pieceName } from '$lib/pieces';
	import type { PreviewPiece } from '$lib/preview';
	import { PIXEL, TEAM } from '$lib/themes';
	import PieceToken from './PieceToken.svelte';

	type Style = 'minimal' | '2d' | '8bit';

	let {
		style,
		perspective = 'south',
		pieces,
		revealed = false,
		seals = {},
		lastMove = null,
		snap = false,
		armedSeal = null,
		onplaceseal
	}: {
		style: Style;
		perspective?: Player;
		pieces: (PreviewPiece & { fading?: boolean; raised?: boolean })[];
		/** Show every piece's identity, as at the end of a game. */
		revealed?: boolean;
		/** The viewer's private guesses, by piece id. */
		seals?: Record<number, PieceKind>;
		lastMove?: { from: { row: number; col: number }; to: { row: number; col: number } } | null;
		/** Jump pieces to their cells without animating. */
		snap?: boolean;
		armedSeal?: PieceKind | null;
		onplaceseal?: (pieceId: number, kind?: PieceKind) => void;
	} = $props();

	const cells = allCells();
	const riverY = (ROWS / 2) * CELL;
	const colors = $derived(
		style === 'minimal'
			? { bg: '#16211b', a: '#2a3a32', b: '#2f4238', line: '#1a2620', camp: '#3b5446', campLine: '#8fd0a8' }
			: style === '2d'
				? { bg: '#3d5a3a', a: '#62a85e', b: '#6bb066', line: '#4d8a49', camp: '#caa86a', campLine: '#8a6a35' }
				: { bg: PIXEL.cut, a: PIXEL.grassA, b: PIXEL.grassB, line: '#257179', camp: PIXEL.camp, campLine: '#a77b3f' }
	);

	function wave(y: number, amplitude: number, period: number): string {
		let d = `M ${-2 * period} ${y} q ${period / 4} ${-amplitude} ${period / 2} 0`;
		for (let x = -2 * period + period / 2; x < BOARD_WIDTH + 2 * period; x += period / 2) {
			d += ` t ${period / 2} 0`;
		}
		return d;
	}

	// Pieces are drawn in id order, with the moving piece last so it slides over the one it takes.
	const ordered = $derived([...pieces].sort((a, b) => Number(a.raised ?? false) - Number(b.raised ?? false) || a.id - b.id));
	function label(piece: PreviewPiece, shown: boolean): string {
		const side = piece.owner === perspective ? 'Your' : 'Enemy';
		return `${side} ${shown ? pieceName(piece.kind) : 'hidden piece'} on ${cellName(piece.pos)}`;
	}

	function place(piece: PreviewPiece, kind?: PieceKind) {
		onplaceseal?.(piece.id, kind);
	}

	function drop(event: DragEvent, piece: PreviewPiece) {
		event.preventDefault();
		const kind = event.dataTransfer?.getData('text/plain') as PieceKind | undefined;
		place(piece, kind || undefined);
	}

	function pennantX(rect: { x: number; width: number }) {
		return [rect.x + 22, rect.x + rect.width - 22];
	}
</script>

<svg
	class={`board s-${style}`}
	class:snap
	class:armed={armedSeal !== null}
	viewBox={`${-MARGIN} ${-MARGIN} ${BOARD_WIDTH + 2 * MARGIN} ${BOARD_HEIGHT + 2 * MARGIN}`}
	role="group"
	aria-label="Field Tactics board"
>
	<defs>
		<linearGradient id="water-2d" x1="0" y1="0" x2="0" y2="1">
			<stop offset="0" stop-color="#6cc2ee" />
			<stop offset="1" stop-color="#3b8fcb" />
		</linearGradient>
		<pattern id="tufts-2d" width="50" height="50" patternUnits="userSpaceOnUse">
			<path d="M8 20 l2 -7 l2 7 M14 22 l2 -6 l2 6 M34 44 l2 -7 l2 7 M40 46 l2 -6 l2 6" stroke="#3f8a3d" stroke-opacity="0.55" stroke-width="2" fill="none" stroke-linecap="round" />
		</pattern>
		<pattern id="tufts-8bit" width="40" height="40" patternUnits="userSpaceOnUse">
			<rect x="6" y="8" width="4" height="4" fill="#2fa75b" />
			<rect x="10" y="12" width="4" height="4" fill="#2fa75b" />
			<rect x="26" y="28" width="4" height="4" fill="#2fa75b" />
			<rect x="30" y="32" width="4" height="4" fill="#2fa75b" />
		</pattern>
		<clipPath id="river-clip">
			<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} />
		</clipPath>
		<marker id="move-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse">
			<path d="M0 0 L10 5 L0 10 Z" fill={PIXEL.accent} />
		</marker>
	</defs>

	<rect x={-MARGIN} y={-MARGIN} width={BOARD_WIDTH + 2 * MARGIN} height={BOARD_HEIGHT + 2 * MARGIN} fill={colors.bg} rx={style === '2d' ? 18 : 0} />
	{#if style === '2d'}
		<rect x="-5" y="-5" width={BOARD_WIDTH + 10} height={BOARD_HEIGHT + 10} fill="none" stroke="#7a5230" stroke-width="10" rx="12" />
	{/if}

	<!-- Ground -->
	{#each cells as cell (`${cell.row},${cell.col}`)}
		{@const rect = cellRect(cell, perspective)}
		<rect
			x={rect.x}
			y={rect.y}
			width={rect.width}
			height={rect.height}
			fill={isHq(cell) ? colors.camp : (cell.row + cell.col) % 2 ? colors.b : colors.a}
			stroke={isHq(cell) ? colors.campLine : colors.line}
			stroke-width={isHq(cell) ? 3 : 1}
			stroke-dasharray={isHq(cell) && style !== '8bit' ? '10 6' : undefined}
			shape-rendering={style === '8bit' ? 'crispEdges' : 'auto'}
		/>
	{/each}
	{#if style === '2d'}
		<rect x="0" y="0" width={BOARD_WIDTH} height={riverY} fill="url(#tufts-2d)" pointer-events="none" />
		<rect x="0" y={riverY + RIVER} width={BOARD_WIDTH} height={riverY} fill="url(#tufts-2d)" pointer-events="none" />
	{:else if style === '8bit'}
		<rect x="0" y="0" width={BOARD_WIDTH} height={riverY} fill="url(#tufts-8bit)" pointer-events="none" />
		<rect x="0" y={riverY + RIVER} width={BOARD_WIDTH} height={riverY} fill="url(#tufts-8bit)" pointer-events="none" />
	{/if}

	<!-- Headquarters: a camp with a pennant on each side -->
	{#each [0, ROWS - 1] as row}
		{@const rect = cellRect({ row, col: 2 }, perspective)}
		{@const owner = row === 0 ? 'north' : 'south'}
		{#each pennantX(rect) as x}
			<g class="pennant" transform={`translate(${x} ${rect.y + 18})`}>
				<line x1="0" y1="0" x2="0" y2="66" stroke={style === 'minimal' ? '#cfe3d6' : '#f1ead6'} stroke-width={style === '8bit' ? 4 : 3} />
				<path class="pennant-cloth" d="M0 2 L30 13 L0 25 Z" fill={TEAM[owner].main} stroke={TEAM[owner].dark} stroke-width="2" />
			</g>
		{/each}
		<text x={rect.x + rect.width / 2} y={rect.y + rect.height - 5} class="hq-label" fill={style === 'minimal' ? '#8fd0a8' : '#5a4220'}>HEADQUARTERS</text>
	{/each}

	<!-- River and bridges -->
	{#if style === 'minimal'}
		<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill="#2d4a5e" />
		<g clip-path="url(#river-clip)">
			<g class="flow" style="--p: 60px">
				<path d={wave(riverY + 13, 5, 60)} fill="none" stroke="#6fa3c0" stroke-opacity="0.7" stroke-width="2" />
				<path d={wave(riverY + 28, 5, 60)} fill="none" stroke="#6fa3c0" stroke-opacity="0.45" stroke-width="2" />
			</g>
		</g>
		{#each BRIDGE_COLS as col}
			{@const b = bridgeRect(col)}
			<rect x={b.x} y={b.y} width={b.width} height={b.height} fill="#d9d2bd" stroke="#8a826c" stroke-width="2" />
			<line x1={b.x + 8} y1={b.y + 3} x2={b.x + 8} y2={b.y + b.height - 3} stroke="#8a826c" stroke-width="2" />
			<line x1={b.x + b.width - 8} y1={b.y + 3} x2={b.x + b.width - 8} y2={b.y + b.height - 3} stroke="#8a826c" stroke-width="2" />
		{/each}
	{:else if style === '2d'}
		<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill="url(#water-2d)" />
		<g clip-path="url(#river-clip)">
			<g class="flow" style="--p: 54px">
				<path d={wave(riverY + 11, 4, 54)} fill="none" stroke="#fff" stroke-opacity="0.6" stroke-width="2.5" stroke-linecap="round" />
			</g>
			<g class="flow fast" style="--p: 40px">
				<path d={wave(riverY + 27, 4, 40)} fill="none" stroke="#fff" stroke-opacity="0.45" stroke-width="2.5" stroke-linecap="round" />
			</g>
		</g>
		<rect x="0" y={riverY} width={BOARD_WIDTH} height="4" fill="#2f78aa" fill-opacity="0.6" />
		<rect x="0" y={riverY + RIVER - 4} width={BOARD_WIDTH} height="4" fill="#2f78aa" fill-opacity="0.6" />
		{#each BRIDGE_COLS as col}
			{@const b = bridgeRect(col)}
			<rect x={b.x - 2} y={b.y - 4} width={b.width + 4} height={b.height + 8} rx="4" fill="#5a3a20" />
			<rect x={b.x + 2} y={b.y} width={b.width - 4} height={b.height} fill="#b07a45" />
			{#each [0, 1, 2, 3, 4, 5] as plank}
				<line x1={b.x + 2} y1={b.y + 3 + plank * 8.4} x2={b.x + b.width - 2} y2={b.y + 3 + plank * 8.4} stroke="#6f4a28" stroke-width="2" />
			{/each}
			<rect x={b.x - 2} y={b.y - 4} width="7" height={b.height + 8} rx="2" fill="#7a5230" />
			<rect x={b.x + b.width - 5} y={b.y - 4} width="7" height={b.height + 8} rx="2" fill="#7a5230" />
		{/each}
	{:else}
		<g shape-rendering="crispEdges">
			<rect x="0" y={riverY} width={BOARD_WIDTH} height={RIVER} fill={PIXEL.water} />
			<rect x="0" y={riverY} width={BOARD_WIDTH} height="8" fill={PIXEL.waterDeep} />
			<rect x="0" y={riverY + RIVER - 8} width={BOARD_WIDTH} height="8" fill={PIXEL.waterDeep} />
			<g clip-path="url(#river-clip)">
				<g class="flow-pixel">
					{#each Array.from({ length: 14 }, (_, i) => i * 60 - 60) as x}
						<rect x={x} y={riverY + 12} width="24" height="4" fill={PIXEL.foam} />
						<rect x={x + 30} y={riverY + 26} width="20" height="4" fill={PIXEL.foam} />
					{/each}
				</g>
			</g>
			{#each BRIDGE_COLS as col}
				{@const b = bridgeRect(col)}
				<rect x={b.x} y={b.y - 2} width={b.width} height={b.height + 4} fill={PIXEL.woodDark} />
				<rect x={b.x + 4} y={b.y} width={b.width - 8} height={b.height} fill={PIXEL.wood} />
				{#each [0, 1, 2, 3, 4, 5] as plank}
					<rect x={b.x + 4} y={b.y + 4 + plank * 8} width={b.width - 8} height="3" fill={PIXEL.woodDark} />
				{/each}
			{/each}
		</g>
	{/if}

	<!-- Last move -->
	{#if lastMove}
		{@const from = cellRect(lastMove.from, perspective)}
		{@const to = cellRect(lastMove.to, perspective)}
		{@const a = cellCenter(lastMove.from, perspective)}
		{@const z = cellCenter(lastMove.to, perspective)}
		<rect x={from.x + 3} y={from.y + 3} width={from.width - 6} height={from.height - 6} fill="none" stroke={PIXEL.accent} stroke-width="4" stroke-dasharray="8 6" rx="8" class="mark" />
		<rect x={to.x + 3} y={to.y + 3} width={to.width - 6} height={to.height - 6} fill={PIXEL.accent} fill-opacity="0.16" stroke={PIXEL.accent} stroke-width="4" rx="8" class="mark" />
		<line x1={a.x} y1={a.y} x2={z.x} y2={z.y + (a.y < z.y ? -34 : 34)} stroke={PIXEL.accent} stroke-width="5" stroke-opacity="0.9" marker-end="url(#move-arrow)" class="mark" />
	{/if}

	<!-- Pieces -->
	{#each ordered as piece (piece.id)}
		{@const c = cellCenter(piece.pos, perspective)}
		{@const shown = revealed || piece.owner === perspective}
		{@const sealable = !shown}
		<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
		<g
			class="piece"
			class:fading={piece.fading}
			class:sealable
			style={`transform: translate(${c.x - 50}px, ${c.y - 50}px)`}
			role={sealable ? 'button' : 'img'}
			tabindex={sealable ? 0 : undefined}
			aria-label={label(piece, shown)}
			onclick={sealable ? () => place(piece) : undefined}
			onkeydown={sealable
				? (event) => {
						if (event.key === 'Enter' || event.key === ' ') {
							event.preventDefault();
							place(piece);
						}
					}
				: undefined}
			ondragover={sealable ? (event) => event.preventDefault() : undefined}
			ondrop={sealable ? (event) => drop(event, piece) : undefined}
		>
			<PieceToken
				kind={shown ? piece.kind : null}
				owner={piece.owner}
				{style}
				seal={shown ? null : (seals[piece.id] ?? null)}
			/>
		</g>
	{/each}
</svg>

<style>
	.board {
		display: block;
		width: 100%;
		height: auto;
		user-select: none;
	}

	.piece {
		transition:
			transform 0.6s cubic-bezier(0.4, 0, 0.2, 1),
			opacity 0.2s;
	}

	.piece.fading {
		opacity: 0;
		transition:
			transform 0.6s cubic-bezier(0.4, 0, 0.2, 1),
			opacity 0.2s 0.5s;
	}

	.snap .piece,
	.snap .piece.fading {
		transition: none;
	}

	.sealable {
		cursor: pointer;
	}

	.sealable:focus-visible {
		outline: none;
	}

	.sealable:focus-visible :global(.token),
	.armed .sealable:hover :global(.token) {
		filter: drop-shadow(0 0 4px #ffcd75) drop-shadow(0 0 2px #ffcd75);
	}

	.hq-label {
		text-anchor: middle;
		font: 700 10px system-ui, sans-serif;
		letter-spacing: 0.18em;
		pointer-events: none;
	}

	.flow {
		animation: flow 7s linear infinite;
	}
	.flow.fast {
		animation-duration: 3.4s;
		animation-direction: reverse;
	}
	.s-minimal .flow {
		animation-duration: 10s;
	}

	.flow-pixel {
		animation: flow-pixel 2.4s steps(6) infinite;
	}

	@keyframes flow {
		to {
			transform: translateX(var(--p));
		}
	}

	@keyframes flow-pixel {
		to {
			transform: translateX(60px);
		}
	}

	.pennant-cloth {
		transform-box: fill-box;
		transform-origin: 0 50%;
		animation: wave 1.5s ease-in-out infinite alternate;
	}

	.s-8bit .pennant-cloth {
		animation-timing-function: steps(2);
	}

	@keyframes wave {
		from {
			transform: scaleX(1) skewY(-8deg);
		}
		to {
			transform: scaleX(0.8) skewY(8deg);
		}
	}

	.mark {
		pointer-events: none;
	}

	@media (prefers-reduced-motion: reduce) {
		.piece,
		.piece.fading {
			transition: none;
		}
		.flow,
		.flow-pixel,
		.pennant-cloth {
			animation: none;
		}
	}

	:global([data-motion='reduce']) .piece,
	:global([data-motion='reduce']) .piece.fading {
		transition: none;
	}

	:global([data-motion='reduce']) .flow,
	:global([data-motion='reduce']) .flow-pixel,
	:global([data-motion='reduce']) .pennant-cloth {
		animation: none;
	}
</style>
