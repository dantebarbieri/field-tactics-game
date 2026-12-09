<script lang="ts">
	import { pwa } from '#lib/pwa/pwa.svelte.ts';
</script>

{#if pwa.offline}
	<p class="offline" role="status">
		You are offline. Games against the computer and pass-and-play still work; online games need a connection.
	</p>
{/if}

{#if pwa.updateReady}
	<div class="update" role="status">
		<p>A new version is ready. Updating reloads the page and ends any game in progress.</p>
		<div class="actions">
			<button type="button" class="primary" onclick={() => pwa.applyUpdate()}>Update now</button>
			<button type="button" onclick={() => pwa.dismissUpdate()}>Later</button>
		</div>
	</div>
{/if}

<style>
	.offline {
		margin: 0;
		padding: 0.45rem 1rem;
		background: #3a2f12;
		color: #ffe3a6;
		font-size: 0.85rem;
		text-align: center;
	}

	.update {
		position: fixed;
		right: 0.75rem;
		bottom: calc(0.75rem + env(safe-area-inset-bottom));
		left: 0.75rem;
		z-index: 80;
		display: grid;
		gap: 0.6rem;
		max-width: 26rem;
		margin-inline: auto;
		padding: 0.8rem 1rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel-2);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.45);
	}

	.update p {
		margin: 0;
		font-size: 0.9rem;
	}

	.actions {
		display: flex;
		gap: 0.5rem;
		justify-content: flex-end;
	}

	button {
		min-height: 2.5rem;
		padding: 0 1rem;
		border: 1px solid var(--line);
		border-radius: 8px;
		background: var(--panel);
		color: var(--text);
		cursor: pointer;
	}

	button.primary {
		border-color: transparent;
		background: var(--accent);
		color: #1b1405;
		font-weight: 700;
	}
</style>
