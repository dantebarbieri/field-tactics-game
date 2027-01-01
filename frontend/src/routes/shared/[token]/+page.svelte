<script lang="ts">
	import { page } from '$app/state';
	import ReplayPage from '#lib/replay/ReplayPage.svelte';
</script>

{#key page.params.token}
	<ReplayPage shared={page.params.token ?? ''} />
{/key}
