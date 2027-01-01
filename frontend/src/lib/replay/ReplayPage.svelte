<script lang="ts">
	import { hideFromSearch } from '@danteb/accounts-client/replay-share';
	import { onMount } from 'svelte';
	import { resolve } from '$app/paths';
	import { page } from '$app/state';
	import { botsFromNames, NO_BOTS, shownName, type BotSeats } from '#lib/bots.ts';
	import BotBadge from '#lib/components/BotBadge.svelte';
	import MoveButton from '#lib/components/MoveButton.svelte';
	import ShareReplay from '#lib/components/ShareReplay.svelte';
	import PlayBoard from '#lib/components/PlayBoard.svelte';
	import RankIcon from '#lib/components/RankIcon.svelte';
	import { pieceHints, replayHistory, replayLabels, replayViewAs } from '#lib/engine/game.ts';
	import type { MoveReport, PieceKind, Player, PlayerView, Pos, Variant, Viewer } from '#lib/engine/types.ts';
	import { geometryFor } from '#lib/geometry.ts';
	import { pieceName } from '#lib/pieces.ts';
	import { accuracy, judge, stampsAt, VERDICT_TEXT, type Verdict } from '#lib/replay/stamps.ts';
	import { loadEngine } from '#lib/engine/wasm.ts';
	import { accountStore } from '#lib/online/account.svelte.ts';
	import GameReview from './GameReview.svelte';
	import { askWithAccounts } from '#lib/online/api.ts';
	import { gameInfo } from '#lib/games.ts';
	import { boardPieces, replayPlan } from '#lib/play/frames.ts';
	import { moveLog, type LogEntry } from '#lib/play/history.ts';
	import { inspectCell } from '#lib/play/inspect.ts';
	import {
		bundleBots,
		clampStep,
		exportFileName,
		exportJson,
		loadLastBots,
		loadNotes,
		loadStashed,
		parseLocalRef,
		parseReplay,
		replayUrl,
		ReplayError,
		ReplayUnsupported,
		sharedUrl,
		stepCount,
		storedView,
		type Loaded
	} from '#lib/replay/replay.ts';

	let {
		localRef = null,
		shared = null
	}: {
		/** The server replay to open (`/replay/{local_ref}`); else `?ref=` or `?from=device`. */
		localRef?: string | null;
		/** The token of a replay someone made public (`/shared/{token}`), which needs no account. */
		shared?: string | null;
	} = $props();

	let engine = $state<'loading' | 'ready' | 'failed'>('loading');
	let loaded = $state.raw<Loaded | null>(null);
	let owner = $state<Player | null>(null);
	let bots = $state.raw<BotSeats>(NO_BOTS);
	let problem = $state<string | null>(null);
	// The server wants a signed-in player of this game before it shows the replay.
	let needsSignIn = $state<string | null>(null);
	/** The account that was known when that replay was refused. */
	let refusedFor: string | undefined;
	// A replay this build cannot play, kept as JSON for download.
	let unsupported = $state<string | null>(null);
	/** Why a public link shows nothing: it was stopped, or this version cannot read the game. */
	let refused = $state<'stopped' | 'unplayable' | null>(null);
	let busy = $state(false);
	let step = $state(0);
	let steps = $state<HTMLOListElement>();
	// What the board shows: everything, what one side knew at the time, or what a spectator saw.
	let info = $state<'full' | 'player' | 'spectator'>('full');
	// The side the board faces, whose knowledge the hints use and whose stamps are shown.
	let side = $state<Player>('south');
	let showHints = $state(false);
	let showStamps = $state(true);
	const watching = $derived<Viewer>(info === 'full' ? 'all' : info === 'player' ? side : 'spectator');
	let pasted = $state('');
	let cursor = $state<Pos | null>(null);

	const record = $derived(loaded?.record ?? null);
	const count = $derived(record ? stepCount(record) : 0);
	const labels = $derived.by<string[]>(() => {
		if (loaded?.labels && loaded.labels.length === count) return loaded.labels;
		if (!loaded || engine !== 'ready') return [];
		try {
			return ['Start', ...replayLabels(loaded.record)];
		} catch {
			return Array.from({ length: count }, (_, i) => (i === 0 ? 'Start' : `Move ${i}`));
		}
	});
	const frozen = $derived(loaded?.frozen ?? false);
	const view = $derived.by<PlayerView | null>(() => {
		if (loaded?.frozen) return storedView(loaded, step);
		if (!record || engine !== 'ready') return null;
		try {
			return replayViewAs(record, step, watching);
		} catch {
			return null;
		}
	});
	const seatView = $derived<Player | null>(info === 'player' ? side : null);
	const perspective = $derived<Player>(side);

	const history = $derived.by<MoveReport[]>(() => {
		if (!record || engine !== 'ready' || frozen) return [];
		try {
			return replayHistory(record);
		} catch {
			return [];
		}
	});
	/** The replay step at which each number of moves had been played. */
	const stepOfPly = $derived.by<number[]>(() => {
		const out = [0];
		record?.actions.forEach((action, index) => {
			if (action.type === 'move') out.push(index + 1);
		});
		return out;
	});
	// Do not feed future public reveals into a player or spectator's history.
	const moves = $derived.by<Map<number, LogEntry>>(() => {
		if (!view || !history.length) return new Map();
		const log = moveLog(view, history, watching === 'all' ? history.length : view.ply);
		return new Map(log.map((entry) => [stepOfPly[entry.ply], entry]));
	});

	// Keep the selected move visible when stepping by slider or keyboard, without scrolling the page.
	$effect(() => {
		const item = steps?.children[step] as HTMLElement | undefined;
		if (!steps || !item) return;
		if (item.offsetTop < steps.scrollTop || item.offsetTop + item.offsetHeight > steps.scrollTop + steps.clientHeight) {
			steps.scrollTop = item.offsetTop - steps.clientHeight / 2;
		}
	});
	const sideViewAt = (at: number): PlayerView | null => {
		if (!record || engine !== 'ready' || frozen) return null;
		try {
			return replayViewAs(record, at, side);
		} catch {
			return null;
		}
	};
	const sideView = $derived(watching === side ? view : sideViewAt(step));

	/** What side could rule in for each enemy piece, from its own view and the moves so far; known ranks count as certain. */
	function knowledge(seen: PlayerView): Record<number, PieceKind[]> {
		const out: Record<number, PieceKind[]> = {};
		for (const piece of [...seen.pieces, ...seen.captured.south, ...seen.captured.north]) {
			if ('owner' in piece && piece.owner !== side && piece.kind) out[piece.id] = [piece.kind];
		}
		try {
			for (const hint of pieceHints(seen, history.slice(0, seen.ply))) out[hint.id] = hint.kinds;
		} catch {
			// an engine that cannot reason about this record simply shows no hints
		}
		return out;
	}
	const notes = $derived(loaded?.notes[side] ?? []);
	const known = $derived(sideView && (showHints || notes.length) ? knowledge(sideView) : {});
	const hintMap = $derived.by<Record<number, PieceKind[]> | null>(() => {
		if (!showHints || !sideView) return null;
		const hidden = new Set(sideView.pieces.filter((piece) => piece.owner !== side && piece.kind === null).map((piece) => piece.id));
		return Object.fromEntries(Object.entries(known).filter(([id]) => hidden.has(Number(id))));
	});

	// The stamps the player put on, as they stood at this point, judged against what they knew and the truth.
	const truth = $derived.by<Map<number, PieceKind>>(() => {
		const out = new Map<number, PieceKind>();
		if (!record || engine !== 'ready' || frozen || notes.length === 0) return out;
		try {
			const end = replayViewAs(record, stepCount(record) - 1, 'all');
			for (const piece of [...end.pieces, ...end.captured.south, ...end.captured.north]) if (piece.kind) out.set(piece.id, piece.kind);
		} catch {
			// no truth to compare with
		}
		return out;
	});
	// As in the game, a stamp lasts only while its piece is on the board and still hidden from this side.
	const stampsNow = $derived.by<Record<number, PieceKind>>(() => {
		if (!showStamps || !sideView) return {};
		const hidden = new Set(sideView.pieces.filter((piece) => piece.owner !== side && piece.kind === null).map((piece) => piece.id));
		return Object.fromEntries(Object.entries(stampsAt(notes, sideView.ply)).filter(([id]) => hidden.has(Number(id))));
	});
	const verdicts = $derived.by<Record<number, Verdict>>(() => {
		const out: Record<number, Verdict> = {};
		for (const [id, kind] of Object.entries(stampsNow)) out[Number(id)] = judge(kind, truth.get(Number(id)), known[Number(id)]);
		return out;
	});
	const stampRows = $derived(
		Object.entries(stampsNow).map(([id, kind]) => {
			const piece = sideView?.pieces.find((entry) => entry.id === Number(id));
			return {
				id: Number(id),
				kind,
				where: piece && sideView ? geometryFor(sideView.variant).cellName(piece.pos) : '',
				truth: truth.get(Number(id)) ?? null,
				verdict: verdicts[Number(id)]
			};
		})
	);
	const summary = $derived.by(() => {
		if (notes.length === 0) return null;
		const cache = new Map<number, Record<number, PieceKind[]>>();
		return accuracy(notes, truth, (ply) => {
			if (!cache.has(ply)) {
				const seen = sideViewAt(stepOfPly[ply] ?? step);
				cache.set(ply, seen ? knowledge(seen) : {});
			}
			return cache.get(ply)!;
		});
	});
	const pieces = $derived(view ? boardPieces(view) : []);
	const narration = $derived(view ? (replayPlan(view)?.text ?? '') : '');
	const lastMove = $derived(view?.last_move ? { from: view.last_move.from, to: view.last_move.to } : null);
	const unreadable = $derived((frozen || engine === 'ready') && !!record && !view);

	function nameOf(seat: Player): string {
		return shownName(loaded?.names[seat] ?? (seat === 'south' ? 'South' : 'North'), bots[seat]);
	}

	function show(next: Loaded, seated: BotSeats | null = null) {
		owner = null;
		loaded = next;
		bots = seated ?? bundleBots(next) ?? botsFromNames(next.names);
		step = 0;
		problem = null;
		unsupported = null;
		needsSignIn = null;
		// A game played on this device opens from that player's side, showing only what they knew.
		// Stored views from another rules revision show the whole board only.
		info = next.seat && !next.frozen ? 'player' : 'full';
		side = next.seat ?? 'south';
		showStamps = true;
	}

	/** A game token when this server signs players in and someone is signed in. */
	async function gameToken(): Promise<{ signIn: boolean; token: string | null }> {
		await accountStore.load();
		const client = accountStore.client;
		if (!client) return { signIn: false, token: null };
		try {
			return { signIn: true, token: await client.getToken('game') };
		} catch {
			return { signIn: true, token: null };
		}
	}

	async function fetchReplay(ref: string) {
		busy = true;
		problem = null;
		needsSignIn = null;
		unsupported = null;
		try {
			const { signIn, token } = await gameToken();
			const response = await askWithAccounts(() => fetch(replayUrl(ref), token ? { headers: { Authorization: `Bearer ${token}` } } : {}));
			if (response.status === 404) {
				if (signIn && !token) {
					refusedFor = accountStore.account?.id;
					needsSignIn = ref;
					return;
				}
				throw new ReplayError('Replay unavailable. The game may still be in play, or it was not kept.');
			}
			if (!response.ok) throw new ReplayError('The server could not send that replay. Try again later.');
			const text = await response.text();
			let parsed: Loaded;
			try {
				parsed = parseReplay(text, ref);
			} catch (error) {
				if (error instanceof ReplayUnsupported) {
					unsupported = error.text;
					return;
				}
				throw error;
			}
			const kept = loadNotes(localStorage, ref);
			const seat = response.headers.get('x-review-seat');
			const authenticated = seat === 'south' || seat === 'north' ? seat : null;
			show({
				...parsed,
				notes: Object.keys(parsed.notes).length ? parsed.notes : kept.notes,
				seat: authenticated ?? parsed.seat ?? kept.seat
			});
			owner = authenticated;
		} catch (error) {
			problem = error instanceof ReplayError ? error.message : 'Could not reach the server.';
		} finally {
			busy = false;
		}
	}

	async function fetchShared(token: string) {
		busy = true;
		problem = null;
		refused = null;
		unsupported = null;
		try {
			const response = await fetch(sharedUrl(token), { cache: 'no-store' });
			if (response.status === 404) refused = 'stopped';
			else if (response.status === 422) refused = 'unplayable';
			else if (response.status === 429) problem = 'Too many tries. Please wait a few minutes.';
			else if (!response.ok) problem = 'The server could not send that replay. Try again later.';
			else show(parseReplay(await response.text()));
		} catch (error) {
			if (error instanceof ReplayUnsupported) unsupported = error.text;
			else problem = error instanceof ReplayError ? error.message : 'Could not reach the server.';
		} finally {
			busy = false;
		}
	}

	function importText(text: string) {
		try {
			show(parseReplay(text));
			pasted = '';
		} catch (error) {
			if (error instanceof ReplayUnsupported) {
				loaded = null;
				unsupported = error.text;
				problem = null;
				return;
			}
			problem = error instanceof ReplayError ? error.message : 'That file could not be read.';
		}
	}

	async function upload(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (file) importText(await file.text());
	}

	function download(withNotes = false) {
		if (!loaded) return;
		const blob = new Blob([exportJson(loaded, withNotes)], { type: 'application/json' });
		const url = URL.createObjectURL(blob);
		const link = document.createElement('a');
		link.href = url;
		link.download = exportFileName(loaded);
		link.click();
		URL.revokeObjectURL(url);
	}

	function downloadUnsupported() {
		if (!unsupported) return;
		const url = URL.createObjectURL(new Blob([unsupported], { type: 'application/json' }));
		const link = document.createElement('a');
		link.href = url;
		link.download = `replay-${localRef ?? page.url.searchParams.get('ref') ?? 'game'}.json`;
		link.click();
		URL.revokeObjectURL(url);
	}

	// Signing in from the header retries a replay that needed it.
	$effect(() => {
		const id = accountStore.account?.id;
		if (needsSignIn && id && id !== refusedFor && !busy) void fetchReplay(needsSignIn);
	});

	function go(to: number) {
		if (record) step = clampStep(to, record);
	}

	function key(event: KeyboardEvent) {
		if (!record || event.defaultPrevented) return;
		const target = event.target as HTMLElement | null;
		if (target?.closest('input, textarea, select, [role="grid"]')) return;
		const moves: Record<string, number> = { ArrowLeft: step - 1, ArrowRight: step + 1, Home: 0, End: count - 1 };
		if (event.key in moves) {
			event.preventDefault();
			go(moves[event.key]);
		}
	}

	onMount(() => {
		loadEngine().then(
			() => (engine = 'ready'),
			() => (engine = 'failed')
		);
		if (shared !== null) {
			void fetchShared(shared);
			return hideFromSearch();
		}
		const ref = parseLocalRef(localRef ?? page.url.searchParams.get('ref'));
		if (ref) void fetchReplay(ref);
		else if (localRef !== null) problem = 'Replay unavailable.';
		else if (page.url.searchParams.get('from') === 'device') {
			const stashed = loadStashed(localStorage);
			if (stashed) show(stashed, loadLastBots(localStorage));
			else problem = 'There is no finished game saved on this device.';
		}
	});

	const noop = () => {};
</script>

<svelte:head>
	<title>{shared === null ? 'Replay' : 'Shared replay'} · Stratego</title>
</svelte:head>

<svelte:window onkeydown={key} />

{#snippet who(seat: Player, game: Variant)}
	{@const bot = bots[seat]}
	<span class="who"><strong>{nameOf(seat)}</strong>{#if bot}<BotBadge name={nameOf(seat)} {bot} {game} />{/if}</span>
{/snippet}

<main class="replay">
	<a class="back" href={resolve('/')}>← Menu</a>
	{#if shared === null}
		<h1>Replay</h1>
	{:else if refused === 'stopped'}
		<h1>This link does not work any more</h1>
		<p role="alert">The person who shared this replay may have stopped sharing it, or part of the link is missing. Ask them for a new link.</p>
	{:else if refused === 'unplayable'}
		<h1>This replay cannot be played here</h1>
		<p role="alert">This replay was recorded by another version of the game. The link itself is fine.</p>
	{:else if loaded}
		<h1>A game shared by {nameOf(loaded.bundle?.shared_by ?? 'south')}</h1>
		<p class="muted">Step through it one move at a time. Every piece is shown. Names of other people are hidden.</p>
	{:else}
		<h1>Shared replay</h1>
	{/if}

	{#if engine === 'failed'}
		<p class="problem" role="alert">The game engine could not load in this browser.</p>
	{/if}
	{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
	{#if unreadable}<p class="problem" role="alert">This replay could not be played back by this version of the game.</p>{/if}
	{#if shared !== null && problem}<button type="button" onclick={() => fetchShared(shared)}>Try again</button>{/if}
	{#if busy}<p class="muted" role="status">Loading the replay…</p>{/if}
	{#if needsSignIn}
		<div class="notice" role="alert">
			<p>Sign in to view this replay.</p>
			<p class="muted small">Replays of games played with an account are shown only to their players. Use the account bar above.</p>
			<button type="button" onclick={() => needsSignIn && fetchReplay(needsSignIn)}>Try again</button>
		</div>
	{/if}
	{#if unsupported}
		<div class="notice" role="alert">
			<p>This replay was recorded by an older version and can't be played here.</p>
			<button type="button" onclick={downloadUnsupported}>Download replay JSON</button>
		</div>
	{/if}

	{#if loaded && view}
		{#if frozen}
			<p class="muted small">Recorded by another version of the rules: shown as stored, with every piece face-up.</p>
		{/if}
		<p class="title">
			{gameInfo(view.variant).label}: {@render who('south', view.variant)} vs {@render who('north', view.variant)}
		</p>

		<div class="options">
			<div class="tabs" role="group" aria-label="What the board shows">
				<button type="button" aria-pressed={info === 'full'} onclick={() => (info = 'full')} title="Every piece face-up">Full info</button>
				<button
					type="button"
					aria-pressed={info === 'player'}
					disabled={frozen}
					onclick={() => (info = 'player')}
					title="Only what that player knew at each point"
				>
					Player’s view
				</button>
				<button type="button" aria-pressed={info === 'spectator'} disabled={frozen} onclick={() => (info = 'spectator')}>Spectator</button>
			</div>
			<div class="tabs" role="group" aria-label="Side">
				<button type="button" aria-pressed={side === 'south'} onclick={() => (side = 'south')}>{nameOf('south')}</button>
				<button type="button" aria-pressed={side === 'north'} onclick={() => (side = 'north')}>{nameOf('north')}</button>
			</div>
			<div class="tabs" role="group" aria-label="Extras">
				<button type="button" aria-pressed={showHints} disabled={frozen} onclick={() => (showHints = !showHints)} title="What each hidden piece could be, from what this side knew">
					Hints
				</button>
				{#if notes.length}
					<button type="button" aria-pressed={showStamps} onclick={() => (showStamps = !showStamps)}>Stamps</button>
				{/if}
			</div>
		</div>
		<p class="muted small">
			{info === 'full'
				? `Every piece face-up, seen from ${nameOf(side)}’s side.`
				: info === 'player'
					? `Only what ${nameOf(side)} knew at each point.`
					: 'What a spectator saw: every piece hidden until the end.'}
			{#if showHints}The numbers count what each piece could still be, from what {nameOf(side)} knew.{/if}
		</p>

		<div class="layout">
			<div class="board">
				<PlayBoard
					game={view.variant}
					{perspective}
					viewer={seatView}
					{pieces}
					revealed={watching === 'all'}
					stamps={stampsNow}
					hints={hintMap}
					verdicts={showStamps && notes.length ? verdicts : null}
					marks={[]}
					{lastMove}
					inspect={(pos) => inspectCell(view, {}, pos)}
					bind:cursor
					oncell={noop}
					ondropcell={noop}
					help="Use the step buttons, or the left and right arrow keys outside the board, to move through the game."
				/>
			</div>

			<aside class="side">
				<div class="controls" role="group" aria-label="Step">
					<button type="button" onclick={() => go(0)} disabled={step === 0} aria-label="First">⏮</button>
					<button type="button" onclick={() => go(step - 1)} disabled={step === 0} aria-label="Previous">◀</button>
					<span class="counter">{step} / {count - 1}</span>
					<button type="button" onclick={() => go(step + 1)} disabled={step >= count - 1} aria-label="Next">▶</button>
					<button type="button" onclick={() => go(count - 1)} disabled={step >= count - 1} aria-label="Last">⏭</button>
				</div>
				<input
					type="range"
					min="0"
					max={count - 1}
					value={step}
					oninput={(event) => go(Number(event.currentTarget.value))}
					aria-label="Step"
				/>
				<p class="narration" aria-live="polite">{narration || labels[step] || ''}</p>
				<ol class="steps" bind:this={steps}>
					{#each labels as label, index (index)}
						{@const entry = moves.get(index)}
						<li>
							{#if entry}
								<MoveButton {entry} game={view.variant} viewer={seatView} current={index === step} onclick={() => go(index)} />
							{:else}
								<button type="button" aria-current={index === step ? 'step' : undefined} onclick={() => go(index)}>
									<span class="num">{index}</span>{label}
								</button>
							{/if}
						</li>
					{/each}
				</ol>
				{#if notes.length && showStamps}
					<section class="stamps" aria-label="Your stamps">
						<h2>{side === loaded.seat ? 'Your stamps' : `Stamps by ${nameOf(side)}`} here</h2>
						{#if stampRows.length === 0}
							<p class="muted small">No stamps on at this point.</p>
						{:else}
							<ul>
								{#each stampRows as row (row.id)}
									<li class={row.verdict}>
										<RankIcon kind={row.kind} size={20} title={pieceName(row.kind)} />
										<span>{pieceName(row.kind)} on {row.where}</span>
										<span class="verdict">{VERDICT_TEXT[row.verdict]}{row.verdict !== 'right' && row.truth ? ` (a ${pieceName(row.truth)})` : ''}</span>
									</li>
								{/each}
							</ul>
						{/if}
						{#if summary && summary.placed > 0}
							<p class="small" data-testid="stamp-accuracy">
								Whole game: {summary.placed} stamped, <strong>{summary.right}</strong> right, {summary.possible} possible but wrong,
								{summary.ruled} already ruled out.
							</p>
						{/if}
						<p class="muted small">Stamps are private notes kept on this device. Only you see them here.</p>
					</section>
				{/if}
				{#if !frozen}
					{#key loaded}
						<GameReview record={loaded.record} initial={loaded.seat} names={{ south: nameOf('south'), north: nameOf('north') }}
							{owner} historyRef={shared === null ? loaded.localRef : null}
							oninspect={(player, before) => { side = player; info = 'player'; go(before); }} />
					{/key}
				{:else}
					<p class="muted small">Move review needs the original rules version.</p>
				{/if}
				{#if shared === null && loaded.localRef}
					{#key loaded.localRef}<ShareReplay localRef={loaded.localRef} />{/key}
				{/if}
				<button type="button" onclick={() => download()}>Download this replay</button>
				{#if shared !== null}
					<p class="muted small">For programs: <a href={sharedUrl(shared)} rel="nofollow">this game as data (JSON)</a>.</p>
				{/if}
				{#if Object.keys(loaded.notes).length}
					<button type="button" onclick={() => download(true)}>Download with my stamps</button>
				{/if}
			</aside>
		</div>
	{/if}

	{#if shared === null}
		<section class="import">
			<h2>{loaded ? 'Open another replay' : 'Open a replay'}</h2>
			<p class="muted">Finish a game and choose "Step through the game", or load a replay file downloaded from this page.</p>
			<label class="file">
				<span>Choose a file</span>
				<input type="file" accept="application/json,.json" onchange={upload} />
			</label>
			<textarea bind:value={pasted} rows="4" placeholder="Or paste replay JSON here" aria-label="Replay JSON"></textarea>
			<button type="button" onclick={() => importText(pasted)} disabled={!pasted.trim()}>Open pasted replay</button>
		</section>
	{/if}
</main>

<style>
	.replay {
		max-width: 64rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	.back {
		display: inline-flex;
		align-items: center;
		min-height: 2.75rem;
		margin-bottom: 0.25rem;
		color: var(--muted);
		text-decoration: none;
	}

	h1 {
		margin: 0 0 0.75rem;
		overflow-wrap: anywhere;
	}

	h2 {
		margin: 0 0 0.4rem;
		font-size: 1.1rem;
	}

	.muted {
		color: var(--muted);
	}

	.problem {
		color: #f0a29a;
	}

	.notice {
		display: grid;
		gap: 0.4rem;
		justify-items: start;
		margin-bottom: 1rem;
	}

	.notice p {
		margin: 0;
	}

	.title {
		margin: 0 0 0.75rem;
	}

	.who {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}

	.options {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem 1rem;
		margin-bottom: 0.4rem;
	}

	.tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.small {
		margin: 0 0 0.8rem;
		font-size: 0.85rem;
	}

	.stamps h2 {
		font-size: 0.95rem;
	}

	.stamps ul {
		display: grid;
		gap: 0.25rem;
		margin: 0 0 0.4rem;
		padding: 0;
		list-style: none;
		font-size: 0.85rem;
	}

	.stamps li {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 0.2rem 0.4rem;
		padding: 0.2rem 0.4rem;
		border-left: 4px solid;
		border-radius: 4px;
		background: var(--panel-2);
	}

	.stamps li.right {
		border-color: #2f9e4f;
	}

	.stamps li.possible {
		border-color: #c98a1b;
	}

	.stamps li.ruled {
		border-color: #c8453c;
	}

	.stamps .verdict {
		margin-left: auto;
		color: var(--muted);
	}

	button {
		min-width: 2.75rem;
		min-height: 2.75rem;
		padding: 0.25rem 0.9rem;
		overflow-wrap: anywhere;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--text);
		cursor: pointer;
	}

	button[aria-pressed='true'] {
		border-color: var(--accent);
		color: var(--accent);
	}

	button:disabled {
		opacity: 0.45;
		cursor: default;
	}

	.layout {
		display: grid;
		grid-template-columns: minmax(0, 1fr) minmax(16rem, 20rem);
		gap: 1rem;
		align-items: start;
	}

	@media (max-width: 760px) {
		.layout {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	.side {
		position: sticky;
		top: 1rem;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.6rem;
		padding: 0.8rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.controls {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 0.3rem;
	}

	.counter {
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}

	input[type='range'] {
		width: 100%;
		min-height: 2.75rem;
		margin: 0;
	}

	.narration {
		min-height: 2.6rem;
		margin: 0;
	}

	.steps {
		position: relative;
		max-height: 22rem;
		margin: 0;
		padding: 0;
		overflow-y: auto;
		list-style: none;
	}

	.steps button {
		display: flex;
		gap: 0.5rem;
		width: 100%;
		align-items: center;
		border: 0;
		border-radius: 6px;
		background: none;
		text-align: left;
	}

	.steps button[aria-current='step'] {
		background: var(--panel-2);
		color: var(--accent);
	}

	.num {
		min-width: 2rem;
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}

	.import {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 0.5rem;
		max-width: 40rem;
		margin-top: 1.5rem;
	}

	.file input {
		max-width: 100%;
		min-height: 2.75rem;
		margin-left: 0.5rem;
	}

	textarea {
		box-sizing: border-box;
		width: 100%;
		padding: 0.5rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
		font-family: ui-monospace, monospace;
	}
</style>
