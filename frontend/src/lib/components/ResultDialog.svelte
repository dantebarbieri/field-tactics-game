<script lang="ts">
	import type { ResultText } from '#lib/play/result.ts';
	import Modal from './Modal.svelte';

	let {
		open,
		text,
		onreview,
		onrematch,
		rematchLabel = 'Play again',
		note = null,
		onreplay = null,
		onexit
	}: {
		open: boolean;
		text: ResultText;
		/** Closes the dialog and leaves the finished board, now face-up, on screen. */
		onreview: () => void;
		onrematch?: (() => void) | null;
		rematchLabel?: string;
		/** Who has asked for a rematch, when it is a vote between two people. */
		note?: string | null;
		/** Opens the whole game, move by move, on the replay page. */
		onreplay?: (() => void) | null;
		onexit: () => void;
	} = $props();
</script>

<Modal {open} title="Game over" onclose={onreview}>
	<div class="result" data-outcome={text.outcome ?? 'none'}>
		<p class="headline">{text.headline}</p>
		<p class="reason">{text.reason}</p>
		<p class="note">Every piece is now face-up on the board so you can look back over the game.</p>
		{#if note}<p class="note" role="status">{note}</p>{/if}
		<div class="actions">
			<button type="button" class="ghost" onclick={onreview}>Review the board</button>
			{#if onreplay}<button type="button" class="ghost" onclick={onreplay}>Step through the game</button>{/if}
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
