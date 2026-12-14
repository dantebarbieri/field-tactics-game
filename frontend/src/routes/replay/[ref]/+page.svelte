<script lang="ts">
	import { page } from '$app/state';
	import ReplayPage from '#lib/replay/ReplayPage.svelte';
</script>

{#key page.params.ref}
	<ReplayPage localRef={page.params.ref ?? null} />
{/key}
