<script lang="ts">
	import { paintFor } from '#lib/colors.ts';
	import { colors } from '#lib/colors.svelte.ts';
	import type { PieceKind, Player, Variant } from '#lib/engine/types.ts';
	import { pieceName } from '#lib/pieces.ts';
	import type { LogEntry } from '#lib/play/history.ts';
	import { TEAM } from '#lib/themes.ts';
	import RankIcon from './RankIcon.svelte';

	let { entry, game, viewer, current, onclick }: {
		entry: LogEntry;
		game: Variant;
		viewer: Player | null;
		current: boolean;
		onclick: () => void;
	} = $props();

	const marks = { won: '✓', lost: '✗', traded: '=' };
	let button: HTMLButtonElement;
	let tip = $state<DOMRect | null>(null);
	const hide = () => (tip = null);

	// The list scrolls, so place the description outside its clipping rectangle.
	$effect(() => {
		if (!tip) return;
		const scrolled = () => {
			// Focusing a row may have scrolled it into view just before its focus event.
			const rect = button.getBoundingClientRect();
			if (rect.top !== tip?.top || rect.left !== tip.left) hide();
		};
		window.addEventListener('scroll', scrolled, true);
		window.addEventListener('resize', hide);
		return () => {
			window.removeEventListener('scroll', scrolled, true);
			window.removeEventListener('resize', hide);
		};
	});
</script>

{#snippet token(owner: Player, kind: PieceKind | null)}
	{@const team = TEAM[paintFor(owner, viewer, colors.mode, game)]}
	<span class="symbol" style:background={team.main} title={pieceName(kind)}>
		{#if kind}<RankIcon {kind} size={23} />{:else}?{/if}
	</span>
{/snippet}

<button
	bind:this={button}
	type="button"
	aria-current={current ? 'step' : undefined}
	aria-label={`Move ${entry.ply}. ${entry.route}. ${entry.text}`}
	onpointerenter={(event) => { if (event.pointerType !== 'touch') tip = event.currentTarget.getBoundingClientRect(); }}
	onpointerleave={hide}
	onfocus={(event) => (tip = event.currentTarget.getBoundingClientRect())}
	onblur={hide}
	onkeydown={(event) => { if (event.key === 'Escape') hide(); }}
	{onclick}
>
	<span class="n">{entry.ply}.</span>
	{@render token(entry.mover, entry.kind)}
	<span class="route">{entry.route}</span>
	{#if entry.defender && entry.result}
		{@render token(entry.defender.owner, entry.defender.kind)}
		<span class={entry.result}>{marks[entry.result]}</span>
	{/if}
	{#if tip}
		<span class="tip" class:below={tip.top < 90} aria-hidden="true" style:--center={`${tip.left + tip.width / 2}px`} style:top={`${tip.top < 90 ? tip.bottom : tip.top}px`}>{entry.text}</span>
	{/if}
</button>

<style>
	button {
		display: flex;
		align-items: center;
		gap: 0.3rem;
		width: 100%;
		min-height: 2.35rem;
		padding: 0.2rem 0.35rem;
		border: 1px solid transparent;
		border-radius: 7px;
		background: none;
		color: var(--text);
		font-size: 0.85rem;
		font-weight: 650;
		cursor: pointer;
	}

	button:hover, button[aria-current] { background: var(--panel-2); }
	button[aria-current] { border-color: var(--accent); }
	button:focus-visible { outline-offset: -2px; }
	.n { min-width: 3.5ch; color: var(--muted); font-weight: 400; font-variant-numeric: tabular-nums; text-align: right; }
	.route { font: 600 0.88rem ui-monospace, monospace; white-space: nowrap; }
	.won { color: #92dfb0; }
	.lost { color: #ff9f94; }
	.traded { color: var(--accent); }

	.symbol {
		display: grid;
		place-items: center;
		width: 24px;
		height: 24px;
		flex: none;
		border-radius: 6px;
		color: white;
		box-shadow: inset 0 0 0 1px #ffffff30;
	}

	.tip {
		position: fixed;
		z-index: 10;
		width: max-content;
		max-width: min(17rem, 90vw);
		box-sizing: border-box;
		left: clamp(min(9rem, 50vw), var(--center), max(50vw, 100vw - 9rem));
		translate: -50% calc(-100% - 4px);
		padding: 0.35rem 0.6rem;
		background: #0a0e13;
		border: 1px solid var(--line);
		border-radius: 8px;
		font-weight: 450;
		pointer-events: none;
	}
	.tip.below { translate: -50% 4px; }

	@media (pointer: coarse) {
		button { min-height: 2.75rem; }
	}
</style>
