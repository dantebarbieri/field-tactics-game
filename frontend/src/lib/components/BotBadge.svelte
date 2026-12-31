<script module lang="ts">
	let closeCurrent: (() => void) | null = null;

	/** Closes the open bubble, if any: only one shows at a time, and never under a dialog. */
	export function closeBotBubble() {
		closeCurrent?.();
	}
</script>

<script lang="ts">
	import { onDestroy } from 'svelte';
	import { botLevel, type BotKind } from '#lib/bots.ts';
	import type { Variant } from '#lib/engine/types.ts';
	import { HoverIntent } from '#lib/hoverIntent.ts';

	let { name, bot, game }: { name: string; bot: BotKind; game: Variant } = $props();

	const MARGIN = 8;
	/** Clears the part of the tap area that reaches past the badge. */
	const GAP = 14;
	const LEAVE_MS = 150;

	const uid = $props.id();
	const level = $derived(botLevel(game, bot));
	let open = $state(false);
	/** Opened or kept by a press, so moving the mouse away does not close it. */
	let pinned = false;
	let button = $state<HTMLButtonElement>();
	let bubble = $state<HTMLSpanElement>();
	let leaving: ReturnType<typeof setTimeout> | undefined;
	const hover = new HoverIntent();

	function show(pin: boolean) {
		clearTimeout(leaving);
		if (!open) {
			closeCurrent?.();
			closeCurrent = close;
			open = true;
			pinned = false;
		}
		pinned ||= pin;
	}

	function close() {
		clearTimeout(leaving);
		if (closeCurrent === close) closeCurrent = null;
		hover.closed();
		open = false;
	}

	onDestroy(close);

	function press() {
		if (open && pinned) close();
		else show(true);
	}

	function enter(event: PointerEvent) {
		hover.entered();
		if (event.pointerType === 'mouse') clearTimeout(leaving);
	}

	function move(event: PointerEvent) {
		if (!open && hover.opens(event)) show(false);
	}

	// A short wait lets the mouse cross from the badge to the bubble.
	function leave(event: PointerEvent) {
		if (event.pointerType !== 'mouse' || pinned) return;
		clearTimeout(leaving);
		leaving = setTimeout(close, LEAVE_MS);
	}

	$effect(() => {
		if (!open || !button || !bubble) return;
		const badge = button;
		const box = bubble;
		// The top layer keeps it above dialogs and outside every scrolling or faded area.
		box.showPopover?.();
		const at = badge.getBoundingClientRect();
		const width = document.documentElement.clientWidth;
		const above = at.top - box.offsetHeight - GAP;
		box.style.left = `${Math.max(MARGIN, Math.min(at.left, width - box.offsetWidth - MARGIN))}px`;
		box.style.top = `${above >= MARGIN ? above : at.bottom + GAP}px`;

		const outside = (event: Event) => {
			const target = event.target as Node;
			if (!badge.contains(target) && !box.contains(target)) close();
		};
		const scrolled = (event: Event) => {
			if ((event.target as Node).contains(badge)) close();
		};
		// Escape closes the bubble alone, not the dialog or selection behind it.
		const escape = (event: KeyboardEvent) => {
			if (event.key !== 'Escape') return;
			event.preventDefault();
			event.stopPropagation();
			close();
		};
		window.addEventListener('pointerdown', outside, true);
		window.addEventListener('scroll', scrolled, true);
		window.addEventListener('keydown', escape, true);
		window.addEventListener('resize', close);
		return () => {
			window.removeEventListener('pointerdown', outside, true);
			window.removeEventListener('scroll', scrolled, true);
			window.removeEventListener('keydown', escape, true);
			window.removeEventListener('resize', close);
			if (box.isConnected) box.hidePopover?.();
		};
	});
</script>

<button
	bind:this={button}
	type="button"
	class="badge"
	aria-label={level ? `${name} is a bot: ${level.label}` : `${name} is a bot`}
	aria-expanded={open}
	aria-controls={`${uid}-bubble`}
	aria-describedby={open ? `${uid}-bubble` : undefined}
	onclick={press}
	onpointerenter={enter}
	onpointermove={move}
	onpointerleave={leave}
	onblur={close}>Bot</button
><span
	bind:this={bubble}
	id={`${uid}-bubble`}
	class="bubble"
	class:open
	popover="manual"
	role="note"
	onpointerenter={enter}
	onpointerleave={leave}
	><strong>{level?.label ?? 'Strength not recorded'}</strong>{#if level}<span>{level.blurb}</span>{/if}</span
>

<style>
	.badge {
		position: relative;
		flex: none;
		padding: 0.05rem 0.4rem;
		border: 1px solid var(--muted);
		border-radius: 6px;
		background: var(--panel-2);
		color: var(--text);
		font-size: 0.75rem;
		font-weight: 700;
		line-height: 1.4;
		vertical-align: middle;
		cursor: pointer;
		-webkit-tap-highlight-color: transparent;
	}

	/* The badge looks small; the area that takes a tap is 44 by 44. */
	.badge::before {
		content: '';
		position: absolute;
		top: 50%;
		left: 50%;
		width: max(100%, 44px);
		height: 44px;
		transform: translate(-50%, -50%);
	}

	.badge:hover,
	.badge[aria-expanded='true'] {
		border-color: var(--accent);
	}

	.bubble {
		position: fixed;
		inset: auto;
		z-index: 60;
		box-sizing: border-box;
		width: max-content;
		max-width: min(16rem, calc(100vw - 16px));
		margin: 0;
		padding: 0.55rem 0.75rem;
		border: 1px solid var(--accent);
		border-radius: 10px;
		background: var(--panel);
		color: var(--text);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.5);
		font-size: 0.88rem;
		font-weight: 400;
		line-height: 1.4;
		text-align: left;
		white-space: normal;
	}

	/* Also hides it in browsers without popovers. */
	.bubble:not(.open) {
		display: none;
	}

	.bubble > * {
		display: block;
	}
</style>
