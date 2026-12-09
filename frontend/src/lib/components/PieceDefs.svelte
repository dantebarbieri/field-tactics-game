<script lang="ts">
	import { TEAM } from '#lib/themes.ts';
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
		<!--
			A stamp is a copy of the piece's own art in gold: every colour is mapped by its brightness
			onto a dark-brown to bright-gold ramp, so the details stay legible on any ground.
		-->
		<filter id="stamp-tint" filterUnits="userSpaceOnUse" x="-10" y="-10" width="120" height="120" color-interpolation-filters="sRGB">
			<feColorMatrix
				type="matrix"
				values="0.232 0.456 0.085 0 0.227
				        0.214 0.421 0.078 0 0.165
				        0.075 0.148 0.028 0 0
				        0     0     0     1 0"
			/>
		</filter>
	</defs>
</svg>
