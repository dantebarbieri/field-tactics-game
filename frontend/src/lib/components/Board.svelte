<script lang="ts">
	import type { PieceKind, Player } from '$lib/engine/types';
	import { BOARD_HEIGHT, BOARD_WIDTH, cellCenter, cellName, cellRect, MARGIN } from '$lib/geometry';
	import { pieceName } from '$lib/pieces';
	import type { PreviewPiece } from '$lib/preview';
	import { PIXEL } from '$lib/themes';
	import PieceToken from './PieceToken.svelte';
	import Scenery from './Scenery.svelte';

	type Style = 'minimal' | '2d' | '8bit';

	let {
		style,
		variant,
		palette,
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
		/** How pieces are drawn within the style; see `PIECE_VARIANTS`. */
		variant?: string;
		/** Board colours within the style; see `BOARD_PALETTES`. */
		palette?: string;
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
		<marker id="move-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse">
			<path d="M0 0 L10 5 L0 10 Z" fill={PIXEL.accent} />
		</marker>
	</defs>

	<Scenery {style} {palette} {perspective} />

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
				{variant}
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

	.mark {
		pointer-events: none;
	}

	@media (prefers-reduced-motion: reduce) {
		.piece,
		.piece.fading {
			transition: none;
		}
	}

	:global([data-motion='reduce']) .piece,
	:global([data-motion='reduce']) .piece.fading {
		transition: none;
	}
</style>
