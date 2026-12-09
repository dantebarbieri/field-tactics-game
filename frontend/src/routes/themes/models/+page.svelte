<script lang="ts">
	import * as THREE from 'three';
	import { onMount } from 'svelte';
	import type { PieceKind, Player } from '#lib/engine/types.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { PIECE_ORDER, PIECES } from '#lib/pieces.ts';
	import { TEAM } from '#lib/themes.ts';
	import { disposeAll, disposeObject, material, rankLabel, rippleCloth } from '#lib/three/models.ts';
	import { getModelSet, MODEL_SETS } from '#lib/three/sets.ts';

	interface Cell {
		key: string;
		kind: PieceKind | null;
		owner: Player;
		title: string;
	}

	interface Item extends Cell {
		model: THREE.Group;
		label: THREE.Sprite | null;
		cloth: THREE.Mesh | null;
		hover: THREE.Object3D | null;
		prop: THREE.Object3D | null;
		rect: { x: number; y: number; w: number; h: number } | null;
	}

	const params = typeof location === 'undefined' ? new URLSearchParams() : new URLSearchParams(location.search);
	const set = getModelSet(params.get('set'));
	const actualSize = params.get('size') === 'board';
	const showLabels = params.get('labels') === 'on';
	if (params.get('motion') === 'reduce') motion.setting = 'reduce';

	const OWNERS: readonly Player[] = ['south', 'north'];
	const ELEVATION = THREE.MathUtils.degToRad(62);
	const DIRECTIONAL = new Set<PieceKind>(['airplane', 'tank', 'cavalry']);

	const pieceCells: Cell[] = PIECE_ORDER.flatMap((kind) =>
		OWNERS.map((owner) => ({ key: `${kind}-${owner}`, kind, owner, title: PIECES[kind].name }))
	);
	const hiddenCells: Cell[] = OWNERS.map((owner) => ({ key: `hidden-${owner}`, kind: null, owner, title: 'Hidden piece' }));
	const cells: Cell[] = [...pieceCells, ...hiddenCells];

	let sheet = $state<HTMLDivElement>();
	let canvas = $state<HTMLCanvasElement>();
	const views = $state<HTMLDivElement[]>([]);
	let ready = $state(false);
	let failed = $state(false);

	function href(id: string, extra: Record<string, string | null> = {}) {
		const next = new URLSearchParams(params);
		next.set('set', id);
		for (const [key, value] of Object.entries(extra)) {
			if (value === null) next.delete(key);
			else next.set(key, value);
		}
		return `?${next.toString()}`;
	}

	/** The same facing the board gives each kind when the viewer sits on the south side. */
	function yawFor(kind: PieceKind | null, owner: Player) {
		if (kind === 'flag') return 0;
		if (kind && DIRECTIONAL.has(kind)) return (owner === 'south' ? 0 : Math.PI) + 0.45;
		return Math.PI;
	}

	onMount(() => {
		if (!canvas || !sheet) return;
		let renderer: THREE.WebGLRenderer;
		try {
			renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
		} catch {
			failed = true;
			return;
		}
		renderer.setClearColor(0x0e1319, 1);
		renderer.shadowMap.enabled = true;
		renderer.shadowMap.type = THREE.PCFShadowMap;

		const scene = new THREE.Scene();
		scene.background = new THREE.Color(0x141b24);
		const camera = new THREE.PerspectiveCamera(32, 1, 0.1, 100);
		scene.add(new THREE.HemisphereLight(0xe6f0ff, 0x3b5a3b, 1.35));
		const sun = new THREE.DirectionalLight(0xfff0d2, 2.6);
		sun.position.set(-4, 9, 6);
		sun.castShadow = true;
		sun.shadow.mapSize.set(1024, 1024);
		Object.assign(sun.shadow.camera, { left: -1.8, right: 1.8, top: 1.8, bottom: -1.8, near: 1, far: 24 });
		sun.shadow.bias = -0.0005;
		sun.shadow.normalBias = 0.02;
		scene.add(sun);

		// One board cell of grass for every piece to stand on, so the size reads against the board.
		const tile = new THREE.Mesh(new THREE.BoxGeometry(0.97, 0.15, 0.97), material(0x66ab5d));
		tile.position.y = -0.075;
		tile.receiveShadow = true;
		scene.add(tile);
		const stage = new THREE.Group();
		scene.add(stage);

		const items: Item[] = cells.map((cell) => {
			const model = cell.kind ? set.build(cell.kind, cell.owner) : set.buildHidden(cell.owner);
			model.rotation.y = yawFor(cell.kind, cell.owner);
			const label = showLabels ? rankLabel(cell.kind, cell.kind ? 0.24 : 0.26) : null;
			label?.position.set(0, (cell.kind ? set.height(cell.kind) : set.hiddenHeight()) + 0.2, 0);
			return {
				...cell,
				model,
				label,
				cloth: (model.getObjectByName('cloth') as THREE.Mesh | undefined) ?? null,
				hover: model.getObjectByName('hover') ?? null,
				prop: model.getObjectByName('prop') ?? null,
				rect: null
			};
		});

		let dirty = true;
		let clock = 0;
		let lastTime = 0;
		let raf = 0;

		function fit() {
			if (!sheet) return;
			const bounds = sheet.getBoundingClientRect();
			if (!bounds.width || !bounds.height) return;
			const ratio = Math.min(window.devicePixelRatio || 1, 2, 8192 / bounds.height, 8192 / bounds.width);
			renderer.setPixelRatio(ratio);
			renderer.setSize(bounds.width, bounds.height, false);
			items.forEach((item, index) => {
				const view = views[index];
				if (!view) return;
				const rect = view.getBoundingClientRect();
				item.rect = { x: rect.left - bounds.left, y: bounds.height - (rect.top - bounds.top) - rect.height, w: rect.width, h: rect.height };
			});
			dirty = true;
		}

		function place(aspect: number) {
			const tanV = Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2);
			const distance = Math.max(1.12 / tanV, 0.95 / (tanV * aspect));
			camera.aspect = aspect;
			camera.position.set(0, Math.sin(ELEVATION) * distance, Math.cos(ELEVATION) * distance).add(new THREE.Vector3(0, 0.5, 0));
			camera.lookAt(0, 0.5, 0);
			camera.updateProjectionMatrix();
		}

		function draw() {
			renderer.setScissorTest(true);
			renderer.setClearColor(0x0e1319, 1);
			renderer.setViewport(0, 0, renderer.domElement.clientWidth, renderer.domElement.clientHeight);
			renderer.setScissor(0, 0, renderer.domElement.clientWidth, renderer.domElement.clientHeight);
			renderer.clear();
			for (const item of items) {
				if (!item.rect) continue;
				renderer.setViewport(item.rect.x, item.rect.y, item.rect.w, item.rect.h);
				renderer.setScissor(item.rect.x, item.rect.y, item.rect.w, item.rect.h);
				place(item.rect.w / item.rect.h);
				stage.add(item.model);
				if (item.label) stage.add(item.label);
				renderer.render(scene, camera);
				stage.remove(item.model);
				if (item.label) stage.remove(item.label);
			}
		}

		function frame(now: number) {
			raf = requestAnimationFrame(frame);
			const dt = Math.min((now - lastTime) / 1000, 0.1);
			lastTime = now;
			if (!motion.reduced) {
				clock += dt;
				items.forEach((item, index) => {
					if (item.cloth) rippleCloth(item.cloth, clock + index, 0.08);
					if (item.hover) item.hover.position.y = 0.62 + Math.sin(clock * 2 + index) * 0.04;
					if (item.prop) item.prop.rotation.z = clock * 30;
				});
				dirty = true;
			}
			if (dirty) {
				draw();
				dirty = false;
				if (!ready) ready = true;
			}
		}

		const observer = new ResizeObserver(fit);
		observer.observe(sheet);
		fit();
		raf = requestAnimationFrame((now) => {
			lastTime = now;
			frame(now);
		});
		// Webfonts and late layout can move the cells without resizing the sheet.
		const settle = window.setTimeout(fit, 400);

		return () => {
			cancelAnimationFrame(raf);
			window.clearTimeout(settle);
			observer.disconnect();
			for (const item of items) {
				disposeObject(item.model);
				if (item.label) disposeObject(item.label);
			}
			tile.geometry.dispose();
			disposeAll();
			renderer.dispose();
			ready = false;
		};
	});
</script>

<svelte:head>
	<title>3D piece models - {set.label}</title>
</svelte:head>

<main class="page" data-ready={ready ? 'true' : 'false'} data-set={set.id}>
	<header>
		<h1>3D piece models</h1>
		<p class="set"><strong>{set.label}</strong> <span class="blurb">{set.blurb}</span></p>
		<p class="note">Placeholder art, original procedural models. Every piece is drawn from three.js primitives; no downloaded or borrowed assets.</p>
		<nav aria-label="Model set" class="switch">
			{#each MODEL_SETS as option (option.id)}
				<a href={href(option.id)} data-sveltekit-reload aria-current={option.id === set.id ? 'page' : undefined}>{option.label}</a>
			{/each}
			<span class="gap" aria-hidden="true"></span>
			<a href={href(set.id, { size: null })} data-sveltekit-reload aria-current={actualSize ? undefined : 'true'}>Large</a>
			<a href={href(set.id, { size: 'board' })} data-sveltekit-reload aria-current={actualSize ? 'true' : undefined}>Board size</a>
			<span class="gap" aria-hidden="true"></span>
			<a href={href(set.id, { labels: showLabels ? null : 'on' })} data-sveltekit-reload aria-current={showLabels ? 'true' : undefined}>Board labels</a>
		</nav>
	</header>

	<div class="sheet" bind:this={sheet}>
		<canvas bind:this={canvas} aria-hidden="true"></canvas>
		{#if failed}
			<p class="fallback">This browser can't draw 3D graphics.</p>
		{/if}
		<h2>Pieces</h2>
		<div class="grid" class:board={actualSize}>
			{#each pieceCells as cell, index (cell.key)}
				<figure class="cell" data-kind={cell.kind} data-owner={cell.owner}>
					<div class="view" bind:this={views[index]}></div>
					<figcaption>
						<strong>{cell.title}</strong>
						<span class="owner"><i style:background={TEAM[cell.owner].main}></i>{cell.owner === 'south' ? 'South' : 'North'}</span>
					</figcaption>
				</figure>
			{/each}
		</div>
		<h2>What the opponent sees</h2>
		<div class="grid hidden" class:board={actualSize}>
			{#each hiddenCells as cell, offset (cell.key)}
				<figure class="cell" data-kind="hidden" data-owner={cell.owner}>
					<div class="view" bind:this={views[pieceCells.length + offset]}></div>
					<figcaption>
						<strong>{cell.title}</strong>
						<span class="owner"><i style:background={TEAM[cell.owner].main}></i>{cell.owner === 'south' ? 'South' : 'North'}</span>
					</figcaption>
				</figure>
			{/each}
		</div>
	</div>
</main>

<style>
	.page {
		max-width: 1100px;
		margin: 0 auto;
		padding: 1.25rem 1rem 3rem;
	}

	h1 {
		margin: 0 0 0.25rem;
		font-size: 1.6rem;
	}

	h2 {
		margin: 1.5rem 0 0.6rem;
		font-size: 1.05rem;
		color: var(--muted);
		font-weight: 600;
	}

	.set,
	.note {
		margin: 0.2rem 0;
	}

	.blurb,
	.note {
		color: var(--muted);
	}

	.switch {
		display: flex;
		flex-wrap: wrap;
		gap: 0.5rem;
		margin-top: 0.8rem;
		align-items: center;
	}

	.switch a {
		padding: 0.3rem 0.75rem;
		border: 1px solid var(--line);
		border-radius: 999px;
		background: var(--panel);
		color: var(--text);
		text-decoration: none;
	}

	.switch a[aria-current] {
		border-color: var(--accent);
		color: var(--accent);
	}

	.gap {
		width: 0.75rem;
	}

	.sheet {
		position: relative;
	}

	.sheet > :not(canvas) {
		position: relative;
		z-index: 1;
	}

	canvas {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		z-index: 0;
		pointer-events: none;
		display: block;
	}

	.fallback {
		margin: 1rem 0;
		color: var(--muted);
	}

	.grid {
		display: grid;
		grid-template-columns: repeat(4, minmax(0, 1fr));
		gap: 0.75rem;
	}

	.grid.hidden {
		grid-template-columns: repeat(4, minmax(0, 1fr));
	}

	.grid.board {
		grid-template-columns: repeat(auto-fill, 128px);
	}

	.cell {
		margin: 0;
		min-width: 0;
	}

	.view {
		aspect-ratio: 1 / 1.1;
		border-radius: 6px;
	}

	.board .view {
		aspect-ratio: auto;
		width: 128px;
		height: 147px;
	}

	figcaption {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0.1rem 0.5rem;
		padding: 0.25rem 0.1rem 0;
		font-size: 0.85rem;
		background: var(--bg);
	}

	.owner {
		display: inline-flex;
		align-items: center;
		gap: 0.35rem;
		color: var(--muted);
	}

	.owner i {
		display: inline-block;
		width: 0.7rem;
		height: 0.7rem;
		border-radius: 2px;
	}

	@media (max-width: 640px) {
		.grid,
		.grid.hidden {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}

		.grid.board {
			grid-template-columns: repeat(auto-fill, 128px);
		}
	}
</style>
