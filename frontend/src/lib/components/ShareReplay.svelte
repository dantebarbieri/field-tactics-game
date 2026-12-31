<script lang="ts">
	import { replayLink, ReplayShareError, type ReplayLink } from '@danteb/accounts-client/replay-share';
	import { accountStore } from '#lib/online/account.svelte.ts';
	import { isSignedOut } from '#lib/online/accounts.ts';

	/** The server's id of a finished online game. Nothing is shown to someone who cannot share it. */
	let { localRef }: { localRef: string } = $props();

	const RETRY_MS = 10_000;
	const GAME = 'stratego';

	let button = $state<HTMLButtonElement | null>(null);
	/** `null`: not shared yet. `undefined`: cannot be, or not known. */
	let link = $state.raw<ReplayLink | undefined>(undefined);
	/** Loaded before the button shows: iPhones copy and share only straight from a tap. */
	let dialog = $state.raw<typeof import('@danteb/accounts-client/share-dialog') | null>(null);
	let open = $state(false);
	const accountId = $derived(accountStore.account?.id);

	$effect(() => {
		void accountStore.load();
	});

	$effect(() => {
		const client = accountStore.client;
		const ref = localRef;
		link = undefined;
		if (!client || !accountId) return;
		let current = true;
		let timer: ReturnType<typeof setTimeout> | undefined;
		const ask = async () => {
			try {
				let found: ReplayLink | undefined;
				try {
					found = await replayLink({ game: GAME, localRef: ref, token: await client.getToken('game') });
				} catch (error) {
					if (!(error instanceof ReplayShareError) || error.status !== 401) throw error;
					found = await replayLink({ game: GAME, localRef: ref, token: await client.getToken('game', true) });
				}
				const loaded = found === undefined ? null : await import('@danteb/accounts-client/share-dialog');
				if (!current) return;
				dialog = loaded;
				link = found;
			} catch (error) {
				// Without an answer there is no telling whether the button would work.
				if (current && !isSignedOut(error)) timer = setTimeout(ask, RETRY_MS);
			}
		};
		void ask();
		return () => {
			current = false;
			clearTimeout(timer);
		};
	});

	function share() {
		const client = accountStore.client;
		if (!client || !dialog || open) return;
		open = true;
		void dialog
			.openShareDialog({
				game: GAME,
				localRef,
				title: 'Stratego replay',
				opener: button,
				getToken: (force) => client.getToken('game', force),
				guest: accountStore.account?.kind === 'guest',
				link,
				onChange: (now) => (link = now)
			})
			.then(() => (open = false));
	}
</script>

{#if (link !== undefined || open) && dialog}
	<button type="button" bind:this={button} onclick={share}>Share replay</button>
{/if}

<style>
	button {
		min-height: 2.75rem;
		padding: 0 1.1rem;
		border: 1px solid var(--line);
		border-radius: 10px;
		background: var(--panel-2);
		color: var(--text);
		cursor: pointer;
		font-weight: 650;
	}
</style>
