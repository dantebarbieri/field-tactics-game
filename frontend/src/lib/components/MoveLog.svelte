<script lang="ts">
	import type { Player } from '#lib/engine/types.ts';
	import type { LogEntry } from '#lib/play/history.ts';

	let {
		entries,
		at,
		onpick,
		color,
		title = 'Moves'
	}: {
		entries: readonly LogEntry[];
		/** The position on show: how many moves have been played in it. */
		at: number;
		/** Show the position after this many moves. Looking back never changes the game. */
		onpick: (ply: number) => void;
		/** The army color of a seat, for the dot beside each move. */
		color: (player: Player) => string;
		title?: string;
	} = $props();

	const latest = $derived(entries.length);
	let list = $state<HTMLOListElement>();

	// Keeps the move on show in sight as the game goes on or the viewer steps through it.
	$effect(() => {
		const item = list?.querySelector<HTMLElement>(`[data-ply="${at}"]`);
		if (item && list) {
			const top = item.offsetTop - list.offsetTop;
			if (top < list.scrollTop || top + item.offsetHeight > list.scrollTop + list.clientHeight) {
				list.scrollTop = top - list.clientHeight / 2;
			}
		}
	});

	function key(event: KeyboardEvent) {
		const step: Record<string, number> = { ArrowLeft: at - 1, ArrowUp: at - 1, ArrowRight: at + 1, ArrowDown: at + 1, Home: 0, End: latest };
		const next = step[event.key];
		if (next === undefined) return;
		event.preventDefault();
		onpick(Math.max(0, Math.min(latest, next)));
	}
</script>

<section class="log" aria-label="Move list">
	<div class="head">
		<h3>{title}</h3>
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<div class="nav" role="toolbar" aria-label="Step through the moves" tabindex="-1" onkeydown={key}>
			<button type="button" onclick={() => onpick(0)} disabled={at === 0} aria-label="First position" title="First position">⏮</button>
			<button type="button" onclick={() => onpick(at - 1)} disabled={at === 0} aria-label="Previous move" title="Previous move">◀</button>
			<button type="button" onclick={() => onpick(at + 1)} disabled={at >= latest} aria-label="Next move" title="Next move">▶</button>
			<button type="button" onclick={() => onpick(latest)} disabled={at >= latest} aria-label="Latest move" title="Latest move">⏭</button>
		</div>
	</div>
	{#if entries.length === 0}
		<p class="none">No moves yet.</p>
	{:else}
		<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
		<ol bind:this={list} onkeydown={key}>
			{#each entries as entry (entry.ply)}
				<li data-ply={entry.ply}>
					<button
						type="button"
						class:on={entry.ply === at}
						class:fight={entry.result !== null}
						aria-current={entry.ply === at ? 'step' : undefined}
						title={entry.text}
						onclick={() => onpick(entry.ply)}
					>
						<span class="n">{entry.ply}.</span>
						<span class="dot" style={`background: ${color(entry.mover)}`} aria-hidden="true"></span>
						<span class="move">{entry.short}</span>
						<span class="sr-only">{entry.text}</span>
					</button>
				</li>
			{/each}
		</ol>
	{/if}
</section>

<style>
	.log {
		min-width: 0;
		padding: 0.5rem 0.6rem 0.6rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
	}

	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 0.5rem;
		margin-bottom: 0.35rem;
	}

	h3 {
		margin: 0;
		font-size: 0.78rem;
		font-weight: 700;
		text-transform: uppercase;
		letter-spacing: 0.08em;
		color: var(--muted);
	}

	.nav {
		display: flex;
		gap: 0.25rem;
	}

	.nav button {
		min-width: 2.25rem;
		min-height: 2.25rem;
		padding: 0 0.4rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 0.85rem;
		cursor: pointer;
	}

	.nav button:disabled {
		opacity: 0.4;
		cursor: default;
	}

	ol {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(10.5rem, 1fr));
		gap: 2px 0.4rem;
		max-height: 11rem;
		margin: 0;
		padding: 0;
		overflow-y: auto;
		list-style: none;
		position: relative;
	}

	ol button {
		display: flex;
		align-items: center;
		gap: 0.35rem;
		width: 100%;
		min-height: 1.9rem;
		padding: 0 0.4rem;
		border: 1px solid transparent;
		border-radius: 6px;
		background: none;
		color: var(--text);
		font-size: 0.82rem;
		text-align: left;
		cursor: pointer;
	}

	ol button:hover {
		background: var(--panel-2);
	}

	ol button.on {
		border-color: var(--accent);
		background: var(--panel-2);
	}

	.fight .move {
		font-weight: 650;
	}

	.n {
		min-width: 1.8rem;
		color: var(--muted);
		font-variant-numeric: tabular-nums;
	}

	.dot {
		flex: none;
		width: 0.55rem;
		height: 0.55rem;
		border-radius: 50%;
	}

	.move {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}

	.none {
		margin: 0;
		color: var(--muted);
		font-size: 0.82rem;
	}
</style>
