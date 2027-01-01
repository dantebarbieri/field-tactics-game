<script lang="ts">
	import { onDestroy, tick, untrack, type Snippet } from 'svelte';
	import { goto } from '$app/navigation';
	import { replayTarget, saveLastBots, saveNotes, stashReplay } from '#lib/replay/replay.ts';
	import { shownNames } from '#lib/bots.ts';
	import type { BoardMark, BoardPiece } from '#lib/boardTypes.ts';
	import { paintFor } from '#lib/colors.ts';
	import { colors } from '#lib/colors.svelte.ts';
	import { combatChart, pieceHints } from '#lib/engine/game.ts';
	import { opponent, type GameRecord, type MoveReport, type PieceKind, type Player, type PlayerView, type Pos } from '#lib/engine/types.ts';
	import { destinationsFrom, geometryFor, posKey, samePos } from '#lib/geometry.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { armySize, capturedVisible, PIECES } from '#lib/pieces.ts';
	import { boardPieces, replayPlan, type ReplayPlan } from '#lib/play/frames.ts';
	import { moveLog, pastView } from '#lib/play/history.ts';
	import { enemyLeft, inspectCell, stampCounts, type CellInfo } from '#lib/play/inspect.ts';
	import { resultText } from '#lib/play/result.ts';
	import { placeableCells } from '#lib/play/setup.ts';
	import type { PlaySession } from '#lib/play/types.ts';
	import { style } from '#lib/style.svelte.ts';
	import { TEAM } from '#lib/themes.ts';
	import BotBadge from './BotBadge.svelte';
	import CapturedBank from './CapturedBank.svelte';
	import Curtain from './Curtain.svelte';
	import MatchupChart from './MatchupChart.svelte';
	import MoveLog from './MoveLog.svelte';
	import PieceToken from './PieceToken.svelte';
	import Modal from './Modal.svelte';
	import PieceInfoCard from './PieceInfoCard.svelte';
	import PlayBoard from './PlayBoard.svelte';
	import PoolPanel from './PoolPanel.svelte';
	import ResultDialog from './ResultDialog.svelte';
	import ShareReplay from './ShareReplay.svelte';
	import RulesContent from './RulesContent.svelte';
	import StampTray from './StampTray.svelte';
	import StylePicker from './StylePicker.svelte';

	let {
		session,
		onexit,
		onrematch = null,
		rematchLabel = 'Play again',
		rematchNote = null,
		statusText = null,
		banner,
		stripExtra,
		historyRef = null,
		replayRef = null
	}: {
		session: PlaySession;
		onexit: () => void;
		/** Offered on the result screen when a fresh game can be started from here. */
		onrematch?: (() => void) | null;
		rematchLabel?: string;
		/** Shown beside the rematch button, for example who has asked for one. */
		rematchNote?: string | null;
		/** Replaces the status line when the page knows something the session does not. */
		statusText?: string | null;
		/** Room for page-level notices above the board, such as a lost connection. */
		banner?: Snippet;
		/** Extra detail beside a player's name, such as a clock or whether they are connected. */
		stripExtra?: Snippet<[Player]>;
		/** The server's id for this finished game, when it kept a replay this player may open. */
		replayRef?: string | null;
		historyRef?: string | null;
	} = $props();

	/** This device has a copy of the finished game. */
	let kept = $state(false);
	const replayHref = $derived(replayTarget(replayRef, kept));

	/** Keeps the finished game on this device for the replay page. False when it cannot be stored. */
	function keep(record: GameRecord): boolean {
		const mySeat = session.kind === 'hotseat' ? null : session.viewer;
		const names = { south: session.names.south, north: session.names.north };
		const stored = stashReplay(localStorage, record, names, session.stampNotes(), mySeat);
		if (stored) saveLastBots(localStorage, session.bots);
		return stored;
	}

	// Kept as soon as the game ends, so the replay is offered only when there is one to open.
	$effect(() => {
		const record = session.record;
		untrack(() => (kept = record !== null && keep(record)));
	});

	// The server's replay is public; your seat and stamps stay on this device beside its id.
	$effect(() => {
		const ref = replayRef;
		if (!ref || session.view.phase !== 'over') return;
		untrack(() => saveNotes(localStorage, ref, session.stampNotes(), session.kind === 'hotseat' ? null : session.viewer));
	});

	const view = $derived(session.view);
	const names = $derived(shownNames(session.names, session.bots));
	const game = $derived(view.variant);
	const geometry = $derived(geometryFor(game));
	const chart = $derived(combatChart(game));
	const seat = $derived<Player>(session.viewer ?? 'south');
	const enemy = $derived(opponent(seat));
	const phase = $derived(view.phase);
	const covered = $derived(session.curtain !== null);
	const live = $derived(session.live);
	const spectating = $derived(session.viewer === null);
	const stamps = $derived(session.stamps());
	const setup = $derived(view.setup);
	const mine = $derived(setup?.yours ?? null);
	const ready = $derived(setup?.ready[seat] ?? false);
	const myTurn = $derived(phase === 'play' && !covered && live && view.turn === session.viewer);

	// Looking back: a past position chosen from the move list, or null for the game as it stands.
	// It is drawn from this seat's own view and the public reports, and never touches the game.
	const history = $derived(session.history);
	const synced = $derived(phase !== 'setup' && history.length === view.ply);
	let lookAt = $state<number | null>(null);
	const looking = $derived(synced && !covered && lookAt !== null && lookAt < history.length);
	const shown = $derived<PlayerView>(looking ? pastView(view, history, lookAt!) : view);
	const log = $derived(synced ? moveLog(view, history) : []);

	function look(ply: number) {
		cancelAnimation();
		selected = null;
		armedStamp = null;
		lookAt = ply >= history.length ? null : Math.max(0, ply);
		const entry = lookAt === null ? null : log[lookAt - 1];
		narration = lookAt === null ? 'Back to the game as it stands' : entry ? `After move ${entry.ply}: ${entry.text}` : 'The starting position';
	}

	// Beginner hints, chosen when the game was made: what each hidden piece could still be, from
	// this seat's view of the position on show and the moves up to it. Nothing else goes in.
	const hintMap = $derived.by<Record<number, PieceKind[]> | null>(() => {
		if (!session.hints || spectating || !synced || shown.phase !== 'play') return null;
		try {
			const out: Record<number, PieceKind[]> = {};
			for (const hint of pieceHints(shown, history.slice(0, shown.ply))) out[hint.id] = hint.kinds;
			return out;
		} catch {
			return null;
		}
	});

	let armedPool = $state<PieceKind | null>(null);
	let armedStamp = $state<PieceKind | null>(null);
	let selected = $state<Pos | null>(null);
	let inspected = $state<Pos | null>(null);
	let cursor = $state<Pos | null>(null);
	let showRules = $state(false);
	let showStrength = $state(false);
	let showStyle = $state(false);
	let showResign = $state(false);
	let showResult = $state(false);
	let trayOpen = $state(typeof matchMedia !== 'undefined' && matchMedia('(min-width: 960px)').matches);

	// A replay of the last move, or null while the live position is on show.
	let anim = $state<BoardPiece[] | null>(null);
	let snap = $state(false);
	let narration = $state(untrack(() => replayPlan(session.view)?.text ?? ''));
	let runId = 0;
	let seenPly = untrack(() => session.view.ply);

	const frame = () => new Promise<void>((resolve) => requestAnimationFrame(() => resolve()));
	const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

	onDestroy(() => {
		runId++;
	});

	// During setup the engine reports your pieces as placements, not as pieces on the board.
	const livePieces = $derived<BoardPiece[]>(
		phase === 'setup'
			? (mine?.placements ?? []).map((placed) => ({
					id: -(placed.pos.row * 100 + placed.pos.col + 1),
					owner: seat,
					kind: placed.kind,
					pos: placed.pos
				}))
			: boardPieces(shown)
	);
	const pieces = $derived(anim ?? livePieces);
	const infoView = $derived<PlayerView>(
		phase === 'setup'
			? {
					...view,
					pieces: livePieces.map((piece) => ({ id: piece.id, owner: piece.owner, kind: piece.kind, pos: piece.pos }))
				}
			: shown
	);
	const lastMove = $derived(
		phase !== 'setup' && shown.last_move ? { from: shown.last_move.from, to: shown.last_move.to } : null
	);

	const infoAt = (pos: Pos): CellInfo => inspectCell(infoView, stamps, pos);
	const target = $derived(cursor ?? inspected);
	const info = $derived(target ? infoAt(target) : null);
	const selectedKind = $derived.by(() => {
		if (!selected) return null;
		return infoView.pieces.find((piece) => samePos(piece.pos, selected!))?.kind ?? null;
	});
	const chartAttacker = $derived(selectedKind ?? (info?.mine ? info.kind : null));
	const chartDefenders = $derived<PieceKind[]>(info && !info.mine && (info.kind ?? info.stamp) ? [(info.kind ?? info.stamp)!] : []);

	const remaining = (kind: PieceKind) => mine?.pool.find((entry) => entry.kind === kind)?.remaining ?? 0;
	const enemyAt = (pos: Pos) => view.pieces.some((piece) => piece.owner !== seat && samePos(piece.pos, pos));

	const marks = $derived.by<BoardMark[]>(() => {
		const out: BoardMark[] = [];
		if (covered || looking) return out;
		if (phase === 'setup' && mine && !ready) {
			const kind = armedPool ?? (selected ? mine.placements.find((placed) => samePos(placed.pos, selected!))?.kind : null);
			if (kind) {
				for (const pos of placeableCells(seat, mine.placements, mine.no_immovables, kind)) out.push({ pos, kind: 'place' });
			}
			if (selected) out.push({ pos: selected, kind: 'selected' });
		} else if (myTurn && selected) {
			out.push({ pos: selected, kind: 'selected' });
			for (const to of destinationsFrom(view.legal_moves, selected)) {
				out.push({ pos: to, kind: enemyAt(to) ? 'attack' : 'move' });
			}
		}
		return out;
	});

	function cancelAnimation() {
		runId++;
		anim = null;
		snap = false;
	}

	async function run(plan: ReplayPlan) {
		const id = ++runId;
		narration = '';
		await tick();
		narration = plan.text;
		if (motion.reduced) {
			anim = null;
			return;
		}
		snap = true;
		anim = plan.before;
		await tick();
		await frame();
		if (id !== runId) return;
		snap = false;
		await frame();
		if (id !== runId) return;
		anim = plan.after;
		await wait(1500);
		if (id !== runId) return;
		snap = true;
		anim = null;
		await tick();
		await frame();
		if (id === runId) snap = false;
	}

	// The opponent's move is played out on the board; your own just lands, with its highlight.
	$effect(() => {
		const ply = session.view.ply;
		const hidden = session.curtain !== null;
		untrack(() => {
			if (hidden || ply === seenPly) return;
			seenPly = ply;
			selected = null;
			const plan = replayPlan(session.view);
			if (!plan) {
				// a fresh game in the same room: nothing from the last one carries over
				narration = '';
				armedStamp = armedPool = null;
				lookAt = null;
				cancelAnimation();
				return;
			}
			if (plan.report.mover !== session.viewer && !looking) void run(plan);
			else narration = plan.text;
		});
	});

	$effect(() => {
		if (!session.curtain) return;
		untrack(() => {
			selected = inspected = cursor = null;
			armedPool = armedStamp = null;
			showRules = showStrength = showStyle = showResign = false;
			cancelAnimation();
		});
	});

	$effect(() => {
		const kind = armedPool;
		if (kind && remaining(kind) === 0) armedPool = null;
	});

	$effect(() => {
		if (phase === 'over') untrack(() => (showResult = true));
	});

	function replay() {
		lookAt = null;
		const plan = replayPlan(view);
		if (plan) void run(plan);
	}

	// A piece a fight removes shrinks where it fell, then flies to its capture bank.
	interface Flight {
		key: number;
		id: number;
		kind: PieceKind | null;
		owner: Player;
		at: Pos;
		delay: number;
	}
	let flights = $state<Flight[]>([]);
	let flightKey = 0;
	let seenMoves = untrack(() => session.history.length);
	const landing = $derived(new Set(flights.map((flight) => flight.id)));

	$effect(() => {
		const moves = session.history.length;
		untrack(() => {
			const previous = seenMoves;
			seenMoves = moves;
			if (moves !== previous + 1 || covered || looking || motion.reduced) return;
			const report: MoveReport = session.history[moves - 1];
			const combat = report.combat;
			if (!combat) return;
			const fallen: { id: number; owner: Player }[] = [];
			if (combat.outcome !== 'attacker_wins') fallen.push({ id: report.piece_id, owner: report.mover });
			if (combat.outcome !== 'defender_wins') fallen.push(combat.defender);
			const delay = report.mover === session.viewer ? 0 : 550;
			const visible = capturedVisible(view.rules);
			flights = [
				...flights,
				...fallen.map(({ id, owner }) => {
					const banked = view.captured[owner].find((piece) => piece.id === id);
					const kind = banked && (visible || owner === seat) ? banked.kind : null;
					return { key: ++flightKey, id, kind, owner, at: report.to, delay };
				})
			];
		});
	});

	const land = (key: number) => (flights = flights.filter((flight) => flight.key !== key));

	function fly(node: HTMLElement, flight: Flight) {
		let animation: Animation | null = null;
		let timer: ReturnType<typeof setTimeout> | null = setTimeout(() => {
			timer = null;
			const cell = document.querySelector(`[data-cell="${posKey(flight.at)}"]`);
			const target = document.querySelector(`[data-bank-piece="${flight.id}"]`);
			if (!cell || !target || typeof node.animate !== 'function') return land(flight.key);
			const from = cell.getBoundingClientRect();
			const to = target.getBoundingClientRect();
			const size = Math.min(from.width, from.height);
			node.style.left = `${from.left + (from.width - size) / 2}px`;
			node.style.top = `${from.top + (from.height - size) / 2}px`;
			node.style.width = node.style.height = `${size}px`;
			node.style.opacity = '1';
			const dx = to.left + to.width / 2 - (from.left + from.width / 2);
			const dy = to.top + to.height / 2 - (from.top + from.height / 2);
			const end = Math.max(0.2, to.width / size);
			animation = node.animate(
				[
					{ transform: 'translate(0, 0) scale(1)', offset: 0 },
					{ transform: 'translate(0, 0) scale(0.6)', offset: 0.3 },
					{ transform: `translate(${dx}px, ${dy}px) scale(${end})`, offset: 1 }
				],
				{ duration: 850, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', fill: 'forwards' }
			);
			animation.onfinish = () => land(flight.key);
		}, flight.delay);
		return {
			destroy() {
				if (timer) clearTimeout(timer);
				animation?.cancel();
			}
		};
	}

	function disarm() {
		armedPool = null;
		armedStamp = null;
		selected = null;
	}

	function activate(raw: Pos) {
		const pos = geometry.canonical(raw);
		cancelAnimation();
		inspected = pos;
		const here = infoAt(pos);
		if (looking) return;
		if (phase === 'setup') return tapSetup(pos);
		if (phase !== 'play') {
			selected = null;
			return;
		}
		if (armedStamp) {
			if (here.id !== null && !here.mine && here.kind === null) {
				session.stamp(here.id, stamps[here.id] === armedStamp ? null : armedStamp);
				return;
			}
			if (!(here.mine && view.legal_moves.some((move) => samePos(move.from, pos)))) return;
			armedStamp = null;
		}
		tapPlay(pos, here);
	}

	function tapSetup(pos: Pos) {
		if (ready || !mine) return;
		const placed = mine.placements.find((entry) => samePos(entry.pos, pos));
		if (armedPool) {
			if (!placed) {
				session.place(armedPool, pos);
				return;
			}
			armedPool = null;
			selected = pos;
			return;
		}
		if (selected) {
			if (samePos(selected, pos)) {
				selected = null;
				return;
			}
			if (session.moveSetup(selected, pos)) selected = null;
			return;
		}
		if (placed) selected = pos;
	}

	function tapPlay(pos: Pos, here: CellInfo) {
		if (myTurn && selected) {
			const move = view.legal_moves.find((entry) => samePos(entry.from, selected!) && samePos(entry.to, pos));
			if (move) {
				selected = null;
				void session.move(move);
				return;
			}
		}
		if (myTurn && here.mine && view.legal_moves.some((move) => samePos(move.from, pos))) {
			selected = selected && samePos(selected, pos) ? null : pos;
			return;
		}
		selected = null;
	}

	function drop(raw: Pos, data: string) {
		const pos = geometry.canonical(raw);
		if (phase === 'setup' && data.startsWith('place:')) {
			if (!ready) session.place(data.slice(6) as PieceKind, pos);
			return;
		}
		if (!canStamp || data.startsWith('place:') || !(data in PIECES)) return;
		const here = infoAt(pos);
		if (here.id !== null && !here.mine && here.kind === null) session.stamp(here.id, data as PieceKind);
	}

	function remove(pos: Pos) {
		if (phase !== 'setup' || ready) return;
		if (session.remove(pos) && selected && samePos(selected, pos)) selected = null;
	}

	const named = $derived(session.kind === 'hotseat' || spectating);
	const you = $derived(named ? names[seat] : 'you');
	const status = $derived.by(() => {
		if (statusText) return statusText;
		if (phase === 'over') return 'Game over';
		if (spectating) {
			if (phase === 'setup') return 'The players are placing their pieces';
			return view.turn ? `${names[view.turn]} to move` : '';
		}
		if (phase === 'setup') {
			if (!ready) return 'Place your pieces';
			return session.kind === 'online' ? `Waiting for ${names[enemy]} to finish placing` : 'Ready';
		}
		if (session.thinking) return `${names[enemy]} is thinking…`;
		if (myTurn) return session.kind === 'hotseat' ? `${names[seat]}, your move` : 'Your move';
		const next = view.turn;
		return next ? `Waiting for ${names[next]}` : '';
	});

	const result = $derived(view.result ? resultText(view.result, session.viewer, names, session.kind) : null);
	const flatVariant = $derived(style.theme === '3d' ? style.choices['2d'].piece : style.choice.piece);
	const model = $derived(style.theme === '3d' ? style.choice.piece : null);
	const ownPaint = $derived(paintFor(seat, session.viewer, colors.mode, game));
	const enemyPaint = $derived(paintFor(enemy, session.viewer, colors.mode, game));
	const infoPaint = $derived(paintFor(info?.owner ?? seat, session.viewer, colors.mode, game));
	const canStamp = $derived(phase === 'play' && !covered && !spectating && !looking);
	const stampTarget = $derived(canStamp && info && info.id !== null && !info.mine && info.kind === null ? info.id : null);
	const taken = $derived(shown.captured[enemy]);
	const lost = $derived(shown.captured[seat]);
	const infoHints = $derived(info && info.id !== null && !info.mine && info.kind === null ? (hintMap?.[info.id] ?? null) : null);
	const stampHints = $derived(stampTarget !== null && hintMap?.[stampTarget] ? new Set(hintMap[stampTarget]) : null);
	const placedCount = (player: Player) => setup?.placed[player] ?? 0;
	const title = $derived(game === 'stratego' ? 'Classic Stratego' : 'Field Tactics');
	const behind = $derived(view.your_flag ? view.your_flag.behind : undefined);

	const help =
		'Arrow keys move around the board. Enter selects a piece, places one or moves it. Escape cancels. Delete takes a piece back during setup.';
</script>

{#snippet strip(player: Player)}
	{@const paint = paintFor(player, session.viewer, colors.mode, game)}
	<div class="strip" class:turn={phase === 'play' && view.turn === player} data-player={player}>
		<span class="dot" style={`background: ${TEAM[paint].main}`} aria-hidden="true"></span>
		<span class="name">{names[player]}</span>
		{#if session.bots[player]}<BotBadge name={names[player]} bot={session.bots[player]} {game} />{/if}
		{#if phase === 'setup'}
			<span class="tag">{setup?.ready[player] ? 'Ready' : `Placing ${placedCount(player)}/${armySize(game)}`}</span>
		{:else if phase === 'play' && view.turn === player}
			<span class="tag on">{player === enemy && session.thinking ? 'Thinking…' : 'To move'}</span>
		{/if}
		{#if stripExtra}{@render stripExtra(player)}{/if}
	</div>
{/snippet}

<div class="game" inert={covered} data-phase={phase} data-game={game}>
	<header class="bar">
		<button type="button" class="quiet" onclick={onexit}>← Menu</button>
		<h1>{title}</h1>
		<div class="tools">
			<button type="button" onclick={() => (showStyle = true)}>Style</button>
			<button type="button" onclick={() => (showStrength = true)}>Strength</button>
			<button type="button" onclick={() => (showRules = true)}>Rules</button>
		</div>
	</header>

	{#if banner}{@render banner()}{/if}

	<div class="layout" class:setup={phase === 'setup'} class:stale={!live} style={`--ratio:${game === 'stratego' ? 1 : 0.714}`}>
		<div class="board-col">
			{@render strip(enemy)}
			<PlayBoard
				{game}
				perspective={seat}
				viewer={session.viewer}
				{pieces}
				revealed={phase === 'over'}
				{stamps}
				hints={hintMap}
				{marks}
				{lastMove}
				{snap}
				inspect={infoAt}
				bind:cursor
				oncell={activate}
				ondropcell={drop}
				onescape={disarm}
				ondelete={remove}
				{help}
			/>
			{@render strip(seat)}
		</div>

		<aside class="side" aria-label="Game panel">
			<p class="status" role="status">{status}</p>
			{#if session.notice}<p class="notice" role="alert">{session.notice}</p>{/if}
			<p class="sr-only" aria-live="polite">{narration}</p>

			<div class="info">
				<PieceInfoCard
					{info}
					{chart}
					{behind}
					paint={infoPaint}
					style={style.flat}
					variant={flatVariant}
					{model}
					hint={phase === 'setup' ? 'Tap a piece to read about it.' : 'Tap a piece to read about it and see where it can go.'}
					onstamp={stampTarget !== null ? (kind) => session.stamp(stampTarget, kind) : null}
					possible={infoHints}
				/>
			</div>

			{#if looking}
				<div class="looking" role="status">
					<span>Looking back: {lookAt === 0 ? 'the starting position' : `after move ${lookAt} of ${history.length}`}</span>
					<button type="button" class="primary" onclick={() => look(history.length)}>Back to the game</button>
				</div>
			{:else if phase === 'play' && narration}
				<p class="last"><span>Last move</span> {narration}</p>
			{/if}
			{#if session.hints && !spectating && phase !== 'setup'}
				<p class="small hints-on">Beginner hints are on: the numbers on hidden pieces count what each could still be.</p>
			{/if}

			{#if phase === 'setup'}
				{#if spectating}
					<p class="small">You are watching. Every piece stays hidden until the game ends.</p>
				{:else if ready}
					<div class="actions">
						<button type="button" onclick={() => session.unready()} disabled={!live}>Change my setup</button>
					</div>
				{:else if mine}
					<PoolPanel
						{game}
						pool={mine.pool}
						armed={armedPool}
						onarm={(kind) => {
							armedPool = kind;
							selected = null;
						}}
						owner={ownPaint}
						style={style.flat}
						variant={flatVariant}
					/>
					<div class="actions">
						<button type="button" onclick={() => session.randomFill()} disabled={!live}>Random fill</button>
						<button type="button" onclick={() => session.chance()} disabled={!live}>Chance</button>
						<button type="button" onclick={() => session.clear()} disabled={!live}>Clear</button>
						{#if selected}
							<button type="button" onclick={() => remove(selected!)} disabled={!live}>Take back</button>
						{/if}
						<button type="button" class="primary" onclick={() => void session.ready()} disabled={!live}>Ready</button>
					</div>
					<p class="small">Anything you leave in the tray is dealt at random when you press Ready.</p>
				{/if}
			{:else if phase === 'play'}
				<div class="actions">
					<button type="button" onclick={replay} disabled={!view.last_move || covered}>Replay last move</button>
					{#if !spectating}
						<button type="button" class="danger" onclick={() => (showResign = true)} disabled={!live}>Resign</button>
					{/if}
				</div>
				{#if !spectating}
					<details bind:open={trayOpen} class="trayBox">
						<summary>Stamps</summary>
						<StampTray
							{game}
							armed={armedStamp}
							onarm={(kind) => {
								armedStamp = kind;
								selected = null;
							}}
							placed={stampCounts(stamps, view)}
							left={enemyLeft(view, seat)}
							onclear={() => {
								for (const id of Object.keys(stamps)) session.stamp(Number(id), null);
							}}
							owner={enemyPaint}
							style={style.flat}
							variant={flatVariant}
							{model}
							possible={stampHints}
						/>
					</details>
				{/if}
			{:else if result}
				<div class="over" data-outcome={result.outcome ?? 'none'}>
					<p class="headline">{result.headline}</p>
					<p>{result.reason}</p>
					<div class="actions">
						<button type="button" onclick={() => (showResult = true)}>Show result</button>
						<button type="button" onclick={replay} disabled={!view.last_move}>Replay last move</button>
						{#if replayRef}<ShareReplay localRef={replayRef} />{/if}
						{#if onrematch}
							<button type="button" class="primary" onclick={onrematch} disabled={!live}>{rematchLabel}</button>
						{/if}
					</div>
					{#if rematchNote}<p class="small" role="status">{rematchNote}</p>{/if}
				</div>
			{/if}

			{#if phase !== 'setup' && synced}
				<MoveLog entries={log} at={shown.ply} onpick={look} viewer={session.viewer} {game} />
			{/if}

			<div class="banks">
				<CapturedBank
					{game}
					title={`Taken by ${you}`}
					owner={enemy}
					viewer={session.viewer}
					pieces={taken}
					showKinds={capturedVisible(view.rules)}
					style={style.flat}
					variant={flatVariant}
					hidden={landing}
				/>
				<CapturedBank
					{game}
					title={named ? `Lost by ${you}` : 'Your lost pieces'}
					owner={seat}
					viewer={session.viewer}
					pieces={lost}
					showKinds={capturedVisible(view.rules)}
					style={style.flat}
					variant={flatVariant}
					hidden={landing}
				/>
			</div>
		</aside>
	</div>
</div>

{#each flights as flight (flight.key)}
	<div class="flight" use:fly={flight} aria-hidden="true">
		<svg viewBox="0 0 100 100">
			<PieceToken
				kind={flight.kind}
				owner={paintFor(flight.owner, session.viewer, colors.mode, game)}
				style={style.flat}
				variant={flatVariant}
			/>
		</svg>
	</div>
{/each}

{#if session.curtain}
	<Curtain next={session.curtain} name={names[session.curtain]} ondone={() => session.dismissCurtain()} />
{/if}

<Modal open={showRules} title="How to play" onclose={() => (showRules = false)}>
	<RulesContent {game} />
</Modal>

<Modal open={showStrength} title="Strength" wide onclose={() => (showStrength = false)}>
	<MatchupChart
		{chart}
		{behind}
		attacker={chartAttacker}
		defenders={chartDefenders}
	/>
</Modal>

<Modal open={showStyle} title="Style" onclose={() => (showStyle = false)}>
	<StylePicker {game} />
</Modal>

<Modal open={showResign} title="Resign this game?" onclose={() => (showResign = false)}>
	<p class="confirm">You will lose the game. Every piece is then turned face-up.</p>
	<div class="actions">
		<button type="button" onclick={() => (showResign = false)}>Keep playing</button>
		<button
			type="button"
			class="danger"
			onclick={() => {
				showResign = false;
				void session.resign();
			}}>Resign</button
		>
	</div>
</Modal>

{#if result}
	<ResultDialog
		record={session.record}
		{historyRef}
		open={showResult}
		text={result}
		{names}
		bots={session.bots}
		viewer={session.viewer}
		{game}
		onreview={() => (showResult = false)}
		onrematch={onrematch
			? () => {
					showResult = false;
					onrematch();
				}
			: null}
		{rematchLabel}
		note={rematchNote}
		onreplay={session.record && replayHref ? () => void goto(replayHref) : null}
		shareRef={replayRef}
		{onexit}
	/>
{/if}

<style>
	.game {
		display: flex;
		flex-direction: column;
		min-height: calc(100dvh - var(--topbar, 0px));
	}

	.bar {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		padding: 0.5rem 0.75rem;
		border-bottom: 1px solid var(--line);
		background: var(--panel);
	}

	h1 {
		flex: 1;
		margin: 0;
		font-size: 1rem;
		font-weight: 700;
		letter-spacing: 0.02em;
	}

	.tools {
		display: flex;
		gap: 0.35rem;
	}

	button {
		min-height: 2.5rem;
		padding: 0 0.85rem;
		white-space: nowrap;
		border: 1px solid var(--line);
		border-radius: 9px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 0.9rem;
		cursor: pointer;
	}

	button:hover:not(:disabled) {
		border-color: #46607b;
	}

	button:disabled {
		opacity: 0.45;
		cursor: default;
	}

	.quiet {
		border-color: transparent;
		background: none;
		color: var(--muted);
	}

	.primary {
		border-color: transparent;
		background: var(--accent);
		color: #1b1405;
		font-weight: 700;
	}

	.danger {
		color: #f0a29a;
	}

	.layout {
		--reserve: 15rem;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		justify-items: center;
		gap: 0.75rem;
		padding: 0.75rem;
	}

	.layout.setup {
		--reserve: 24rem;
	}

	/* The board is shown but not trusted while the connection is down. */
	.layout.stale .board-col {
		opacity: 0.55;
		filter: grayscale(0.5);
	}

	.board-col {
		display: grid;
		gap: 0.4rem;
		width: min(100%, max(15rem, calc((100dvh - var(--reserve) - var(--topbar, 0px)) * var(--ratio))));
		min-width: 0;
	}

	.side {
		display: grid;
		align-content: start;
		gap: 0.7rem;
		width: min(100%, 36rem);
		min-width: 0;
	}

	.strip {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 2rem;
		padding: 0 0.2rem;
		font-size: 0.92rem;
	}

	.dot {
		width: 0.8rem;
		height: 0.8rem;
		border-radius: 50%;
		box-shadow: 0 0 0 2px var(--bg);
	}

	.name {
		min-width: 0;
		overflow-wrap: anywhere;
		font-weight: 650;
	}

	.tag {
		padding: 0.05rem 0.5rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		color: var(--muted);
		font-size: 0.78rem;
	}

	.tag.on {
		border-color: var(--accent);
		color: var(--accent);
	}

	.status {
		margin: 0;
		font-size: 1.05rem;
		font-weight: 700;
	}

	.notice {
		margin: 0;
		padding: 0.5rem 0.7rem;
		border: 1px solid #7a4a2d;
		border-radius: 10px;
		background: #2a1c14;
		color: #f3c9a8;
		font-size: 0.9rem;
	}

	.last {
		margin: 0;
		color: var(--muted);
		font-size: 0.88rem;
	}

	.last span {
		margin-right: 0.35rem;
		color: var(--text);
		font-weight: 650;
	}

	.small {
		margin: 0;
		color: var(--muted);
		font-size: 0.82rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.trayBox {
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
		padding: 0.5rem 0.7rem 0.7rem;
	}

	.trayBox summary {
		min-height: 2rem;
		display: flex;
		align-items: center;
		cursor: pointer;
		font-weight: 650;
	}

	.over {
		display: grid;
		gap: 0.4rem;
		padding: 0.7rem 0.8rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.over p {
		margin: 0;
	}

	.headline {
		font-size: 1.2rem;
		font-weight: 750;
	}

	.banks {
		display: grid;
		gap: 0.7rem;
		grid-template-columns: minmax(0, 1fr);
	}

	.looking {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.4rem 0.6rem;
		padding: 0.45rem 0.6rem;
		border: 1px solid var(--accent);
		border-radius: 10px;
		background: var(--panel);
		font-size: 0.9rem;
	}

	.hints-on {
		color: #9be28f;
	}

	.flight {
		position: fixed;
		left: 0;
		top: 0;
		width: 40px;
		height: 40px;
		opacity: 0;
		pointer-events: none;
		z-index: 50;
		will-change: transform;
	}

	.flight svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	.confirm {
		margin: 0 0 1rem;
	}

	@media (min-width: 960px) {
		.layout,
		.layout.setup {
			--reserve: 9rem;
			grid-template-columns: auto minmax(20rem, 26rem);
			justify-content: center;
			align-items: start;
			gap: 1.5rem;
			padding: 1rem;
		}

		.board-col {
			width: clamp(20rem, calc((100dvh - var(--reserve) - var(--topbar, 0px)) * var(--ratio)), 46rem);
		}

		.side {
			width: auto;
		}
	}

	@media (max-width: 959px) {
		/* While placing on a phone the pool comes first: the card only repeats what a tap shows. */
		.layout.setup .info {
			order: 1;
		}

		.layout.setup .banks {
			order: 2;
		}
	}

	@media (max-width: 480px) {
		.bar {
			padding: 0.4rem 0.5rem;
			gap: 0.25rem;
		}

		/* The page already has a title; the bar keeps room for the three tools. */
		h1 {
			position: absolute;
			width: 1px;
			height: 1px;
			overflow: hidden;
			clip-path: inset(50%);
			white-space: nowrap;
		}

		.bar .quiet {
			margin-right: auto;
			padding: 0 0.5rem;
		}

		.tools button {
			padding: 0 0.65rem;
			font-size: 0.85rem;
		}
	}
</style>
