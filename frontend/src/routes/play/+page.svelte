<script lang="ts">
	import { goto } from '$app/navigation';
	import { onDestroy, onMount } from 'svelte';
	import GamePicker from '#lib/components/GamePicker.svelte';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import type { Difficulty, LateralMovement, Variant } from '#lib/engine/types.ts';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { LocalSession, reasonFor, type LocalOptions } from '#lib/play/local.svelte.ts';
	import { localHistory } from '#lib/play/localHistory.svelte.ts';
	import { accountStore } from '#lib/online/account.svelte.ts';

	type Mode = LocalOptions['kind'];

	const LEVELS: Record<Variant, { id: Difficulty; label: string; blurb: string }[]> = {
		field_tactics: [
			{ id: 'recruit', label: 'Recruit', blurb: 'Plays almost at random. A gentle first game.' },
			{ id: 'sergeant', label: 'Sergeant', blurb: 'Easy. Sensible, but readable.' },
			{ id: 'commander', label: 'Commander', blurb: 'Normal. Guards its Regiment and probes yours.' },
			{ id: 'general', label: 'General', blurb: 'Hard. Thinks a few moves ahead.' }
		],
		stratego: [
			{ id: 'recruit', label: 'Recruit', blurb: 'Plays almost at random. A gentle first game.' },
			{ id: 'sergeant', label: 'Sergeant', blurb: 'Easy. Sensible, but readable.' },
			{ id: 'commander', label: 'Commander', blurb: 'Normal. Remembers every piece it has seen and plays the odds.' },
			{ id: 'general', label: 'General', blurb: 'Hard. Weighs risk and progress most carefully.' }
		]
	};

	const params = typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);

	let mode = $state<Mode>(params.get('mode') === 'hotseat' ? 'hotseat' : 'bot');
	let game = $state<Variant>(gameChoice.variant);
	let difficulty = $state<Difficulty>('commander');
	let lateral = $state<LateralMovement>('one_space');
	let hints = $state(false);
	let session = $state.raw<LocalSession | null>(null);
	let starting = $state(false);
	let failure = $state<string | null>(null);

	const levels = $derived(LEVELS[game]);

	async function start() {
		if (starting) return;
		starting = true;
		failure = null;
		try {
			const next = await LocalSession.create({
				kind: mode,
				variant: game,
				difficulty,
				hints,
				// Lateral movement is a Field Tactics option; classic Stratego has no rule options.
				rules: game === 'field_tactics' ? { lateral_movement: lateral } : {}
			});
			session?.dispose();
			session = next;
		} catch (error) {
			failure = reasonFor(error);
		} finally {
			starting = false;
		}
	}

	function leave() {
		session?.dispose();
		session = null;
		void goto('/');
	}

	onDestroy(() => session?.dispose());

	onMount(() => {
		void accountStore.load().then(() => localHistory.start());
	});

	// A finished game against the computer goes to the player's history in the background.
	$effect(() => {
		const current = session;
		if (!current || current.kind !== 'bot' || !current.record) return;
		const account = accountStore.account;
		if (account?.kind !== 'full') return;
		localHistory.record({
			kind: current.kind,
			clientGameId: current.clientGameId,
			startedAt: current.startedAt,
			humanSeat: current.humanSeat,
			difficulty: current.difficulty,
			record: current.record
		});
	});

	const saved = $derived(session ? localHistory.saved[session.clientGameId] : undefined);
</script>

<svelte:head>
	<title>Play · Stratego</title>
</svelte:head>

{#if session}
	<GameScreen {session} onexit={leave} onrematch={() => void start()} />
	{#if saved && session.view.phase === 'over'}
		<a class="saved" href={saved.replay_url}>Saved to your history</a>
	{/if}
{:else}
	<main class="new">
		<a class="back" href="/">← Menu</a>
		<h1>New game</h1>

		<form
			onsubmit={(event) => {
				event.preventDefault();
				void start();
			}}
		>
			<GamePicker value={game} onchange={(next) => (game = next)} />

			<fieldset>
				<legend>Opponent</legend>
				<div class="row">
					<label class="chip" class:on={mode === 'bot'}>
						<input type="radio" name="mode" value="bot" bind:group={mode} />
						Computer
					</label>
					<label class="chip" class:on={mode === 'hotseat'}>
						<input type="radio" name="mode" value="hotseat" bind:group={mode} />
						Pass and play
					</label>
				</div>
				<p class="hint">
					{mode === 'bot'
						? 'You play against the computer on this device. There is no timer.'
						: 'Two people share this device. The board is hidden between turns so neither sees the other’s pieces.'}
				</p>
			</fieldset>

			{#if mode === 'bot'}
				<fieldset>
					<legend>Computer strength</legend>
					<div class="row">
						{#each levels as level (level.id)}
							<label class="chip" class:on={difficulty === level.id} title={level.blurb}>
								<input type="radio" name="difficulty" value={level.id} bind:group={difficulty} />
								{level.label}
							</label>
						{/each}
					</div>
					<p class="hint">{levels.find((level) => level.id === difficulty)?.blurb}</p>
				</fieldset>
			{/if}

			{#if game === 'field_tactics'}
				<fieldset>
					<legend>Airplane sideways move</legend>
					<div class="row">
						<label class="chip" class:on={lateral === 'one_space'}>
							<input type="radio" name="lateral" value="one_space" bind:group={lateral} />
							1 space
						</label>
						<label class="chip" class:on={lateral === 'unlimited'}>
							<input type="radio" name="lateral" value="unlimited" bind:group={lateral} />
							Unlimited
						</label>
					</div>
					<p class="hint">How far an Airplane may slide left or right. It always flies any distance forward or back.</p>
				</fieldset>
			{:else}
				<p class="note">Classic Stratego has no rule options. This follows Hasbro’s 1999 rules.</p>
			{/if}

			<fieldset>
				<legend>Beginner hints</legend>
				<label class="chip" class:on={hints}>
					<input type="checkbox" name="hints" bind:checked={hints} />
					Show what hidden pieces could be
				</label>
				<p class="hint">
					Each hidden enemy piece shows what it could still be, worked out only from what you have seen. Set now for the whole
					game.
				</p>
			</fieldset>
			{#if failure}<p class="error" role="alert">{failure}</p>{/if}
			<button type="submit" class="start" disabled={starting}>{starting ? 'Starting…' : 'Start game'}</button>
		</form>
	</main>
{/if}

<style>
	.saved {
		position: fixed;
		right: 1rem;
		bottom: 1rem;
		z-index: 20;
		padding: 0.35rem 0.7rem;
		border-radius: 999px;
		background: color-mix(in srgb, currentColor 8%, transparent);
		font-size: 0.85rem;
		opacity: 0.85;
	}

	.new {
		max-width: 34rem;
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
		margin: 0 0 1rem;
		font-size: 1.6rem;
	}

	form {
		display: grid;
		gap: 1rem;
	}

	fieldset {
		margin: 0;
		padding: 0.8rem 0.9rem 0.9rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	legend {
		padding: 0 0.3rem;
		color: var(--muted);
		font-size: 0.8rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
	}

	.chip {
		display: inline-flex;
		align-items: center;
		min-height: 2.6rem;
		padding: 0 0.95rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--panel-2);
		cursor: pointer;
	}

	.chip.on {
		border-color: var(--accent);
		color: var(--accent);
	}

	.chip input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}

	.chip:has(input:focus-visible) {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}

	.hint {
		margin: 0.6rem 0 0;
		color: var(--muted);
		font-size: 0.88rem;
	}

	.note {
		margin: 0;
		color: var(--muted);
		font-size: 0.88rem;
	}

	.error {
		margin: 0;
		padding: 0.6rem 0.8rem;
		border: 1px solid #7a2d2d;
		border-radius: 10px;
		background: #2a1414;
		color: #f3a8a8;
	}

	.start {
		min-height: 3rem;
		border: 0;
		border-radius: 10px;
		background: var(--accent);
		color: #1b1405;
		font-weight: 750;
		cursor: pointer;
	}

	.start:disabled {
		opacity: 0.6;
		cursor: default;
	}
</style>
