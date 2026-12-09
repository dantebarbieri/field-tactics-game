<script lang="ts">
	import RulesContent from '$lib/components/RulesContent.svelte';
</script>

<svelte:head>
	<title>Rules · Field Tactics</title>
</svelte:head>

<main class="rules">
	<a class="back" href="/">← Menu</a>
	<h1>How to play</h1>
	<RulesContent />
</main>

<style>
	.rules {
		max-width: 44rem;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	.back {
		display: inline-block;
		margin-bottom: 0.75rem;
		color: var(--muted);
		text-decoration: none;
	}

	h1 {
		margin: 0 0 1rem;
		font-size: 1.6rem;
	}
</style>
