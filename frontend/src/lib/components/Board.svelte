<script lang="ts">
	import type { BoardMark, BoardPiece } from '#lib/boardTypes.ts';
	import { paintFor } from '#lib/colors.ts';
	import { colors } from '#lib/colors.svelte.ts';
	import type { PieceKind, Player, Pos, Variant } from '#lib/engine/types.ts';
	import { boardLabels, geometryFor, MARGIN, posKey } from '#lib/geometry.ts';
	import { pieceName } from '#lib/pieces.ts';
	import { PIXEL } from '#lib/themes.ts';
	import PieceToken from './PieceToken.svelte';
	import Scenery from './Scenery.svelte';
	import StrategoScenery from './StrategoScenery.svelte';

	type Style = 'minimal' | '2d' | '8bit';

	let {
		style,
		game = 'field_tactics',
		variant,
		palette,
		perspective = 'south',
		viewer: viewerProp,
		pieces,
		revealed = false,
		seals = {},
		hints = null,
		verdicts = null,
		lastMove = null,
		snap = false,
		armedSeal = null,
		onplaceseal,
		marks = [],
		oncell,
		ondropcell,
		onhover
	}: {
		style: Style;
		/** Which game's board to draw. */
		game?: Variant;
		/** How pieces are drawn within the style; see `PIECE_VARIANTS`. */
		variant?: string;
		/** Board colors within the style; see `BOARD_PALETTES`. */
		palette?: string;
		perspective?: Player;
		/**
		 * Whose army is "mine" for coloring: `null` for a spectator, who sees fixed
		 * army colors. Defaults to the player the board faces.
		 */
		viewer?: Player | null;
		pieces: BoardPiece[];
		/** Show every piece's identity, as at the end of a game. */
		revealed?: boolean;
		/** The viewer's private guesses, by piece id. */
		seals?: Record<number, PieceKind>;
		/** Beginner hints: what each hidden piece could still be, by piece id. */
		hints?: Record<number, readonly PieceKind[]> | null;
		/** Replay: how each stamp held up. A judged stamp is drawn even on a piece shown face-up. */
		verdicts?: Record<number, 'right' | 'possible' | 'ruled'> | null;
		lastMove?: { from: { row: number; col: number }; to: { row: number; col: number } } | null;
		/** Jump pieces to their cells without animating. */
		snap?: boolean;
		armedSeal?: PieceKind | null;
		/** Preview mode: hidden pieces take seals directly. Ignored when `oncell` is set. */
		onplaceseal?: (pieceId: number, kind?: PieceKind) => void;
		marks?: BoardMark[];
		/** Play mode: every cell reports taps, and the parent decides what a tap means. */
		oncell?: (pos: Pos) => void;
		/** Play mode: something (a seal or a piece from the pool) was dropped on a cell. */
		ondropcell?: (pos: Pos, data: string) => void;
		/** Play mode: the pointer is over a cell, or `null` when it leaves the board. */
		onhover?: (pos: Pos | null, event: PointerEvent) => void;
	} = $props();

	const interactive = $derived(oncell !== undefined);
	const viewer = $derived(viewerProp === undefined ? perspective : viewerProp);
	const geometry = $derived(geometryFor(game));
	const cells = $derived(geometry.allCells());
	const labels = $derived(boardLabels(geometry, perspective));
	const paint = (owner: Player) => paintFor(owner, viewer, colors.mode, game);

	// Pieces are drawn in id order, with the moving piece last so it slides over the one it takes.
	const ordered = $derived([...pieces].sort((a, b) => Number(a.raised ?? false) - Number(b.raised ?? false) || a.id - b.id));
	const cursor = $derived(marks.filter((mark) => mark.kind === 'cursor'));
	const lower = $derived(marks.filter((mark) => mark.kind !== 'cursor'));

	function label(piece: BoardPiece, shown: boolean): string {
		const side = piece.owner === perspective ? 'Your' : 'Enemy';
		const stamp = !shown && seals[piece.id] ? `, stamped as ${pieceName(seals[piece.id])} (your guess)` : '';
		const could = !shown && hints?.[piece.id] ? hintText(hints[piece.id]) : '';
		return `${side} ${shown && piece.kind ? pieceName(piece.kind) : 'hidden piece'} on ${geometry.cellName(piece.pos)}${stamp}${could}`;
	}

	function hintText(kinds: readonly PieceKind[]): string {
		if (kinds.length === 1) return `, must be a ${pieceName(kinds[0])}`;
		return `, could be ${kinds.map(pieceName).join(', ')}`;
	}

	function place(piece: BoardPiece, kind?: PieceKind) {
		onplaceseal?.(piece.id, kind);
	}

	function drop(event: DragEvent, piece: BoardPiece) {
		event.preventDefault();
		const kind = event.dataTransfer?.getData('text/plain') as PieceKind | undefined;
		place(piece, kind || undefined);
	}

	function dropOnCell(event: DragEvent, pos: Pos) {
		event.preventDefault();
		const data = event.dataTransfer?.getData('text/plain');
		if (data) ondropcell?.(pos, data);
	}
</script>

<svg
	class={`board s-${style}`}
	class:snap
	class:armed={armedSeal !== null}
	viewBox={`${-MARGIN} ${-MARGIN} ${geometry.width + 2 * MARGIN} ${geometry.height + 2 * MARGIN}`}
	role="group"
	aria-label={game === 'stratego' ? 'Classic Stratego board' : 'Field Tactics board'}
>
	<defs>
		<marker id="move-arrow" viewBox="0 0 10 10" refX="8" refY="5" markerWidth="5" markerHeight="5" orient="auto-start-reverse">
			<path d="M0 0 L10 5 L0 10 Z" fill={PIXEL.accent} />
		</marker>
	</defs>

	{#if game === 'stratego'}
		<StrategoScenery {style} {palette} {perspective} />
	{:else}
		<Scenery {style} {palette} {perspective} />
	{/if}

	<g aria-hidden="true" pointer-events="none" text-anchor="middle" dominant-baseline="central" font-weight="700" font-size="18"
		font-family={style === '8bit' ? 'monospace' : 'system-ui'} fill={style === 'minimal' && palette !== 'night' ? '#534e40' : '#fff1ce'}>
		{#each labels.files as file}
			<text x={file.x} y={-MARGIN / 2}>{file.text}</text>
			<text x={file.x} y={geometry.height + MARGIN / 2}>{file.text}</text>
		{/each}
		{#each labels.ranks as rank}
			<text x={-MARGIN / 2} y={rank.y}>{rank.text}</text>
			<text x={geometry.width + MARGIN / 2} y={rank.y}>{rank.text}</text>
		{/each}
	</g>

	<!-- Last move -->
	{#if lastMove}
		{@const from = geometry.cellRect(lastMove.from, perspective)}
		{@const to = geometry.cellRect(lastMove.to, perspective)}
		{@const a = geometry.cellCenter(lastMove.from, perspective)}
		{@const z = geometry.cellCenter(lastMove.to, perspective)}
		<rect x={from.x + 3} y={from.y + 3} width={from.width - 6} height={from.height - 6} fill="none" stroke={PIXEL.accent} stroke-width="4" stroke-dasharray="8 6" rx="8" class="mark" />
		<rect x={to.x + 3} y={to.y + 3} width={to.width - 6} height={to.height - 6} fill={PIXEL.accent} fill-opacity="0.16" stroke={PIXEL.accent} stroke-width="4" rx="8" class="mark" />
		<line x1={a.x} y1={a.y} x2={z.x} y2={z.y + (a.y < z.y ? -34 : 34)} stroke={PIXEL.accent} stroke-width="5" stroke-opacity="0.9" marker-end="url(#move-arrow)" class="mark" />
	{/if}

	<!-- Highlights: the chosen piece, where it may go, where it may strike, where a setup piece may land -->
	{#each lower as mark (`${mark.kind}-${posKey(mark.pos)}`)}
		{@const r = geometry.cellRect(mark.pos, perspective)}
		{@const mid = geometry.cellCenter(mark.pos, perspective)}
		{#if mark.kind === 'selected'}
			<rect x={r.x + 3} y={r.y + 3} width={r.width - 6} height={r.height - 6} fill={PIXEL.accent} fill-opacity="0.28" stroke={PIXEL.accent} stroke-width="5" rx="8" class="mark" />
		{:else if mark.kind === 'move'}
			<circle cx={mid.x} cy={mid.y} r="15" fill={PIXEL.accent} fill-opacity="0.95" stroke="#1a1c2c" stroke-width="3" class="mark" />
		{:else if mark.kind === 'attack'}
			<rect x={r.x + 4} y={r.y + 4} width={r.width - 8} height={r.height - 8} fill="#ff5d5d" fill-opacity="0.2" stroke="#ff5d5d" stroke-width="6" rx="8" class="mark" />
			<path d={`M${r.x + r.width - 30} ${r.y + 12} l16 16 m0 -16 l-16 16`} stroke="#ff5d5d" stroke-width="5" stroke-linecap="round" class="mark" />
		{:else if mark.kind === 'place'}
			<rect x={r.x + 5} y={r.y + 5} width={r.width - 10} height={r.height - 10} fill="#9be28f" fill-opacity="0.18" stroke="#9be28f" stroke-width="3" stroke-dasharray="9 7" rx="8" class="mark" />
		{/if}
	{/each}

	<!-- Pieces -->
	{#each ordered as piece (piece.id)}
		{@const c = geometry.cellCenter(piece.pos, perspective)}
		{@const shown = piece.kind !== null && (revealed || piece.owner === perspective)}
		{@const sealable = !shown && !interactive}
		<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
		<g
			class="piece"
			data-piece={piece.id}
			class:fading={piece.fading}
			class:sealable
			style={`transform: translate(${c.x - 50}px, ${c.y - 50}px)`}
			role={sealable ? 'button' : 'img'}
			tabindex={sealable ? 0 : undefined}
			aria-label={interactive ? undefined : label(piece, shown)}
			aria-hidden={interactive ? 'true' : undefined}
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
			{#if !interactive}<title>{label(piece, shown)}</title>{/if}
			<PieceToken
				kind={shown ? piece.kind : null}
				owner={paint(piece.owner)}
				{style}
				{variant}
			/>
			{#if seals[piece.id] && (!shown || verdicts?.[piece.id])}
				<!-- The viewer's private guess: the same art as a real piece, in gold, sitting on the still-hidden one. -->
				<g class="stamp" transform="translate(11 11) scale(0.78)">
					<PieceToken kind={seals[piece.id]} owner={paint(piece.owner)} {style} {variant} stamped />
				</g>
				{#if verdicts?.[piece.id]}
					{@const verdict = verdicts[piece.id]}
					<g class={`verdict ${verdict}`} aria-hidden="true">
						<circle cx="20" cy="20" r="15" />
						<text x="20" y="21" text-anchor="middle" dominant-baseline="central">{verdict === 'right' ? '✓' : verdict === 'ruled' ? '✗' : '?'}</text>
					</g>
				{/if}
			{:else if !shown && hints?.[piece.id]?.length === 1}
				<!-- Beginner hints: the only rank this piece can be, drawn faintly until it is shown. -->
				<g class="hinted" transform="translate(14 14) scale(0.72)">
					<PieceToken kind={hints[piece.id][0]} owner={paint(piece.owner)} {style} {variant} />
				</g>
			{/if}
			{#if hints?.[piece.id] && (!shown || piece.owner !== perspective)}
				{@const count = hints[piece.id].length}
				<g class="hint-count" class:sure={count === 1} aria-hidden="true">
					<circle cx="80" cy="80" r="15" />
					<text x="80" y="81" text-anchor="middle" dominant-baseline="central">{count}</text>
				</g>
			{/if}
		</g>
	{/each}

	{#each cursor as mark (posKey(mark.pos))}
		{@const r = geometry.cellRect(mark.pos, perspective)}
		<rect x={r.x + 1} y={r.y + 1} width={r.width - 2} height={r.height - 2} fill="none" stroke="#fff" stroke-width="5" rx="9" class="mark cursor" />
		<rect x={r.x + 1} y={r.y + 1} width={r.width - 2} height={r.height - 2} fill="none" stroke="#1a1c2c" stroke-width="2" rx="9" class="mark" />
	{/each}

	<!-- Every cell reports taps and drops; the board draws nothing here. -->
	{#if interactive}
		{#each cells as pos (posKey(pos))}
			{@const r = geometry.cellRect(pos, perspective)}
			<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
			<rect
				class="hit"
				data-cell={posKey(pos)}
				x={r.x}
				y={r.y}
				width={r.width}
				height={r.height}
				fill="transparent"
				onclick={() => oncell?.(pos)}
				onpointermove={(event) => onhover?.(pos, event)}
				onpointerleave={(event) => onhover?.(null, event)}
				ondragover={(event) => event.preventDefault()}
				ondrop={(event) => dropOnCell(event, pos)}
			/>
		{/each}
	{/if}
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

	.hinted {
		opacity: 0.45;
		pointer-events: none;
	}

	.hint-count {
		pointer-events: none;
	}

	.hint-count circle {
		fill: #1a1c2c;
		stroke: #9be28f;
		stroke-width: 3;
	}

	.hint-count text {
		fill: #e8f5e4;
		font: 700 17px system-ui, sans-serif;
	}

	.hint-count.sure circle {
		fill: #2f6b3a;
	}

	.verdict {
		pointer-events: none;
	}

	.verdict circle {
		stroke: #1a1c2c;
		stroke-width: 3;
	}

	.verdict text {
		fill: #fff;
		font: 800 18px system-ui, sans-serif;
	}

	.verdict.right circle {
		fill: #2f9e4f;
	}

	.verdict.possible circle {
		fill: #c98a1b;
	}

	.verdict.ruled circle {
		fill: #c8453c;
	}

	.hit {
		cursor: pointer;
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
