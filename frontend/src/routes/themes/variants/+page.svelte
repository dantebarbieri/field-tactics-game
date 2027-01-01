<script lang="ts">
	import { resolve } from '$app/paths';
	import Board from '#lib/components/Board.svelte';
	import PieceToken from '#lib/components/PieceToken.svelte';
	import { motion } from '#lib/motion.svelte.ts';
	import { PIECE_ORDER, pieceName } from '#lib/pieces.ts';
	import { previewState } from '#lib/preview.ts';
	import { BOARD_PALETTES, PIECE_VARIANTS, THEMES } from '#lib/themes.ts';

	type Flat = 'minimal' | '2d' | '8bit';

	const params = typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);
	if (params.get('motion') === 'reduce') motion.setting = 'reduce';

	const base = previewState();
	const only = params.get('theme');
	const flat = THEMES.filter((theme) => theme.id !== '3d' && (only === null || only === theme.id));
	const showModels = only === null || only === '3d';

	const MODEL_LINKS = [
		{ id: 'toy', label: 'Toy soldiers' },
		{ id: 'block', label: 'Blocky voxel' },
		{ id: 'figure', label: 'Chess figurines' }
	];
</script>

<svelte:head>
	<title>Compare styles · Field Tactics</title>
</svelte:head>

<main class="page" data-motion={motion.setting === 'reduce' ? 'reduce' : undefined} data-ready="true">
	<header>
		<div>
			<h1>Field Tactics <span class="tag">Compare styles</span></h1>
			<p class="lead">
				Compare the armies and boards side by side. Hover over an icon to see the piece’s name.
			</p>
		</div>
		<a class="back" href={resolve('/themes')}>← Back to the preview</a>
	</header>

	{#each flat as theme (theme.id)}
		{@const style = theme.id as Flat}
		<section class="theme" aria-labelledby={`h-${theme.id}`}>
			<h2 id={`h-${theme.id}`}>{theme.label}</h2>
			<p class="blurb">{theme.blurb}</p>

			<div class="designs">
				{#each PIECE_VARIANTS[theme.id] as variant (variant.id)}
					<article class="design" data-theme={theme.id} data-variant={variant.id}>
						<h3>{variant.label}</h3>
						<p class="small">{variant.blurb}</p>
						<ul class="strip" aria-label={`${variant.label} pieces`}>
							{#each PIECE_ORDER as kind (kind)}
								<li title={pieceName(kind)}>
									<svg viewBox="0 0 100 100" role="img" aria-label={pieceName(kind)}>
										<PieceToken {kind} owner="south" {style} variant={variant.id} />
									</svg>
								</li>
							{/each}
						</ul>
						<ul class="strip" aria-label={`${variant.label} opposing pieces`}>
							{#each PIECE_ORDER.slice(0, 6) as kind (kind)}
								<li title={pieceName(kind)}>
									<svg viewBox="0 0 100 100" role="img" aria-label={`Red ${pieceName(kind)}`}>
										<PieceToken {kind} owner="north" {style} variant={variant.id} />
									</svg>
								</li>
							{/each}
							<li>
								<svg viewBox="0 0 100 100" role="img" aria-label="Hidden red piece">
									<PieceToken kind={null} owner="north" {style} variant={variant.id} />
								</svg>
							</li>
							<li>
								<svg viewBox="0 0 100 100" role="img" aria-label="Hidden blue piece">
									<PieceToken kind={null} owner="south" {style} variant={variant.id} />
								</svg>
							</li>
						</ul>
					</article>
				{/each}
			</div>

			<h3 class="boards-title">Boards</h3>
			<div class="boards" style={`--cols: ${PIECE_VARIANTS[theme.id].length}`}>
				{#each BOARD_PALETTES[theme.id] as palette (palette.id)}
					{#each PIECE_VARIANTS[theme.id] as variant (variant.id)}
						<figure data-palette={palette.id} data-variant={variant.id}>
							<Board
								{style}
								variant={variant.id}
								palette={palette.id}
								perspective="south"
								pieces={base.pieces}
								revealed={false}
								lastMove={base.lastMove}
							/>
							<figcaption>{palette.label} ground · {variant.label} pieces</figcaption>
						</figure>
					{/each}
				{/each}
			</div>
		</section>
	{/each}

	{#if showModels}
		<section class="theme" aria-labelledby="h-3d">
			<h2 id="h-3d">3D</h2>
			<p class="blurb">
				Three model families to choose from, all low-poly and generated in code. Open a sheet to see every piece up
				close, or pick one on the <a href={resolve('/themes?theme=3d')}>preview page</a>.
			</p>
			<ul class="links">
				{#each MODEL_LINKS as model (model.id)}
					<li>
						<a href={resolve(`/themes/models?set=${model.id}`)}>{model.label}</a>
						<span class="small">· <a href={resolve(`/themes?theme=3d&piece=${model.id}`)}>on the board</a></span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
</main>

<style>
	.page {
		max-width: 80rem;
		margin: 0 auto;
		padding: 1rem 1rem 3rem;
	}

	header {
		display: flex;
		justify-content: space-between;
		align-items: flex-start;
		gap: 1rem;
	}

	h1 {
		margin: 0;
		font-size: 1.5rem;
	}

	.tag {
		margin-left: 0.4rem;
		padding: 0.1rem 0.5rem;
		border-radius: 999px;
		background: var(--panel-2);
		color: var(--accent);
		font-size: 0.75rem;
		font-weight: 600;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		vertical-align: middle;
	}

	.lead {
		margin: 0.35rem 0 0;
		max-width: 46rem;
		color: var(--muted);
	}

	.back {
		display: inline-flex;
		align-items: center;
		min-height: 44px;
		white-space: nowrap;
		font-size: 0.9rem;
	}

	.theme {
		margin-top: 2rem;
		padding-top: 1rem;
		border-top: 1px solid var(--line);
	}

	h2 {
		margin: 0;
		font-size: 1.25rem;
	}

	h3 {
		margin: 0 0 0.15rem;
		font-size: 1rem;
	}

	.blurb {
		margin: 0.25rem 0 1rem;
		color: var(--muted);
	}

	.small {
		margin: 0 0 0.5rem;
		color: var(--muted);
		font-size: 0.82rem;
	}

	.designs {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 24rem), 1fr));
		gap: 0.75rem;
	}

	.design {
		padding: 0.75rem;
		border: 1px solid var(--line);
		border-radius: 12px;
		background: var(--panel);
		min-width: 0;
	}

	.strip {
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		margin: 0 0 4px;
		padding: 0;
		list-style: none;
	}

	.strip li {
		width: 52px;
		height: 52px;
	}

	svg {
		display: block;
		width: 100%;
		height: 100%;
	}

	.boards-title {
		margin: 1.25rem 0 0.5rem;
	}

	.boards {
		display: grid;
		grid-template-columns: repeat(var(--cols), minmax(0, 1fr));
		gap: 1rem;
	}

	@media (max-width: 800px) {
		.boards {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
	}

	@media (max-width: 520px) {
		.boards {
			grid-template-columns: minmax(0, 1fr);
		}
	}

	figure {
		margin: 0;
		min-width: 0;
	}

	figcaption {
		margin-top: 0.3rem;
		color: var(--muted);
		font-size: 0.8rem;
		text-align: center;
	}

	.links {
		margin: 0;
		padding-left: 1.1rem;
		line-height: 1.9;
	}
</style>
