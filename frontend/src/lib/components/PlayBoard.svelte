<script lang="ts">
	import type { BoardMark, BoardPiece } from '#lib/boardTypes.ts';
	import type { PieceKind, Player, Pos, Variant } from '#lib/engine/types.ts';
	import { geometryFor, type Direction } from '#lib/geometry.ts';
	import type { CellInfo } from '#lib/play/inspect.ts';
	import { style } from '#lib/style.svelte.ts';
	import { boardDirection } from '#lib/three/camera.ts';
	import Board from './Board.svelte';

	type Board3DComponent = typeof import('./Board3D.svelte').default;

	let {
		game = 'field_tactics',
		perspective,
		viewer,
		pieces,
		revealed = false,
		stamps,
		hints = null,
		verdicts = null,
		marks,
		lastMove = null,
		snap = false,
		inspect,
		cursor = $bindable(null),
		oncell,
		ondropcell,
		onhover,
		onescape,
		ondelete,
		help
	}: {
		/** Which game's board to draw. Classic Stratego has no 3D board. */
		game?: Variant;
		perspective: Player;
		viewer: Player | null;
		pieces: BoardPiece[];
		revealed?: boolean;
		stamps: Record<number, PieceKind>;
		/** Beginner hints by piece id; drawn on the flat board only. */
		hints?: Record<number, readonly PieceKind[]> | null;
		/** Replay: how each stamp held up; flat board only. */
		verdicts?: Record<number, 'right' | 'possible' | 'ruled'> | null;
		marks: BoardMark[];
		lastMove?: { from: Pos; to: Pos } | null;
		snap?: boolean;
		/** What may be said about a cell: used for the tooltip and the screen-reader announcement. */
		inspect: (pos: Pos) => CellInfo;
		/** The keyboard cursor, `null` until the board is used with a keyboard. */
		cursor?: Pos | null;
		oncell: (pos: Pos) => void;
		ondropcell: (pos: Pos, data: string) => void;
		onhover?: (pos: Pos | null) => void;
		onescape?: () => void;
		ondelete?: (pos: Pos) => void;
		/** One line of keyboard help, read out when the board takes focus. */
		help: string;
	} = $props();

	const uid = $props.id();
	let Board3D = $state<Board3DComponent | null>(null);
	let failed = $state(false);
	let focused = $state(false);
	let azimuth = $state(0);
	let tip = $state<{ x: number; y: number; pos: Pos } | null>(null);
	// Derived so a stamp placed or lifted under the pointer updates the tooltip straight away.
	const tipText = $derived.by(() => {
		if (!tip) return '';
		const info = inspect(tip.pos);
		return info.id === null ? '' : info.title;
	});
	let wrap = $state<HTMLDivElement>();

	$effect(() => {
		if (game !== 'field_tactics' || style.theme !== '3d' || Board3D || failed) return;
		import('./Board3D.svelte').then(
			(module) => (Board3D = module.default),
			() => (failed = true)
		);
	});

	const geometry = $derived(geometryFor(game));
	const flat = $derived(game !== 'field_tactics' || style.theme !== '3d' || failed);
	const flatVariant = $derived(style.theme === '3d' ? style.choices['2d'].piece : style.choice.piece);
	const flatPalette = $derived(style.theme === '3d' ? style.choices['2d'].board : style.choice.board);
	const boardName = $derived(game === 'stratego' ? 'Classic Stratego board' : 'Field Tactics board');

	const shownMarks = $derived<BoardMark[]>(focused && cursor ? [...marks, { pos: cursor, kind: 'cursor' }] : marks);
	const announce = $derived.by(() => {
		if (!focused || !cursor) return '';
		const info = inspect(cursor);
		return `${info.title}, ${info.place}`;
	});

	function hover(pos: Pos | null, event: PointerEvent) {
		// Touch has no hover: a tap selects, and the selection shows the name.
		if (event.pointerType !== 'mouse' && pos !== null) return;
		onhover?.(pos);
		if (!pos || !wrap) {
			tip = null;
			return;
		}
		const info = inspect(pos);
		if (info.id === null) {
			tip = null;
			return;
		}
		const box = wrap.getBoundingClientRect();
		tip = { x: event.clientX - box.left, y: event.clientY - box.top, pos };
	}

	const ARROWS: Record<string, Direction> = {
		ArrowUp: 'up',
		ArrowDown: 'down',
		ArrowLeft: 'left',
		ArrowRight: 'right'
	};

	// The cursor starts at the middle of the viewer's own half, in a cell that exists on the board.
	const start = (): Pos =>
		game === 'stratego'
			? { row: perspective === 'south' ? 6 : 3, col: 0 }
			: { row: perspective === 'south' ? 5 : 2, col: 2 };

	function keydown(event: KeyboardEvent) {
		if (event.target !== event.currentTarget || event.altKey || event.ctrlKey || event.metaKey) return;
		const direction = ARROWS[event.key];
		if (direction) {
			event.preventDefault();
			cursor = cursor ? geometry.stepCell(cursor, flat ? direction : boardDirection(direction, azimuth), perspective) : start();
			return;
		}
		if (event.key === 'Enter' || event.key === ' ') {
			event.preventDefault();
			if (!cursor) cursor = start();
			oncell(cursor);
		} else if (event.key === 'Escape') {
			onescape?.();
		} else if ((event.key === 'Delete' || event.key === 'Backspace') && cursor) {
			event.preventDefault();
			ondelete?.(cursor);
		}
	}
</script>

<div class="wrap" bind:this={wrap} onpointerleave={() => (tip = null)} role="presentation">
	<!-- The board is one tab stop; arrow keys move a cursor across the cells. -->
	<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
	<div
		class="focus"
		role="group"
		tabindex="0"
		aria-label={boardName}
		aria-describedby="{uid}-help"
		onkeydown={keydown}
		onfocus={() => (focused = true)}
		onblur={() => {
			focused = false;
			cursor = null;
		}}
	>
		{#if flat}
			<Board
				{game}
				style={style.flat}
				variant={flatVariant}
				palette={flatPalette}
				{perspective}
				{viewer}
				{pieces}
				{revealed}
				seals={stamps}
				{hints}
				{verdicts}
				{lastMove}
				{snap}
				marks={shownMarks}
				{oncell}
				{ondropcell}
				onhover={hover}
			/>
		{:else if Board3D}
			<Board3D
				variant={style.choice.piece}
				bind:azimuth
				{perspective}
				{viewer}
				{pieces}
				{revealed}
				seals={stamps}
				{lastMove}
				{snap}
				marks={shownMarks}
				{oncell}
				{ondropcell}
				onhover={hover}
			/>
		{:else}
			<p class="loading">Loading the 3D board…</p>
		{/if}
	</div>
	<p id="{uid}-help" class="sr-only">{help}</p>
	<p class="sr-only" aria-live="polite">{announce}</p>
	{#if tip}
		<div class="tip" role="presentation" style={`left: ${tip.x}px; top: ${tip.y}px`}>{tipText}</div>
	{/if}
	{#if failed}
		<p class="note">The 3D board could not load, so the flat board is shown.</p>
	{/if}
</div>

<style>
	.wrap {
		position: relative;
		min-width: 0;
	}

	.focus {
		border-radius: 12px;
		outline-offset: 3px;
		touch-action: manipulation;
	}

	.loading,
	.note {
		margin: 0.5rem 0;
		color: var(--muted);
		text-align: center;
		font-size: 0.9rem;
	}

	.tip {
		position: absolute;
		z-index: 5;
		max-width: 16rem;
		padding: 0.3rem 0.55rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: rgb(10 14 19 / 0.94);
		color: var(--text);
		font-size: 0.82rem;
		line-height: 1.3;
		pointer-events: none;
		transform: translate(0.9rem, 0.9rem);
	}
</style>
