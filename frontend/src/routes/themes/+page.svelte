<script lang="ts">
	import { resolve } from '$app/paths';
	import { onMount, tick } from 'svelte';
	import Board from '#lib/components/Board.svelte';
	import CapturedBank from '#lib/components/CapturedBank.svelte';
	import NoJumpDemo from '#lib/components/NoJumpDemo.svelte';
	import SealTray from '#lib/components/SealTray.svelte';
	import { COLOR_MODES, colorName, isColorMode, paintFor } from '#lib/colors.ts';
	import { colors } from '#lib/colors.svelte.ts';
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { geometryFor, posKey } from '#lib/geometry.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { PIECES } from '#lib/pieces.ts';
	import { inventory, previewState, type PreviewPiece } from '#lib/preview.ts';
	import { BOARD_PALETTES, DEFAULT_CHOICES, isThemeId, PIECE_VARIANTS, resolveChoice, THEMES, type StyleChoice, type ThemeId } from '#lib/themes.ts';

	type BoardPiece = PreviewPiece & { fading?: boolean; raised?: boolean };
	type Phase = 'rest' | 'before' | 'after';
	type Board3DComponent = typeof import('#lib/components/Board3D.svelte').default;

	const params = typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);
	// The theme preview is Field Tactics only.
	const { cellName } = geometryFor('field_tactics');
	function read(key: string): string | null {
		try {
			return localStorage.getItem(key);
		} catch {
			return null;
		}
	}
	const stored = read('stratego.theme');
	const wanted = params.get('theme') ?? stored;

	function storedChoices(): Partial<Record<ThemeId, StyleChoice>> {
		try {
			return JSON.parse(read('stratego.style') ?? '{}') ?? {};
		} catch {
			return {};
		}
	}

	const initialTheme: ThemeId = isThemeId(wanted) ? wanted : '2d';
	let theme = $state<ThemeId>(initialTheme);
	// Each style remembers its own piece design and board colors.
	const saved = storedChoices();
	const choices = $state<Record<ThemeId, StyleChoice>>({
		minimal: resolveChoice('minimal', saved.minimal?.piece, saved.minimal?.board),
		'2d': resolveChoice('2d', saved['2d']?.piece, saved['2d']?.board),
		'8bit': resolveChoice('8bit', saved['8bit']?.piece, saved['8bit']?.board),
		'3d': resolveChoice('3d', saved['3d']?.piece, saved['3d']?.board)
	});
	{
		const asked = resolveChoice(initialTheme, params.get('piece'), params.get('board'));
		if (params.has('piece')) choices[initialTheme].piece = asked.piece;
		if (params.has('board')) choices[initialTheme].board = asked.board;
	}
	let revealed = $state(params.get('view') === 'revealed');
	let seat = $state<Player>(params.get('seat') === 'north' ? 'north' : 'south');
	if (params.get('motion') === 'reduce') motion.setting = 'reduce';
	const askedColors = params.get('colors') ?? params.get('colours'); // older links used the British spelling
	// The layout has already read the saved choice; a requested mode applies on top for this visit.
	if (isColorMode(askedColors)) colors.mode = askedColors;

	const base = previewState();
	const last = base.lastMove;
	const victim = base.captured.north[0];
	const moverOwner: Player = 'south';

	let phase = $state<Phase>('rest');
	let snap = $state(false);
	let replaying = $state(false);
	let banner = $state<string | null>(null);

	let armed = $state<PieceKind | null>(null);
	// Seals are private to the viewer, so each seat keeps its own set.
	const seals = $state<Record<Player, Record<number, PieceKind>>>({
		south: presetSeals('south'),
		north: presetSeals('north')
	});

	let Board3D = $state<Board3DComponent | null>(null);
	let board3dFailed = $state(false);

	const enemy = $derived<Player>(seat === 'south' ? 'north' : 'south');
	const themeInfo = $derived(THEMES.find((entry) => entry.id === theme)!);
	const flatStyle = $derived<'minimal' | '2d' | '8bit'>(theme === '3d' ? '2d' : theme);
	const choice = $derived(choices[theme]);
	const pieceInfo = $derived(PIECE_VARIANTS[theme].find((entry) => entry.id === choice.piece));
	const boardInfo = $derived(BOARD_PALETTES[theme].find((entry) => entry.id === choice.board));
	const armies = $derived((['south', 'north'] as const).map((owner) => ({ owner, rows: inventory(base, owner) })));

	const pieces = $derived.by<BoardPiece[]>(() => {
		if (phase === 'rest') return base.pieces;
		const moved = base.pieces.map((piece) =>
			piece.id === last.mover ? { ...piece, raised: true, pos: phase === 'before' ? last.from : last.to } : piece
		);
		return [...moved, { ...victim, fading: phase === 'after' }];
	});

	const lastText = `${cellName(last.from)} to ${cellName(last.to)}, the attacker won`;

	function presetSeals(viewer: Player): Record<number, PieceKind> {
		const foes = base.pieces
			.filter((piece) => piece.owner !== viewer && piece.pos.row !== 0 && piece.pos.row !== 7)
			.sort((a, b) => posKey(a.pos).localeCompare(posKey(b.pos)));
		const guesses: PieceKind[] = ['general', 'mine', 'spy'];
		const result: Record<number, PieceKind> = {};
		for (const [index, kind] of guesses.entries()) {
			const piece = foes[index * 3 + 1];
			if (piece) result[piece.id] = kind;
		}
		return result;
	}

	function placeSeal(pieceId: number, kind?: PieceKind) {
		const mine = seals[seat];
		const chosen = kind ?? armed;
		if (!chosen) {
			delete mine[pieceId];
			return;
		}
		if (kind === undefined && mine[pieceId] === chosen) delete mine[pieceId];
		else mine[pieceId] = chosen;
	}

	const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));
	const frame = () => new Promise((resolve) => requestAnimationFrame(() => resolve(null)));

	async function replay() {
		if (replaying) return;
		replaying = true;
		const who = seat === moverOwner ? 'Your piece' : 'An enemy piece';
		banner = `Replay: ${who} attacked ${cellName(last.to)} and won. Identities stay hidden.`;
		if (motion.reduced) {
			// No animation: the from/to highlight on the board and this note carry the replay.
			await wait(5000);
		} else {
			snap = true;
			phase = 'before';
			await tick();
			await frame();
			snap = false;
			await frame();
			phase = 'after';
			await wait(1500);
			phase = 'rest';
		}
		banner = null;
		replaying = false;
	}

	function pickTheme(next: ThemeId) {
		theme = next;
		try {
			localStorage.setItem('stratego.theme', next);
		} catch {
			/* storage may be unavailable */
		}
	}

	function pickChoice(part: keyof StyleChoice, id: string) {
		choices[theme][part] = id;
		try {
			localStorage.setItem('stratego.style', JSON.stringify($state.snapshot(choices)));
		} catch {
			/* storage may be unavailable */
		}
	}

	$effect(() => {
		if (theme !== '3d' || Board3D || board3dFailed) return;
		import('#lib/components/Board3D.svelte').then(
			(module) => (Board3D = module.default),
			() => (board3dFailed = true)
		);
	});

	onMount(() => {
		if (params.get('replay') === 'auto') {
			const timer = setTimeout(replay, 1500);
			return () => clearTimeout(timer);
		}
	});
</script>

<svelte:head>
	<title>Board styles · Field Tactics</title>
</svelte:head>

<main class="page" data-motion={motion.setting === 'reduce' ? 'reduce' : undefined}>
	<header>
		<div>
			<h1>Field Tactics <span class="tag">Board styles</span></h1>
			<p class="lead">
				Theme preview with a sample mid-game position. Pieces, boards and 3D models are original
				<strong>placeholder art</strong>, still in progress.
			</p>
		</div>
		<a class="back" href={resolve('/')}>Home</a>
	</header>

	<section class="controls" aria-label="Preview controls">
		<div class="group">
			<span class="label" id="theme-label">Style</span>
			<div class="tabs" role="group" aria-labelledby="theme-label">
				{#each THEMES as entry (entry.id)}
					<button type="button" class="tab" aria-pressed={theme === entry.id} onclick={() => pickTheme(entry.id)}>
						{entry.label}
					</button>
				{/each}
			</div>
		</div>
		<div class="group">
			<span class="label" id="piece-label">Pieces look</span>
			<div class="tabs" role="group" aria-labelledby="piece-label">
				{#each PIECE_VARIANTS[theme] as entry (entry.id)}
					<button type="button" class="tab" aria-pressed={choice.piece === entry.id} title={entry.blurb} onclick={() => pickChoice('piece', entry.id)}>
						{entry.label}
					</button>
				{/each}
			</div>
		</div>
		{#if BOARD_PALETTES[theme].length > 1}
			<div class="group">
				<span class="label" id="ground-label">Ground</span>
				<div class="tabs" role="group" aria-labelledby="ground-label">
					{#each BOARD_PALETTES[theme] as entry (entry.id)}
						<button type="button" class="tab" aria-pressed={choice.board === entry.id} title={entry.blurb} onclick={() => pickChoice('board', entry.id)}>
							{entry.label}
						</button>
					{/each}
				</div>
			</div>
		{/if}
		<div class="group">
			<span class="label" id="view-label">Identities</span>
			<div class="tabs" role="group" aria-labelledby="view-label">
				<button type="button" class="tab" aria-pressed={!revealed} onclick={() => (revealed = false)}>Hidden</button>
				<button type="button" class="tab" aria-pressed={revealed} onclick={() => (revealed = true)}>Revealed (game over)</button>
			</div>
		</div>
		<div class="group">
			<span class="label" id="seat-label">Playing as</span>
			<div class="tabs" role="group" aria-labelledby="seat-label">
				<button type="button" class="tab" aria-pressed={seat === 'south'} onclick={() => (seat = 'south')}>South seat</button>
				<button type="button" class="tab" aria-pressed={seat === 'north'} onclick={() => (seat = 'north')}>North seat</button>
			</div>
		</div>
		<div class="group">
			<span class="label" id="color-label">Army colors</span>
			<div class="tabs" role="group" aria-labelledby="color-label">
				{#each COLOR_MODES as entry (entry.id)}
					<button type="button" class="tab" aria-pressed={colors.mode === entry.id} title={entry.blurb} onclick={() => colors.set(entry.id)}>
						{entry.label}
					</button>
				{/each}
			</div>
		</div>
		<div class="group">
			<span class="label" id="motion-label">Motion</span>
			<div class="tabs" role="group" aria-labelledby="motion-label">
				<button type="button" class="tab" aria-pressed={motion.setting === 'system'} onclick={() => (motion.setting = 'system')}>
					System
				</button>
				<button type="button" class="tab" aria-pressed={motion.setting === 'reduce'} onclick={() => (motion.setting = 'reduce')}>
					Reduced
				</button>
			</div>
		</div>
		<button type="button" class="replay" disabled={replaying} onclick={replay}>
			{replaying ? 'Replaying…' : '↻ Replay last move'}
		</button>
	</section>

	<div class="layout">
		<section class="stage" aria-label="Board">
			<div class="banks">
				<CapturedBank
					title="Taken by you"
					owner={enemy}
					viewer={seat}
					pieces={base.captured[enemy]}
					showKinds={true}
					style={flatStyle}
					variant={choice.piece}
				/>
				<CapturedBank
					title="Your lost pieces"
					owner={seat}
					viewer={seat}
					pieces={base.captured[seat]}
					showKinds={true}
					style={flatStyle}
					variant={choice.piece}
				/>
			</div>

			<div class="board" data-theme={theme}>
				{#if theme === '3d'}
					{#if Board3D}
						<Board3D
							variant={choice.piece}
							perspective={seat}
							{pieces}
							{revealed}
							seals={revealed ? {} : seals[seat]}
							lastMove={last}
							{snap}
							armedSeal={armed}
							onplaceseal={placeSeal}
						/>
					{:else if board3dFailed}
						<p class="loading">The 3D board could not be loaded.</p>
					{:else}
						<p class="loading">Loading the 3D board…</p>
					{/if}
				{:else}
					<Board
						style={flatStyle}
						variant={choice.piece}
						palette={choice.board}
						perspective={seat}
						{pieces}
						{revealed}
						seals={revealed ? {} : seals[seat]}
						lastMove={last}
						{snap}
						armedSeal={armed}
						onplaceseal={placeSeal}
					/>
				{/if}
			</div>

			<p class="caption" role="status">
				{#if banner}
					{banner}
				{:else}
					Last move: {lastText}.
				{/if}
			</p>
		</section>

		<aside class="side">
			<section class="card">
				<h2>{themeInfo.label}</h2>
				<p>{themeInfo.blurb}</p>
				<p class="small"><strong>{pieceInfo?.label}</strong>: {pieceInfo?.blurb}{#if BOARD_PALETTES[theme].length > 1} <strong>{boardInfo?.label}</strong>: {boardInfo?.blurb}{/if}</p>
				<ul class="notes">
					<li>River and both bridges are drawn per style, with railed bridges about as wide as the DS ones. Each camp is one merged cell.</li>
					<li>The river is the main animation{theme === '2d' || theme === '8bit' ? ', with a very gentle grass sway' : ''}; the Regiment's banner ripples. All of it stops under reduced motion.</li>
					<li>{theme === '3d' ? 'Fixed camera, no panning.' : 'Same layout and tap targets in every style.'}</li>
				</ul>
				<p class="small"><a href={resolve('/themes/variants')}>Compare every piece design and ground side by side →</a></p>
			</section>

			{#if !revealed}
				<section class="card">
					<SealTray
						{armed}
						onarm={(kind) => (armed = kind)}
						owner={paintFor(enemy, seat, colors.mode)}
						style={flatStyle}
						variant={theme === '3d' ? choices['2d'].piece : choice.piece}
						model={theme === '3d' ? choice.piece : null}
					/>
					<p class="small">
						Stamps are your own memos on hidden enemy pieces. They never leave this screen and have no effect on the
						rules. A few examples are already stuck on the board.
					</p>
				</section>
			{:else}
				<section class="card">
					<h2>Game over</h2>
					<p>Both armies are face-up and stamps are hidden. Identities are only shown at the end of a game.</p>
				</section>
			{/if}

			<section class="card">
				<h2>Replay</h2>
				<p>
					Replay re-runs the previous move so you can stamp the piece you missed. It only shows what the original
					showed: who moved, where, and the outcome. With reduced motion it keeps the from/to highlight and a text
					note instead.
				</p>
			</section>

			<section class="card">
				<h2>Tank and Cavalry</h2>
				<p>
					They move up to two cells forward but never jump. A piece in the first cell blocks the second, and an enemy
					there can only be attacked. A bridge crossing counts as one step.
				</p>
				<NoJumpDemo style={flatStyle} variant={choice.piece} />
			</section>

			<section class="card" aria-labelledby="army-heading">
				<h2 id="army-heading">Army check</h2>
				<p class="small">
					Each side starts with 23 pieces (two Engineers). On board plus lost always add up to the starting roster.
				</p>
				<table class="army">
					<thead>
						<tr>
							<th scope="col">Piece</th>
							<th scope="col">Start</th>
							<th scope="col" class={colorName('south', seat, colors.mode) === 'Blue' ? 'blue' : 'red'}>South {colorName('south', seat, colors.mode).toLowerCase()} on board / lost</th>
							<th scope="col" class={colorName('north', seat, colors.mode) === 'Blue' ? 'blue' : 'red'}>North {colorName('north', seat, colors.mode).toLowerCase()} on board / lost</th>
						</tr>
					</thead>
					<tbody>
						{#each armies[0].rows as row, index (row.kind)}
							{@const other = armies[1].rows[index]}
							<tr>
								<th scope="row">{PIECES[row.kind].name}</th>
								<td>{row.start}</td>
								<td>{row.onBoard} / {row.lost}</td>
								<td>{other.onBoard} / {other.lost}</td>
							</tr>
						{/each}
						<tr class="sum">
							<th scope="row">Total</th>
							<td>{armies[0].rows.reduce((n, row) => n + row.start, 0)}</td>
							<td>{armies[0].rows.reduce((n, row) => n + row.onBoard, 0)} / {armies[0].rows.reduce((n, row) => n + row.lost, 0)}</td>
							<td>{armies[1].rows.reduce((n, row) => n + row.onBoard, 0)} / {armies[1].rows.reduce((n, row) => n + row.lost, 0)}</td>
						</tr>
					</tbody>
				</table>
			</section>
		</aside>
	</div>
</main>

<style>
	.page {
		max-width: 80rem;
		margin: 0 auto;
		padding: 1rem 1rem 3rem;
	}

	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
	}

	h1 {
		margin: 0;
		font-size: 1.5rem;
	}

	.tag {
		margin-left: 0.4rem;
		padding: 0.1rem 0.5rem;
		border-radius: 999px;
		background: var(--panel-2);
		color: var(--accent);
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		vertical-align: middle;
	}

	.lead {
		margin: 0.35rem 0 0;
		max-width: 46rem;
		color: var(--muted);
	}

	.back {
		white-space: nowrap;
		font-size: 0.9rem;
	}

	.controls {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		gap: 0.75rem 1.25rem;
		margin: 1rem 0;
		padding: 0.75rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.group {
		display: grid;
		gap: 0.25rem;
	}

	.label {
		font-size: 0.7rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--muted);
	}

	.tabs {
		display: inline-flex;
		flex-wrap: wrap;
		gap: 2px;
		padding: 2px;
		border-radius: 10px;
		background: var(--panel-2);
	}

	.tab {
		min-height: 2.25rem;
		padding: 0.3rem 0.75rem;
		border: 0;
		border-radius: 8px;
		background: transparent;
		color: var(--muted);
		cursor: pointer;
	}

	.tab:hover {
		color: var(--text);
	}

	.tab[aria-pressed='true'] {
		background: var(--accent);
		color: #1a1300;
		font-weight: 700;
	}

	.replay {
		min-height: 2.5rem;
		margin-left: auto;
		padding: 0.4rem 1rem;
		border: 1px solid var(--accent);
		border-radius: 10px;
		background: transparent;
		color: var(--accent);
		font-weight: 600;
		cursor: pointer;
	}

	.replay:hover:not(:disabled) {
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}

	.replay:disabled {
		opacity: 0.6;
		cursor: default;
	}

	@media (max-width: 600px) {
		.group {
			grid-template-columns: 5.2rem 1fr;
			align-items: center;
		}

		.replay {
			width: 100%;
			margin-left: 0;
		}
	}

	.layout {
		--board-w: min(100%, calc((100vh - 17rem) * 0.7222));
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 1.25rem;
	}

	@media (min-width: 900px) {
		.layout {
			--board-w: clamp(320px, calc((100vh - 17rem) * 0.7222), 42rem);
			grid-template-columns: var(--board-w) minmax(0, 1fr);
			align-items: start;
		}
	}

	.stage {
		display: grid;
		gap: 0.6rem;
		justify-items: center;
		min-width: 0;
	}

	.banks {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0.5rem 1.25rem;
		width: 100%;
	}

	.board {
		width: var(--board-w);
		max-width: 100%;
	}

	.loading {
		display: grid;
		place-items: center;
		aspect-ratio: 22 / 25;
		margin: 0;
		border-radius: 12px;
		background: var(--panel);
		color: var(--muted);
	}

	.caption {
		min-height: 1.5rem;
		margin: 0;
		color: var(--muted);
		font-size: 0.9rem;
		text-align: center;
	}

	.side {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.75rem;
		min-width: 0;
	}

	.card {
		padding: 0.9rem 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.card h2 {
		margin: 0 0 0.35rem;
		font-size: 1rem;
	}

	.card p {
		margin: 0 0 0.5rem;
	}

	.small {
		color: var(--muted);
		font-size: 0.82rem;
	}

	.notes {
		margin: 0;
		padding-left: 1.1rem;
		color: var(--muted);
		font-size: 0.9rem;
	}

	.card :global(.demo) {
		max-width: 26rem;
	}

	.army {
		width: 100%;
		border-collapse: collapse;
		font-size: 0.82rem;
		font-variant-numeric: tabular-nums;
	}

	.army th,
	.army td {
		padding: 0.2rem 0.4rem;
		border-bottom: 1px solid var(--line);
		text-align: right;
	}

	.army th:first-child,
	.army tbody th {
		text-align: left;
		font-weight: 500;
	}

	.army thead th {
		font-size: 0.7rem;
		letter-spacing: 0.04em;
		color: var(--muted);
	}

	.army .blue {
		color: #6fa8e0;
	}

	.army .red {
		color: #ee8d74;
	}

	.army .sum th,
	.army .sum td {
		border-bottom: 0;
		font-weight: 700;
	}
</style>
