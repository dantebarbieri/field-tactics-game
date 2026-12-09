<script lang="ts">
	import { TEAM } from '$lib/themes';
</script>

<!-- Gradients and patterns shared by every piece token on the page. -->
<svg width="0" height="0" aria-hidden="true" style="position: absolute">
	<defs>
		{#each ['south', 'north'] as const as side}
			<linearGradient id={`grad-${side}`} x1="0" y1="0" x2="0" y2="1">
				<stop offset="0" stop-color={TEAM[side].light} />
				<stop offset="1" stop-color={TEAM[side].main} />
			</linearGradient>
			<pattern id={`stripes-${side}`} width="12" height="12" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
				<rect width="6" height="12" fill="#fff" fill-opacity="0.12" />
			</pattern>
		{/each}
	</defs>
</svg>
