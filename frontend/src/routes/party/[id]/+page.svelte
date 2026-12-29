<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onMount } from 'svelte';
	import { ALL_GAMES_URL, isVariant } from '#lib/games.ts';
	import { accountStore } from '#lib/online/account.svelte.ts';
	import { ApiError, fetchMeta, openParty, spectateRoom } from '#lib/online/api.ts';
	import { heldSeat, nameFromHash, pickName, within } from '#lib/online/party.ts';
	import type { Entered, Role } from '#lib/online/protocol.ts';
	import { loadName, saveEntered, saveName } from '#lib/online/saved.ts';

	const ACCOUNT_WAIT_MS = 2000;

	const party = (page.params.id ?? '').toLowerCase();
	const asked = new URLSearchParams(location.search).get('game');
	const variant = isVariant(asked) ? asked : undefined;
	const offered = nameFromHash(location.hash);

	let phase = $state<'opening' | 'name' | 'connect' | 'failed'>('opening');
	let typed = $state('');
	let maxName = $state(24);
	let failure = $state<string | null>(null);
	/** The party's room when it has no seat left: it can still be watched. */
	let watchable = $state<string | null>(null);
	let playingAs = '';

	function fail(error: unknown) {
		failure = error instanceof ApiError ? error.message : 'Something went wrong. Try again.';
		phase = 'failed';
	}

	const toRoom = (code: string) => goto(`/online?code=${encodeURIComponent(code)}`, { replaceState: true });

	function enter(entered: Entered, role: Role) {
		saveEntered(entered, role, playingAs, party);
		if (!accountStore.name) saveName(playingAs);
		return toRoom(entered.code);
	}

	async function open() {
		phase = 'opening';
		failure = null;
		watchable = null;
		let bearer: string | null = null;
		try {
			const held = await heldSeat(party);
			if (held) return await toRoom(held);

			const meta = await fetchMeta();
			maxName = meta.limits.max_name_chars;
			void accountStore.load(meta);
			const client = accountStore.client;
			if (client) bearer = await within(client.getToken('game'), ACCOUNT_WAIT_MS);

			const name = pickName([accountStore.name, typed, offered, loadName()], maxName);
			if (!name) {
				phase = 'name';
				return;
			}
			playingAs = name;
			const entered = await openParty(party, { name, variant, bearer });
			await enter(entered, entered.seat ?? 'south');
		} catch (error) {
			if (error instanceof ApiError && error.code === 'sign_in_required' && !bearer && accountStore.client) {
				phase = 'connect';
				return;
			}
			if (error instanceof ApiError && error.code === 'room_full') watchable = error.roomCode;
			fail(error);
		}
	}

	async function watch() {
		if (!watchable) return;
		const code = watchable;
		phase = 'opening';
		try {
			await enter(await spectateRoom(code, playingAs), 'spectator');
		} catch (error) {
			fail(error);
		}
	}

	/** Must run straight from the click, or the browser blocks the window. */
	function connect() {
		failure = null;
		if (!accountStore.client?.openPopup()) failure = accountStore.client?.getState().error ?? null;
	}

	// The account may turn up late, or through the connect window: carry on as soon as it does.
	$effect(() => {
		if (phase !== 'connect' || !accountStore.account) return;
		let current = true;
		accountStore.client?.getToken('game').then(
			() => current && void open(),
			() => undefined
		);
		return () => (current = false);
	});

	onMount(() => void open());
</script>

<svelte:head>
	<title>Join the game · Stratego</title>
</svelte:head>

<main>
	<h1>Join the game</h1>
	{#if phase === 'opening'}
		<p class="hint" role="status">Finding your game…</p>
	{:else if phase === 'name'}
		<form
			onsubmit={(event) => {
				event.preventDefault();
				if (typed.trim()) void open();
			}}
		>
			<label>
				<span>Your name</span>
				<input type="text" bind:value={typed} maxlength={maxName} autocomplete="nickname" autocapitalize="words" spellcheck="false" required />
			</label>
			<button type="submit" class="start">Join</button>
		</form>
	{:else if phase === 'connect'}
		<p class="hint">This game needs to know who is playing. Connect to take your seat; you can play as a guest.</p>
		{#if failure}<p class="error" role="alert">{failure}</p>{/if}
		<div class="row">
			<button type="button" class="start" onclick={connect}>Connect</button>
			<a class="plain" href={ALL_GAMES_URL}>All games</a>
		</div>
	{:else}
		<p class="error" role="alert">{failure}</p>
		<div class="row">
			{#if watchable}<button type="button" class="start" onclick={watch}>Watch the game</button>{/if}
			<button type="button" class={watchable ? 'plain' : 'start'} onclick={open}>Try again</button>
			<a class="plain" href={ALL_GAMES_URL}>All games</a>
		</div>
	{/if}
</main>

<style>
	main,
	form {
		display: grid;
		gap: 1rem;
	}

	main {
		max-width: 34rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	h1 {
		margin: 0;
		font-size: 1.6rem;
	}

	label {
		display: grid;
		gap: 0.3rem;
		color: var(--muted);
		font-size: 0.85rem;
	}

	input {
		width: 100%;
		min-height: 2.8rem;
		padding: 0 0.8rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--text);
		font: inherit;
		font-size: 1rem;
		box-sizing: border-box;
	}

	.hint {
		margin: 0;
		color: var(--muted);
	}

	.error {
		margin: 0;
		padding: 0.6rem 0.8rem;
		border: 1px solid #7a2d2d;
		border-radius: 10px;
		background: #2a1414;
		color: #f3a8a8;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
	}

	.start,
	.plain {
		display: inline-flex;
		align-items: center;
		justify-content: center;
		min-height: 3rem;
		padding: 0 1.2rem;
		border: 1px solid transparent;
		border-radius: 10px;
		box-sizing: border-box;
		cursor: pointer;
	}

	.start {
		background: var(--accent);
		color: #1b1405;
		font-weight: 750;
	}

	.plain {
		border-color: var(--line);
		background: var(--panel-2);
		color: var(--text);
		text-decoration: none;
	}
</style>
