<script lang="ts">
	import { goto } from '$app/navigation';
	import { resolve } from '$app/paths';
	import { onDestroy, onMount, untrack } from 'svelte';
	import { NO_BOTS, shownNames } from '#lib/bots.ts';
	import GamePicker from '#lib/components/GamePicker.svelte';
	import GameScreen from '#lib/components/GameScreen.svelte';
	import Modal from '#lib/components/Modal.svelte';
	import { type LateralMovement, type Player, type Variant } from '#lib/engine/types.ts';
	import { loadEngine } from '#lib/engine/wasm.ts';
	import { gameChoice } from '#lib/game.svelte.ts';
	import { gameInfo } from '#lib/games.ts';
	import { accountStore } from '#lib/online/account.svelte.ts';
	import { accountsFor, isSignedOut, seatToken } from '#lib/online/accounts.ts';
	import { ApiError, createRoom, fetchMeta, joinRoom, lookUpRoom, myRooms, spectateRoom } from '#lib/online/api.ts';
	import {
		REASONS,
		formatClock,
		inviteLink,
		parseInvite,
		timerLabel,
		type Entered,
		type MyRoom,
		type Role,
		type ServerMeta
	} from '#lib/online/protocol.ts';
	import { comeback } from '#lib/online/party.ts';
	import { presence, rematchOffer, remaining, shortTimer } from '#lib/online/room.ts';
	import { forgetRoom, loadName, loadSaved, saveEntered, saveName, saveRoom, type SavedRoom } from '#lib/online/saved.ts';
	import { OnlineSession } from '#lib/online/session.svelte.ts';

	const params = typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);
	const invited = parseInvite(params.get('code') ?? '');
	const DEFAULT_TIMERS = [30, 60, 120, 300];

	let name = $state(loadName());
	let game = $state<Variant>(gameChoice.variant);
	let lateral = $state<LateralMovement>('one_space');
	let timer = $state<number | null>(null);
	let hints = $state(false);
	let joinText = $state(invited ?? '');
	let spectate = $state(false);
	let saved = $state<SavedRoom | null>(loadSaved());
	let meta = $state<ServerMeta | null>(null);
	let metaFailed = $state(false);
	/** Set when this server signs players in; null keeps play anonymous. */
	const accounts = $derived(accountStore.client);
	/** Signing in is possible and nobody has: seats are taken by name. */
	const nobody = $derived(accounts !== null && accountStore.account === null);
	/** A saved account plays under its own name, so the name box is hidden. */
	const accountName = $derived(accountStore.name);
	/** Games the signed-in account has a seat in, from any device. */
	let mine = $state.raw<MyRoom[]>([]);
	let session = $state.raw<OnlineSession | null>(null);
	let busy = $state(false);
	let failure = $state<string | null>(null);
	let roomFull = $state(false);
	let online = $state(typeof navigator === 'undefined' ? true : navigator.onLine);
	let confirmLeave = $state(false);
	let copied = $state<'code' | 'link' | null>(null);
	let copyFailed = $state(false);
	let tick = $state(typeof performance === 'undefined' ? 0 : performance.now());
	let engine = $state<'loading' | 'ready' | 'failed'>('loading');
	/** A party lobby that closed while the page was hidden; dealt with once someone is looking. */
	let lost: (() => void) | null = null;
	/** The page was opened at a room's address and has not entered a room yet. */
	let arriving = invited !== null;
	let copiedTimer: ReturnType<typeof setTimeout> | null = null;

	const maxName = $derived(meta?.limits.max_name_chars ?? 24);
	const timers = $derived<(number | null)[]>([null, ...(meta?.timer_options ?? DEFAULT_TIMERS)]);
	const canShare = typeof navigator !== 'undefined' && typeof navigator.share === 'function';

	const room = $derived(session?.room ?? null);
	const viewer = $derived(session?.viewer ?? null);
	const names = $derived(shownNames(session?.names ?? { south: 'Opponent', north: 'Opponent' }, session?.bots ?? NO_BOTS));
	const spectating = $derived(session?.spectating ?? false);
	const gameOver = $derived(session?.hasView ? session.view.phase === 'over' : false);
	const inviting = $derived(!!session && !spectating && !session.opponentJoined && !gameOver);
	const connection = $derived(session?.connection ?? 'connecting');
	const offer = $derived(viewer ? rematchOffer(room, viewer, names) : null);
	/** A party's own link makes the room again if it closes, so it is the one to pass on. */
	const link = $derived(
		session ? (saved?.party ? `${location.origin}${resolve('/party/[id]', { id: saved.party })}` : inviteLink(location.origin, session.code)) : ''
	);
	const roomGame = $derived(gameInfo(room?.variant ?? 'field_tactics'));
	const absent = $derived.by(() => {
		const away = session?.abandon;
		if (!away || away.player === viewer) return null;
		return { name: names[away.player], left: formatClock(remaining(away.endsAt, tick)) };
	});

	const statusText = $derived.by(() => {
		if (!session) return null;
		if (connection === 'closed') return 'Disconnected';
		if (connection !== 'live') return 'Reconnecting…';
		if (inviting && session.view.phase === 'setup' && session.view.setup?.ready[viewer ?? 'south']) {
			return 'Ready. Waiting for your opponent to join';
		}
		return null;
	});

	function message(error: unknown): string {
		return error instanceof ApiError ? error.message : 'Something went wrong. Try again.';
	}

	/** A game access token for the signed-in player, or null to play by name. */
	async function bearer(): Promise<string | null> {
		if (!accounts) return null;
		try {
			return await seatToken(accounts);
		} catch (error) {
			// The name on screen was the account's; the player picks one before playing without it.
			const code = isSignedOut(error) ? 'signed_out' : 'sign_in_required';
			throw new ApiError(code, REASONS[code], 401);
		}
	}

	/** The socket's sign-in, which may run before the server's meta has loaded. */
	async function signIn(): Promise<string> {
		const client = accounts ?? accountsFor(meta ?? (await fetchMeta()));
		if (!client) throw new Error('this server does not sign players in');
		return client.getToken('game');
	}

	async function refreshMine() {
		const id = accountStore.account?.id;
		if (!accounts || !id) {
			mine = [];
			return;
		}
		let rooms: MyRoom[] = [];
		try {
			rooms = await myRooms(await accounts.getToken('game'));
		} catch {
			// signed out meanwhile, or not reachable: nothing to offer
		}
		if (accountStore.account?.id !== id) return;
		mine = rooms;
		const here = arriving && !busy && !session && rooms.find((entry) => entry.room.code === invited);
		// Only one room is saved, and a seat without an account cannot be found again without it.
		if (here && (!saved || saved.account)) rejoinMine(here);
	}

	function openSession(entry: SavedRoom) {
		arriving = false;
		session?.dispose();
		session = new OnlineSession({
			code: entry.code,
			token: entry.token,
			role: entry.role,
			signIn: entry.account ? signIn : undefined,
			persistent: !!entry.party,
			onForget: (reason) => {
				if (backToParty(reason)) return;
				forgetRoom();
				saved = null;
			}
		});
	}

	/** Sends a player whose party lobby is gone through the link again. False when there is no such thing to do. */
	function backToParty(reason: 'gone' | 'invalid'): boolean {
		const seat = saved;
		const how = comeback(seat, reason);
		if (!seat || !how) return false;
		lost = () => {
			lost = null;
			forgetRoom();
			const party = resolve('/party/[id]', { id: seat.party! });
			void goto(seat.game ? `${party}?game=${seat.game}` : party, {
				replaceState: true,
				state: { back: { name: seat.name, how, account: reason === 'invalid' && seat.account === true } }
			});
		};
		if (document.visibilityState === 'visible') lost();
		return true;
	}

	function enter(entered: Entered, role: Role) {
		const entry = saveEntered(entered, role, accountName ?? name.trim());
		if (!accountName) saveName(entry.name);
		saved = entry;
		openSession(entry);
	}

	function cleanName(): string | null {
		const trimmed = accountName ?? name.trim();
		if (trimmed === '') {
			failure = 'Enter a name so your opponent knows who they are playing.';
			return null;
		}
		return trimmed;
	}

	async function create() {
		if (busy) return;
		failure = null;
		roomFull = false;
		const who = cleanName();
		if (!who) return;
		busy = true;
		try {
			const entered = await createRoom({
				name: who,
				seat: 'random',
				variant: game,
				// Lateral movement is a Field Tactics option; classic Stratego has no rule options.
				rules: game === 'field_tactics' ? { lateral_movement: lateral } : undefined,
				timerSeconds: timer,
				hints,
				bearer: await bearer()
			});
			enter(entered, entered.seat ?? 'south');
		} catch (error) {
			failure = message(error);
		} finally {
			busy = false;
		}
	}

	async function join(watch = spectate) {
		if (busy) return;
		failure = null;
		roomFull = false;
		const code = parseInvite(joinText);
		if (!code) {
			failure = 'Enter the 5-character room code, or paste the invitation link.';
			return;
		}
		const who = cleanName();
		if (!who) return;
		busy = true;
		try {
			if (watch) {
				enter(await spectateRoom(code, who), 'spectator');
			} else {
				const entered = await joinRoom(code, who, undefined, await bearer());
				enter(entered, entered.seat ?? 'north');
			}
		} catch (error) {
			failure = message(error);
			roomFull = error instanceof ApiError && error.code === 'room_full';
		} finally {
			busy = false;
		}
	}

	async function resume() {
		if (!saved || busy) return;
		busy = true;
		failure = null;
		try {
			await lookUpRoom(saved.code);
			openSession(saved);
		} catch (error) {
			if (error instanceof ApiError && (error.status === 404 || error.code === 'room_not_found')) {
				forgetRoom();
				saved = null;
				failure = 'That room has closed, so there is nothing to rejoin.';
			} else {
				failure = message(error);
			}
		} finally {
			busy = false;
		}
	}

	function forget() {
		forgetRoom();
		saved = null;
	}

	/** Picks up a signed-in game from the account's list, wherever it was started. */
	function rejoinMine(entry: MyRoom) {
		const room: SavedRoom = { code: entry.room.code, token: '', role: entry.seat, name: accountName ?? name.trim(), account: true };
		saveRoom(room);
		saved = room;
		openSession(room);
	}

	async function loadMeta() {
		try {
			meta = await fetchMeta();
			metaFailed = false;
			void accountStore.load(meta).then(refreshMine);
		} catch {
			metaFailed = true;
		}
	}

	function backToLobby() {
		session?.dispose();
		session = null;
		confirmLeave = false;
		void refreshMine();
	}

	function leaveRoom() {
		lost = null;
		forgetRoom();
		saved = null;
		backToLobby();
	}

	function askToLeave() {
		if (!session || spectating || gameOver || !session.opponentJoined) leaveRoom();
		else confirmLeave = true;
	}

	/** The menu button: a game in progress stays saved so this device can rejoin it. */
	function exit() {
		const finished = gameOver || spectating || (session?.connection === 'closed' && session.closed?.reason !== 'sign_in');
		if (finished) forgetRoom();
		session?.dispose();
		session = null;
		void goto(resolve('/'));
	}

	async function copy(text: string, what: 'code' | 'link') {
		copyFailed = false;
		try {
			await navigator.clipboard.writeText(text);
			copied = what;
			if (copiedTimer) clearTimeout(copiedTimer);
			copiedTimer = setTimeout(() => (copied = null), 2000);
		} catch {
			copyFailed = true;
		}
	}

	async function share() {
		if (!session) return;
		try {
			await navigator.share({ title: roomGame.label, text: `Join my ${roomGame.label} game, room ${session.code}`, url: link });
		} catch {
			// the share sheet was dismissed
		}
	}

	function wake() {
		if (typeof document !== 'undefined' && document.visibilityState === 'visible') {
			if (lost) lost();
			else session?.nudge();
		}
	}

	// Remembers whether a party seat is still waiting for its game, for when the room closes.
	$effect(() => {
		if (!session?.hasView) return;
		const waiting = session.view.phase === 'setup';
		untrack(() => {
			if (!saved?.party || saved.code !== session?.code || (saved.waiting === waiting && !saved.rejoined)) return;
			saved = { ...saved, waiting, rejoined: undefined };
			saveRoom(saved);
		});
	});

	// Signing in or out in the header changes which games are this player's, and signing in is what
	// a seat kept for an account was waiting for.
	$effect(() => {
		const id = accountStore.account?.id;
		untrack(() => {
			void refreshMine();
			if (id && saved && session?.closed?.reason === 'sign_in') openSession(saved);
		});
	});

	$effect(() => {
		if (!session) return;
		const id = setInterval(() => (tick = performance.now()), 250);
		return () => clearInterval(id);
	});

	onMount(() => {
		loadEngine().then(
			() => (engine = 'ready'),
			() => (engine = 'failed')
		);
		void loadMeta();
		// A party room's own page connects at once: the socket keeps trying while a phone wakes up, and
		// it says so when the room is gone.
		if (saved?.party && invited === saved.code) openSession(saved);
		else if (saved && (!invited || invited === saved.code)) void resume();
	});

	onDestroy(() => {
		lost = null;
		session?.dispose();
		if (copiedTimer) clearTimeout(copiedTimer);
	});
</script>

<svelte:head>
	<title>Play with a friend · Stratego</title>
</svelte:head>

<svelte:window
	ononline={() => {
		online = true;
		wake();
	}}
	onoffline={() => {
		online = false;
		session?.offline();
	}}
/>
<svelte:document onvisibilitychange={wake} />

{#snippet seatExtra(player: Player)}
	{#if session}
		{@const here = presence(room, player)}
		{#if here === 'empty'}
			<span class="pill">Not joined yet</span>
		{:else if here === 'offline'}
			<span class="pill off">Offline</span>
		{/if}
		{#if session.clock?.player === player}
			{@const left = remaining(session.clock.endsAt, tick)}
			<span class="pill clock" class:low={left < 10_000} role="timer">{formatClock(left)}</span>
		{/if}
	{/if}
{/snippet}

{#snippet signInLink()}
	{#if accounts}<a href={accounts.loginUrl()}>Sign in</a>{/if}
{/snippet}

{#snippet roomBar()}
	{#if session}
		<section class="roombar" aria-label="Room">
			<div class="row">
				<span class="label">{spectating ? 'Watching room' : 'Room'}</span>
				<code class="code">{session.code}</code>
				<span class="pill game">{roomGame.label}</span>
				{#if !spectating}
					<button type="button" onclick={() => copy(session!.code, 'code')}>{copied === 'code' ? 'Copied' : 'Copy code'}</button>
					<button type="button" onclick={() => copy(link, 'link')}>{copied === 'link' ? 'Copied' : 'Copy invite link'}</button>
					{#if canShare}<button type="button" onclick={share}>Share</button>{/if}
				{/if}
				<button type="button" class="leave" onclick={askToLeave}>Leave room</button>
			</div>
			{#if copyFailed}<p class="hint" role="status">Copying is blocked here. Select the link below and copy it by hand.</p>{/if}

			{#if inviting}
				<div class="invite">
					<p>
						<strong>Invite your opponent.</strong> Send them the code or this link; they do not need an account.
					</p>
					<input type="text" readonly value={link} aria-label="Invitation link" onfocus={(event) => event.currentTarget.select()} />
				</div>
			{/if}

			{#if connection === 'closed'}
				<p class="alert" role="alert">
					{session.closed?.message ?? 'The connection was closed.'}
					{#if session.closed?.reason === 'sign_in'}{@render signInLink()}{/if}
					<button type="button" onclick={backToLobby}>Back to the lobby</button>
				</p>
			{:else if connection !== 'live'}
				<p class="alert" role="status">
					Reconnecting… The board may be out of date, and moves cannot be made until you are back.
					<button type="button" onclick={() => session?.nudge()}>Try now</button>
				</p>
			{:else if absent}
				<p class="alert" role="status">{absent.name} has disconnected. Their game is forfeited in {absent.left} unless they return.</p>
			{/if}
			{#if !online}<p class="alert" role="status">You are offline. Online games need a connection.</p>{/if}
		</section>
	{/if}
{/snippet}

{#if session && session.hasView && engine === 'ready'}
	<GameScreen
		{session}
		onexit={exit}
		onrematch={viewer && offer ? () => session?.rematch(offer.vote) : null}
		rematchLabel={offer?.label ?? 'Rematch'}
		rematchNote={offer?.note ?? null}
		{statusText}
		banner={roomBar}
		stripExtra={seatExtra}
		replayRef={session.localRef}
		historyRef={session.historyRef}
	/>
{:else if session}
	<main class="new">
		<h1>Room {session.code}</h1>
		{#if connection === 'closed'}
			<p class="error" role="alert">
				{session.closed?.message ?? 'The connection was closed.'}
				{#if session.closed?.reason === 'sign_in'}{@render signInLink()}{/if}
			</p>
			<button type="button" class="start" onclick={backToLobby}>Back to the lobby</button>
		{:else if engine === 'failed'}
			<p class="error" role="alert">The game engine could not be loaded. Check your connection and reload the page.</p>
			<button type="button" class="start" onclick={() => location.reload()}>Reload</button>
		{:else}
			<p class="hint" role="status">
				{session.hasView ? 'Loading the game…' : `Connecting${session.attempts > 0 ? `… attempt ${session.attempts + 1}` : '…'}`}
			</p>
			<button type="button" class="plain" onclick={backToLobby}>Cancel</button>
		{/if}
	</main>
{:else}
	<main class="new">
		<a class="back" href={resolve('/')}>← Menu</a>
		<h1>Play with a friend</h1>
		<p class="lede">
			Make a private room, then send your friend the code or the link. No account is needed, and these games are not rated.
			{#if nobody}{@render signInLink()} to keep your games in your history.{/if}
		</p>

		{#if !online}
			<p class="notice" role="status">You are offline. Online games need a connection, but the computer and pass-and-play still work.</p>
		{:else if metaFailed}
			<p class="notice" role="status">
				Cannot reach the game server right now.
				<button type="button" class="plain" onclick={loadMeta}>Check again</button>
			</p>
		{/if}

		{#if saved}
			<section class="resume" aria-label="Your last room">
				<div>
					<strong>Your game in room <code>{saved.code}</code></strong>
					<span>
						{saved.account && nobody ? 'It is kept for your account. Sign in to get back to it.' : 'You can pick up where you left off.'}
					</span>
				</div>
				<div class="row">
					{#if saved.account && nobody}{@render signInLink()}{/if}
					<button type="button" class="start small" onclick={resume} disabled={busy}>Rejoin</button>
					<button type="button" class="plain" onclick={forget}>Forget it</button>
				</div>
			</section>
		{/if}

		{#each mine.filter((entry) => entry.room.code !== saved?.code && entry.room.phase !== 'over') as entry (entry.room.code)}
			<section class="resume" aria-label={`Your game in room ${entry.room.code}`}>
				<div>
					<strong>Your game in room <code>{entry.room.code}</code></strong>
					<span>{gameInfo(entry.room.variant ?? 'field_tactics').label} · saved to your account.</span>
				</div>
				<div class="row">
					<button type="button" class="start small" onclick={() => rejoinMine(entry)} disabled={busy}>Rejoin</button>
				</div>
			</section>
		{/each}

		{#if !accountName}
			<fieldset class="who">
				<legend>Your name</legend>
				<input
					type="text"
					bind:value={name}
					maxlength={maxName}
					autocomplete="nickname"
					autocapitalize="words"
					spellcheck="false"
					aria-label="Your name"
					placeholder="What should your opponent call you?"
				/>
			</fieldset>
		{/if}

		<form
			class="block"
			onsubmit={(event) => {
				event.preventDefault();
				void create();
			}}
		>
			<h2>Create a room</h2>
			<GamePicker value={game} onchange={(next) => (game = next)} />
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
				</fieldset>
			{/if}
			<fieldset>
				<legend>Turn timer</legend>
				<div class="row">
					{#each timers as option (option ?? 'none')}
						<label class="chip" class:on={timer === option}>
							<input type="radio" name="timer" value={option} bind:group={timer} />
							{option === null ? 'None' : shortTimer(option)}
						</label>
					{/each}
				</div>
				<p class="hint">
					{timer === null ? 'Take as long as you like.' : `${timerLabel(timer)}. If your time runs out, you lose the game.`}
				</p>
			</fieldset>
			<fieldset>
				<legend>Beginner hints</legend>
				<label class="chip" class:on={hints}>
					<input type="checkbox" name="hints" bind:checked={hints} />
					Show what hidden pieces could be
				</label>
				<p class="hint">
					Each hidden enemy piece shows what it could still be, worked out only from what you have seen. Set now for the whole
					game; games with hints are never rated.
				</p>
			</fieldset>			<button type="submit" class="start" disabled={busy}>{busy ? 'Working…' : 'Create room'}</button>
		</form>

		<form
			class="block"
			onsubmit={(event) => {
				event.preventDefault();
				void join();
			}}
		>
			<h2>Join a room</h2>
			<label class="field">
				<span>Room code or invitation link</span>
				<input
					type="text"
					bind:value={joinText}
					autocapitalize="characters"
					autocomplete="off"
					spellcheck="false"
					inputmode="text"
					placeholder="K7QXD"
				/>
			</label>
			<label class="check">
				<input type="checkbox" bind:checked={spectate} />
				Watch instead of playing
			</label>
			<button type="submit" class="start" disabled={busy}>{busy ? 'Working…' : spectate ? 'Watch room' : 'Join room'}</button>
		</form>

		{#if failure}
			<p class="error" role="alert">
				{failure}
				{#if roomFull}
					{#if nobody}If one of them is yours, {@render signInLink()}.{/if}
					<button type="button" class="plain" onclick={() => void join(true)}>Watch it instead</button>
				{/if}
			</p>
		{/if}
	</main>
{/if}

<Modal open={confirmLeave} title="Leave this room?" onclose={() => (confirmLeave = false)}>
	<p class="confirm">
		Your game is still going. If you leave, your opponent is told you have gone
		{#if meta}and you forfeit after {meta.limits.abandon_secs} seconds{:else}and you forfeit if you do not return in time{/if}.
	</p>
	<div class="row">
		<button type="button" class="plain" onclick={() => (confirmLeave = false)}>Stay</button>
		<button type="button" class="start small danger" onclick={leaveRoom}>Leave room</button>
	</div>
</Modal>

<style>
	.new {
		max-width: 34rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
		display: grid;
		gap: 1rem;
	}

	.back {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		color: var(--muted);
		text-decoration: none;
	}

	h1 {
		margin: 0;
		font-size: 1.6rem;
	}

	h2 {
		margin: 0;
		font-size: 1.05rem;
	}

	.lede {
		margin: 0;
		color: var(--muted);
	}

	.block,
	.who,
	.resume {
		display: grid;
		gap: 0.8rem;
		padding: 0.9rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.block fieldset,
	.who {
		margin: 0;
		min-width: 0;
	}

	.block fieldset {
		padding: 0.6rem 0.75rem 0.75rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel-2);
	}

	legend {
		padding: 0 0.3rem;
		color: var(--muted);
		font-size: 0.78rem;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
	}

	.row {
		display: flex;
		flex-wrap: wrap;
		gap: 0.4rem;
		align-items: center;
	}

	.chip {
		display: inline-flex;
		align-items: center;
		min-height: 2.6rem;
		padding: 0 0.95rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--panel);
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

	.field {
		display: grid;
		gap: 0.3rem;
		color: var(--muted);
		font-size: 0.85rem;
	}

	input[type='text'] {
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

	input[type='text']:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}

	.check {
		display: flex;
		align-items: center;
		gap: 0.5rem;
		min-height: 2.4rem;
	}

	.check input {
		width: 1.2rem;
		height: 1.2rem;
	}

	.hint {
		margin: 0.5rem 0 0;
		color: var(--muted);
		font-size: 0.88rem;
	}

	.resume {
		border-color: var(--accent);
	}

	.resume span {
		display: block;
		color: var(--muted);
		font-size: 0.88rem;
	}

	.notice,
	.error {
		margin: 0;
		padding: 0.6rem 0.8rem;
		border-radius: 10px;
		font-size: 0.92rem;
	}

	.notice {
		border: 1px solid var(--line);
		background: var(--panel);
		color: var(--muted);
	}

	.error {
		border: 1px solid #7a2d2d;
		background: #2a1414;
		color: #f3a8a8;
	}

	button {
		font: inherit;
	}

	.start {
		min-height: 3rem;
		padding: 0 1.2rem;
		border: 0;
		border-radius: 10px;
		background: var(--accent);
		color: #1b1405;
		font-weight: 750;
		cursor: pointer;
	}

	.start.small {
		min-height: 2.5rem;
	}

	.start.danger {
		background: #c0504d;
		color: #fff;
	}

	.start:disabled {
		opacity: 0.6;
		cursor: default;
	}

	.plain {
		min-height: 2.5rem;
		padding: 0 0.9rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--text);
		cursor: pointer;
	}

	.confirm {
		margin: 0 0 1rem;
	}

	.roombar {
		display: grid;
		gap: 0.5rem;
		margin: 0.5rem auto 0;
		padding: 0.55rem 0.75rem;
		max-width: 60rem;
		width: calc(100% - 1.5rem);
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
		box-sizing: border-box;
	}

	.roombar .row button {
		min-height: 2.2rem;
		padding: 0 0.7rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 0.85rem;
		cursor: pointer;
	}

	.roombar .leave {
		margin-left: auto;
	}

	.label {
		color: var(--muted);
		font-size: 0.82rem;
	}

	.code {
		padding: 0.1rem 0.5rem;
		border-radius: 6px;
		background: var(--panel-2);
		font-size: 1.05rem;
		font-weight: 750;
		letter-spacing: 0.14em;
	}

	.invite {
		display: grid;
		gap: 0.4rem;
	}

	.invite p {
		margin: 0;
		font-size: 0.9rem;
	}

	.alert {
		margin: 0;
		padding: 0.45rem 0.65rem;
		border: 1px solid #7a4a2d;
		border-radius: 8px;
		background: #2a1c14;
		color: #f3c9a8;
		font-size: 0.88rem;
	}

	.alert button {
		margin-left: 0.4rem;
		min-height: 2rem;
		padding: 0 0.6rem;
		border: 1px solid #7a4a2d;
		border-radius: 8px;
		background: transparent;
		color: inherit;
		cursor: pointer;
	}

	.pill {
		padding: 0.05rem 0.5rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		color: var(--muted);
		font-size: 0.78rem;
	}

	.pill.off {
		border-color: #7a4a2d;
		color: #f3c9a8;
	}

	.pill.clock {
		border-color: var(--accent);
		color: var(--accent);
		font-variant-numeric: tabular-nums;
	}

	.pill.clock.low {
		border-color: #c0504d;
		color: #f3a8a8;
	}
</style>
