<script lang="ts">
	import type { Snippet } from 'svelte';
	import { closeBotBubble } from './BotBadge.svelte';

	let {
		open,
		title,
		onclose,
		children,
		wide = false
	}: {
		open: boolean;
		title: string;
		onclose: () => void;
		children: Snippet;
		wide?: boolean;
	} = $props();

	const uid = $props.id();
	let dialog = $state<HTMLDialogElement>();
	let opener: Element | null = null;

	// The native <dialog> traps focus, makes the page behind inert and closes on Escape.
	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) {
			opener = document.activeElement;
			closeBotBubble();
			dialog.showModal();
		} else if (!open && dialog.open) {
			dialog.close();
		}
	});

	function closed() {
		if (opener instanceof HTMLElement) opener.focus();
		opener = null;
		if (open) onclose();
	}

	function backdrop(event: MouseEvent) {
		if (event.target === dialog) onclose();
	}
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} class:wide aria-labelledby={`${uid}-title`} onclose={closed} onclick={backdrop}>
	<div class="frame">
		<header>
			<h2 id={`${uid}-title`}>{title}</h2>
			<button type="button" class="close" aria-label="Close" onclick={onclose}>✕</button>
		</header>
		<div class="body">
			{#if open}
				{@render children()}
			{/if}
		</div>
	</div>
</dialog>

<style>
	dialog {
		width: min(34rem, calc(100vw - 1.5rem));
		max-height: calc(100dvh - 1.5rem);
		padding: 0;
		border: 1px solid var(--line);
		border-radius: 14px;
		background: var(--panel);
		color: var(--text);
		box-shadow: 0 24px 60px rgb(0 0 0 / 0.55);
	}

	dialog.wide {
		width: min(60rem, calc(100vw - 1.5rem));
	}

	dialog::backdrop {
		background: rgb(6 9 13 / 0.72);
	}

	.frame {
		display: flex;
		flex-direction: column;
		max-height: calc(100dvh - 1.5rem);
	}

	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 1rem;
		padding: 0.8rem 1rem;
		border-bottom: 1px solid var(--line);
	}

	h2 {
		margin: 0;
		font-size: 1.05rem;
	}

	.close {
		width: 2.25rem;
		height: 2.25rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel-2);
		color: var(--text);
		cursor: pointer;
	}

	.body {
		padding: 1rem;
		overflow: auto;
		overscroll-behavior: contain;
	}
</style>
