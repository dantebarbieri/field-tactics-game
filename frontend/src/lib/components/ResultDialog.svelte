<script lang="ts">
	import type { BotSeats } from '#lib/bots.ts';
	import type { GameRecord, Player, Variant } from '#lib/engine/types.ts';
	import GameReview from '../replay/GameReview.svelte';
	import type { ResultText } from '#lib/play/result.ts';
	import type { SessionNames } from '#lib/play/types.ts';
	import BotBadge from './BotBadge.svelte';
	import Modal from './Modal.svelte';
	import ShareReplay from './ShareReplay.svelte';

	let {
		open,
		record,
		historyRef,
		text,
		names,
		bots,
		viewer,
		game,
		onreview,
		onrematch,
		rematchLabel = 'Play again',
		note = null,
		onreplay = null,
		shareRef = null,
		onexit
	}: {
		open: boolean;
		record: GameRecord | null;
		historyRef: string | null;
		text: ResultText;
		names: SessionNames;
		bots: BotSeats;
		viewer: Player | null;
		game: Variant;
		/** Closes the dialog and leaves the finished board, now face-up, on screen. */
		onreview: () => void;
		onrematch?: (() => void) | null;
		rematchLabel?: string;
		/** Who has asked for a rematch, when it is a vote between two people. */
		note?: string | null;
		/** Opens the whole game, move by move, on the replay page. */
		onreplay?: (() => void) | null;
		/** The server's id for this game, for a player who may share its replay. */
		shareRef?: string | null;
		onexit: () => void;
	} = $props();

	const seats = $derived<Player[]>(viewer === 'north' ? ['north', 'south'] : ['south', 'north']);
</script>

{#snippet who(seat: Player)}
	{@const bot = bots[seat]}
	<span class="who">{seat === viewer ? 'You' : names[seat]}{#if bot}<BotBadge name={names[seat]} {bot} {game} />{/if}</span>
{/snippet}

<Modal {open} title="Game over" onclose={onreview}>
	<div class="result" data-outcome={text.outcome ?? 'none'}>
		<p class="headline">{text.headline}</p>
		<p class="reason">{text.reason}</p>
		{#if bots.south || bots.north}
			<p class="players">{@render who(seats[0])} vs {@render who(seats[1])}</p>
		{/if}
		<p class="note">Every piece is now face-up on the board so you can look back over the game.</p>
		{#if note}<p class="note" role="status">{note}</p>{/if}
		{#if record}
			{#key record}<GameReview {record} {names} initial={viewer} owner={viewer} {historyRef} />{/key}
		{/if}
		<div class="actions">
			<button type="button" class="ghost" onclick={onreview}>Review the board</button>
			{#if onreplay}<button type="button" class="ghost" onclick={onreplay}>Step through the game</button>{/if}
			{#if shareRef}<ShareReplay localRef={shareRef} />{/if}
			{#if onrematch}<button type="button" class="primary" onclick={onrematch}>{rematchLabel}</button>{/if}
			<button type="button" class="ghost" onclick={onexit}>Menu</button>
		</div>
	</div>
</Modal>

<style>
	.result {
		display: grid;
		gap: 0.5rem;
		text-align: center;
	}

	p {
		margin: 0;
	}

	.headline {
		font-size: 1.6rem;
		font-weight: 750;
	}

	[data-outcome='win'] .headline {
		color: #8fd694;
	}

	[data-outcome='loss'] .headline {
		color: #f0a29a;
	}

	.reason {
		color: var(--text);
	}

	.players {
		font-size: 0.92rem;
	}

	.who {
		display: inline-flex;
		align-items: center;
		gap: 0.4rem;
	}

	.note {
		color: var(--muted);
		font-size: 0.88rem;
	}

	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		justify-content: center;
		margin-top: 0.8rem;
	}

	button {
		min-height: 2.8rem;
		padding: 0 1.1rem;
		border-radius: 10px;
		cursor: pointer;
		font-weight: 650;
	}

	.primary {
		border: 0;
		background: var(--accent);
		color: #1b1405;
	}

	.ghost {
		border: 1px solid var(--line);
		background: var(--panel-2);
		color: var(--text);
	}
</style>
