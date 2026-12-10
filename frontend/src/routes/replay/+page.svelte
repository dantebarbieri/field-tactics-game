<script lang="ts">
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import PlayBoard from '#lib/components/PlayBoard.svelte';
	import { replayLabels, replayViewAs } from '#lib/engine/game.ts';
	import type { Player, PlayerView, Pos, Viewer } from '#lib/engine/types.ts';
	import { loadEngine } from '#lib/engine/wasm.ts';
	import { gameInfo } from '#lib/games.ts';
	import { boardPieces, replayPlan } from '#lib/play/frames.ts';
	import { inspectCell } from '#lib/play/inspect.ts';
	import {
		clampStep,
		exportFileName,
		exportJson,
		isLocalRef,
		loadStashed,
		parseReplay,
		replayUrl,
		ReplayError,
		stepCount,
		type Loaded
	} from '#lib/replay/replay.ts';

	let engine = $state<'loading' | 'ready' | 'failed'>('loading');
	let loaded = $state.raw<Loaded | null>(null);
	let problem = $state<string | null>(null);
	let busy = $state(false);
	let step = $state(0);
	let watching = $state<Viewer>('all');
	let pasted = $state('');
	let cursor = $state<Pos | null>(null);

	const record = $derived(loaded?.record ?? null);
	const count = $derived(record ? stepCount(record) : 0);
	const labels = $derived.by<string[]>(() => {
		if (!loaded || engine !== 'ready') return [];
		if (loaded.labels && loaded.labels.length === count) return loaded.labels;
		try {
			return ['Start', ...replayLabels(loaded.record)];
		} catch {
			return Array.from({ length: count }, (_, i) => (i === 0 ? 'Start' : `Move ${i}`));
		}
	});
	const view = $derived.by<PlayerView | null>(() => {
		if (!record || engine !== 'ready') return null;
		try {
			return replayViewAs(record, step, watching);
		} catch {
			return null;
		}
	});
	const seatView = $derived<Player | null>(watching === 'south' || watching === 'north' ? watching : null);
	const perspective = $derived<Player>(seatView ?? 'south');
	const pieces = $derived(view ? boardPieces(view) : []);
	const narration = $derived(view ? (replayPlan(view)?.text ?? '') : '');
	const lastMove = $derived(view?.last_move ? { from: view.last_move.from, to: view.last_move.to } : null);
	const unreadable = $derived(engine === 'ready' && !!record && !view);

	function nameOf(seat: Player): string {
		return loaded?.names[seat] ?? (seat === 'south' ? 'South' : 'North');
	}

	function show(next: Loaded) {
		loaded = next;
		step = 0;
		problem = null;
	}

	async function fetchReplay(ref: string) {
		busy = true;
		problem = null;
		try {
			const response = await fetch(replayUrl(ref));
			if (response.status === 404) {
				throw new ReplayError('That replay is not available. The game may still be in play, or it was not kept.');
			}
			if (!response.ok) throw new ReplayError('The server could not send that replay. Try again later.');
			show(parseReplay(await response.text(), ref));
		} catch (error) {
			problem = error instanceof ReplayError ? error.message : 'Could not reach the server.';
		} finally {
			busy = false;
		}
	}

	function importText(text: string) {
		try {
			show(parseReplay(text));
			pasted = '';
		} catch (error) {
			problem = error instanceof ReplayError ? error.message : 'That file could not be read.';
		}
	}

	async function upload(event: Event) {
		const input = event.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (file) importText(await file.text());
	}

	function download() {
		if (!loaded) return;
		const blob = new Blob([exportJson(loaded)], { type: 'application/json' });
		const url = URL.createObjectURL(blob);
		const link = document.createElement('a');
		link.href = url;
		link.download = exportFileName(loaded);
		link.click();
		URL.revokeObjectURL(url);
	}

	function go(to: number) {
		if (record) step = clampStep(to, record);
	}

	function key(event: KeyboardEvent) {
		if (!record) return;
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
		const ref = page.url.searchParams.get('ref');
		if (isLocalRef(ref)) void fetchReplay(ref);
		else if (page.url.searchParams.get('from') === 'device') {
			const stashed = loadStashed(localStorage);
			if (stashed) show(stashed);
			else problem = 'There is no finished game saved on this device.';
		}
	});

	const noop = () => {};
</script>

<svelte:head>
	<title>Replay · Stratego</title>
</svelte:head>

<svelte:window onkeydown={key} />

<main class="replay">
	<a class="back" href="/">← Menu</a>
	<h1>Replay</h1>

	{#if engine === 'failed'}
		<p class="problem" role="alert">The game engine could not load in this browser.</p>
	{/if}
	{#if problem}<p class="problem" role="alert">{problem}</p>{/if}
	{#if unreadable}<p class="problem" role="alert">This replay could not be played back by this version of the game.</p>{/if}
	{#if busy}<p class="muted" role="status">Loading the replay…</p>{/if}

	{#if loaded && view}
		<p class="title">
			{gameInfo(view.variant).label}: <strong>{nameOf('south')}</strong> vs <strong>{nameOf('north')}</strong>
		</p>

		<div class="tabs" role="group" aria-label="Seen by">
			<button type="button" aria-pressed={watching === 'all'} onclick={() => (watching = 'all')}>Everything</button>
			<button type="button" aria-pressed={watching === 'south'} onclick={() => (watching = 'south')}>{nameOf('south')}</button>
			<button type="button" aria-pressed={watching === 'north'} onclick={() => (watching = 'north')}>{nameOf('north')}</button>
			<button type="button" aria-pressed={watching === 'spectator'} onclick={() => (watching = 'spectator')}>A spectator</button>
		</div>

		<div class="layout">
			<div class="board">
				<PlayBoard
					game={view.variant}
					{perspective}
					viewer={seatView}
					{pieces}
					revealed={watching === 'all'}
					stamps={{}}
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
				<ol class="steps">
					{#each labels as label, index (index)}
						<li>
							<button type="button" aria-current={index === step ? 'step' : undefined} onclick={() => go(index)}>
								<span class="num">{index}</span>{label}
							</button>
						</li>
					{/each}
				</ol>
				<button type="button" onclick={download}>Download this replay</button>
			</aside>
		</div>
	{/if}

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
</main>

<style>
	.replay {
		max-width: 64rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	.back {
		display: inline-block;
		margin-bottom: 0.75rem;
		color: var(--muted);
		text-decoration: none;
	}

	h1 {
		margin: 0 0 0.75rem;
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

	.title {
		margin: 0 0 0.6rem;
	}

	.tabs {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		margin-bottom: 0.9rem;
	}

	button {
		min-height: 2.4rem;
		padding: 0 0.9rem;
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
			grid-template-columns: 1fr;
		}
	}

	.side {
		position: sticky;
		top: 1rem;
		display: grid;
		gap: 0.6rem;
		padding: 0.8rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.controls {
		display: flex;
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
	}

	.narration {
		min-height: 2.6rem;
		margin: 0;
	}

	.steps {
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
		min-height: 2rem;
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
		gap: 0.5rem;
		max-width: 40rem;
		margin-top: 1.5rem;
	}

	.file input {
		margin-left: 0.5rem;
	}

	textarea {
		width: 100%;
		padding: 0.5rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
		font-family: ui-monospace, monospace;
	}
</style>
