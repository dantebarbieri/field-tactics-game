<script lang="ts">
	import * as THREE from 'three';
	import { onMount } from 'svelte';
	import type { BoardMark, BoardPiece } from '$lib/boardTypes';
	import { paintFor, type Paint } from '$lib/colours';
	import { colours } from '$lib/colours.svelte';
	import type { PieceKind, Player, Pos } from '$lib/engine/types';
	import { allCells, BOARD_HEIGHT, BOARD_WIDTH, BRIDGE_COLS, CELL, cellCenter, cellName, cellRect, isHq, posKey } from '$lib/geometry';
	import { motion } from '$lib/motion.svelte';
	import { pieceName, PIECE_ORDER } from '$lib/pieces';
	import PieceGlyph from './PieceGlyph.svelte';
	import { TEAM } from '$lib/themes';
	import { disposeAll, disposeObject, labelSprite, material, rankLabel, rippleCloth } from '$lib/three/models';
	import { getModelSet } from '$lib/three/sets';

	let {
		variant,
		perspective = 'south',
		viewer: viewerProp,
		pieces,
		revealed = false,
		seals = {},
		lastMove = null,
		snap = false,
		armedSeal = null,
		onplaceseal,
		marks = [],
		oncell,
		ondropcell
	}: {
		/** A model set id from `MODEL_SETS`. */
		variant?: string;
		perspective?: Player;
		/**
		 * Whose army is "mine" for colouring: `null` for a spectator, who sees fixed
		 * army colours. Defaults to the player the board faces.
		 */
		viewer?: Player | null;
		pieces: BoardPiece[];
		revealed?: boolean;
		seals?: Record<number, PieceKind>;
		lastMove?: { from: { row: number; col: number }; to: { row: number; col: number } } | null;
		snap?: boolean;
		armedSeal?: PieceKind | null;
		/** Preview mode: hidden pieces take seals directly. Ignored when `oncell` is set. */
		onplaceseal?: (pieceId: number, kind?: PieceKind) => void;
		marks?: BoardMark[];
		/** Play mode: every cell reports taps, and the parent decides what a tap means. */
		oncell?: (pos: Pos) => void;
		/** Play mode: something (a seal or a piece from the pool) was dropped on a cell. */
		ondropcell?: (pos: Pos, data: string) => void;
	} = $props();

	interface Entry {
		id: number;
		owner: Player;
		/** The paint the current model was built with, so a colour change rebuilds it. */
		paint: Paint;
		pos: Pos;
		group: THREE.Group;
		model: THREE.Object3D | null;
		label: THREE.Sprite | null;
		seal: THREE.Sprite | null;
		sealKind: PieceKind | null;
		/** `undefined` until the first model is built; `null` is a hidden piece. */
		shown: PieceKind | null | undefined;
		setId: string;
		start: THREE.Vector3;
		target: THREE.Vector3;
		travel: number;
		fadeAt: number | null;
		fade: number;
		sealable: boolean;
		cloth: THREE.Mesh | null;
		hover: THREE.Object3D | null;
		prop: THREE.Object3D | null;
	}

	const ELEVATION = THREE.MathUtils.degToRad(62);
	const DIRECTIONAL = new Set<PieceKind>(['airplane', 'tank', 'cavalry']);

	let host = $state<HTMLDivElement>();
	let glyphHost = $state<HTMLDivElement>();
	const stampTextures = new Map<PieceKind, THREE.CanvasTexture>();
	let canvas = $state<HTMLCanvasElement>();
	let ready = $state(false);
	let mounted = $state(false);
	let failed = $state(false);
	let hoverId = $state<number | null>(null);
	let focusId = $state<number | null>(null);

	let renderer: THREE.WebGLRenderer | null = null;
	let scene: THREE.Scene;
	let camera: THREE.PerspectiveCamera;
	const boardGroup = new THREE.Group();
	const marksGroup = new THREE.Group();
	const hintsGroup = new THREE.Group();
	const piecesGroup = new THREE.Group();
	const entries = new Map<number, Entry>();
	let waterTexture: THREE.CanvasTexture | null = null;
	let foamTexture: THREE.CanvasTexture | null = null;
	let ring: THREE.Mesh;
	let raf = 0;
	let lastTime = 0;
	let clock = 0;
	let dirty = true;
	const raycaster = new THREE.Raycaster();
	const pointer = new THREE.Vector2();

	const interactive = $derived(oncell !== undefined);
	const viewer = $derived(viewerProp === undefined ? perspective : viewerProp);
	const sealable = $derived(
		interactive ? [] : pieces.filter((piece) => !(piece.kind !== null && (revealed || piece.owner === perspective)) && !piece.fading)
	);

	function worldOf(pos: { row: number; col: number }): THREE.Vector3 {
		const c = cellCenter(pos, perspective);
		return new THREE.Vector3((c.x - BOARD_WIDTH / 2) / CELL, 0, (c.y - BOARD_HEIGHT / 2) / CELL);
	}

	function box(w: number, h: number, d: number, mat: THREE.Material, x = 0, y = 0, z = 0) {
		const part = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), mat);
		part.position.set(x, y, z);
		part.castShadow = true;
		part.receiveShadow = true;
		return part;
	}

	function clear(group: THREE.Group) {
		for (const child of [...group.children]) {
			group.remove(child);
			disposeObject(child);
		}
	}

	/** Two seamless layers: the water body, and foam streaks that flow faster over it. */
	function waterMaps() {
		const body = document.createElement('canvas');
		body.width = 256;
		body.height = 64;
		const ctx = body.getContext('2d')!;
		const fill = ctx.createLinearGradient(0, 0, 0, 64);
		fill.addColorStop(0, '#4aa8e0');
		fill.addColorStop(0.5, '#3a92d0');
		fill.addColorStop(1, '#2a74b4');
		ctx.fillStyle = fill;
		ctx.fillRect(0, 0, 256, 64);
		ctx.lineCap = 'round';
		// Whole numbers of waves per tile, so the tile repeats without a seam.
		for (const [y, alpha, width, waves, amplitude] of [
			[14, 0.5, 3, 3, 4],
			[32, 0.75, 3.5, 4, 5],
			[50, 0.4, 3, 6, 3.5]
		]) {
			ctx.strokeStyle = `rgba(255,255,255,${alpha})`;
			ctx.lineWidth = width;
			ctx.beginPath();
			for (let x = 0; x <= 256; x += 4) {
				const yy = y + Math.sin((x / 256) * Math.PI * 2 * waves) * amplitude;
				if (x === 0) ctx.moveTo(x, yy);
				else ctx.lineTo(x, yy);
			}
			ctx.stroke();
		}
		const base = new THREE.CanvasTexture(body);
		base.colorSpace = THREE.SRGBColorSpace;
		base.wrapS = THREE.RepeatWrapping;
		base.repeat.set(2.4, 1);

		const foam = document.createElement('canvas');
		foam.width = 256;
		foam.height = 64;
		const fx = foam.getContext('2d')!;
		fx.lineCap = 'round';
		fx.strokeStyle = 'rgba(255,255,255,0.9)';
		fx.lineWidth = 4;
		for (const [x, y, length] of [
			[20, 22, 38],
			[110, 40, 26],
			[170, 14, 44],
			[226, 48, 22],
			[70, 54, 18]
		]) {
			for (const shift of [-256, 0, 256]) {
				fx.beginPath();
				fx.moveTo(x + shift, y);
				fx.lineTo(x + shift + length, y);
				fx.stroke();
			}
		}
		const overlay = new THREE.CanvasTexture(foam);
		overlay.colorSpace = THREE.SRGBColorSpace;
		overlay.wrapS = THREE.RepeatWrapping;
		overlay.repeat.set(1.6, 1);
		return { base, overlay };
	}

	function buildBoard() {
		clear(boardGroup);

		const wood = material(0x7a5230);
		const woodDark = material(0x4f3320);
		const grass = [material(0x5c9f55), material(0x66ab5d)];
		const sand = material(0xd8bd7c);

		boardGroup.add(box(6.9, 0.3, 9.3, woodDark, 0, -0.3, 0));
		boardGroup.add(box(0.4, 0.2, 9.3, wood, -3.2, -0.05, 0), box(0.4, 0.2, 9.3, wood, 3.2, -0.05, 0));
		boardGroup.add(box(6.9, 0.2, 0.4, wood, 0, -0.05, -4.4), box(6.9, 0.2, 0.4, wood, 0, -0.05, 4.4));

		for (const cell of allCells()) {
			const rect = cellRect(cell, perspective);
			const x = (rect.x + rect.width / 2 - BOARD_WIDTH / 2) / CELL;
			const z = (rect.y + rect.height / 2 - BOARD_HEIGHT / 2) / CELL;
			const hq = isHq(cell);
			boardGroup.add(box(rect.width / CELL - 0.03, 0.15, rect.height / CELL - 0.03, hq ? sand : grass[(cell.row + cell.col) % 2], x, -0.075, z));
			if (hq) {
				// One continuous camp: a single raised pad with a team-coloured border.
				const owner: Player = cell.row === 0 ? 'north' : 'south';
				const trim = material(TEAM[paintFor(owner, viewer, colours.mode)].main);
				const w = rect.width / CELL - 0.16;
				const d = rect.height / CELL - 0.16;
				for (const [tw, td, tx, tz] of [
					[w, 0.04, 0, -d / 2],
					[w, 0.04, 0, d / 2],
					[0.04, d, -w / 2, 0],
					[0.04, d, w / 2, 0]
				]) {
					boardGroup.add(box(tw, 0.012, td, trim, x + tx, 0.006, z + tz));
				}
			}
		}

		waterTexture?.dispose();
		foamTexture?.dispose();
		const maps = waterMaps();
		waterTexture = maps.base;
		foamTexture = maps.overlay;
		const water = new THREE.Mesh(
			new THREE.PlaneGeometry(6, 0.4),
			new THREE.MeshStandardMaterial({ map: waterTexture, roughness: 0.25, emissive: 0x0d3556, emissiveIntensity: 0.5 })
		);
		water.rotation.x = -Math.PI / 2;
		water.position.y = -0.07;
		water.receiveShadow = true;
		boardGroup.add(water);
		const foam = new THREE.Mesh(
			new THREE.PlaneGeometry(6, 0.4),
			new THREE.MeshBasicMaterial({ map: foamTexture, transparent: true, opacity: 0.8, depthWrite: false })
		);
		foam.rotation.x = -Math.PI / 2;
		foam.position.y = -0.062;
		boardGroup.add(foam);
		const bank = new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.55 });
		for (const side of [-1, 1]) {
			const edge = new THREE.Mesh(new THREE.PlaneGeometry(6, 0.035), bank);
			edge.rotation.x = -Math.PI / 2;
			edge.position.set(0, -0.058, side * 0.183);
			boardGroup.add(edge);
		}

		// Bridges are about as wide as the DS ones (1.18 cells) with a rail down each side.
		const plank = material(0xb07a45);
		const beam = material(0x6f4a28);
		const rail = material(0xd29a5c);
		const width = (CELL + 18) / CELL;
		const edge = width / 2 - 0.05;
		for (const col of BRIDGE_COLS) {
			const x = ((perspective === 'north' ? 5 - col : col) * CELL + CELL / 2 - BOARD_WIDTH / 2) / CELL;
			const bridge = new THREE.Group();
			bridge.position.x = x;
			for (let i = 0; i < 7; i++) bridge.add(box(width - 0.14, 0.05, 0.082, plank, 0, 0.03, -0.27 + i * 0.09));
			for (const side of [-1, 1]) {
				bridge.add(box(0.09, 0.07, 0.66, beam, side * edge, 0.005, 0));
				bridge.add(box(0.055, 0.05, 0.66, rail, side * edge, 0.23, 0));
				bridge.add(box(0.03, 0.03, 0.66, beam, side * edge, 0.14, 0));
				for (const z of [-0.3, -0.1, 0.1, 0.3]) bridge.add(box(0.07, 0.26, 0.07, woodDark, side * edge, 0.13, z));
			}
			boardGroup.add(bridge);
		}
		dirty = true;
	}

	function updateMarks() {
		clear(marksGroup);
		if (!lastMove) {
			dirty = true;
			return;
		}
		const gold = new THREE.MeshBasicMaterial({ color: 0xffcd75, transparent: true, opacity: 0.95, side: THREE.DoubleSide });
		const from = worldOf(lastMove.from);
		const to = worldOf(lastMove.to);
		for (const [at, opacity] of [
			[from, 0.55],
			[to, 1]
		] as const) {
			const mark = new THREE.Mesh(new THREE.RingGeometry(0.4, 0.48, 32), gold.clone());
			(mark.material as THREE.MeshBasicMaterial).opacity = opacity;
			mark.rotation.x = -Math.PI / 2;
			mark.position.set(at.x, 0.03, at.z);
			marksGroup.add(mark);
		}
		const dir = to.clone().sub(from);
		const length = dir.length();
		if (length > 1) {
			dir.normalize();
			const span = length - 0.95;
			const ribbon = new THREE.Mesh(new THREE.BoxGeometry(0.07, 0.025, span), gold);
			ribbon.quaternion.setFromUnitVectors(new THREE.Vector3(0, 0, 1), dir);
			ribbon.position.copy(from).addScaledVector(dir, 0.48 + span / 2).setY(0.03);
			const head = new THREE.Mesh(new THREE.ConeGeometry(0.11, 0.24, 12), gold);
			head.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), dir);
			head.position.copy(to).addScaledVector(dir, -0.56).setY(0.04);
			marksGroup.add(ribbon, head);
		}
		dirty = true;
	}

	/** Cell highlights for play: chosen piece, move and strike targets, setup cells and the keyboard cursor. */
	function updateHints() {
		clear(hintsGroup);
		const flat = (geometry: THREE.BufferGeometry, color: number, opacity: number, at: THREE.Vector3, y: number) => {
			const mesh = new THREE.Mesh(
				geometry,
				new THREE.MeshBasicMaterial({ color, transparent: true, opacity, side: THREE.DoubleSide, depthWrite: false })
			);
			mesh.rotation.x = -Math.PI / 2;
			mesh.position.set(at.x, y, at.z);
			hintsGroup.add(mesh);
		};
		for (const mark of marks) {
			const at = worldOf(mark.pos);
			const wide = isHq(mark.pos) ? 1 : 0;
			if (mark.kind === 'selected') {
				flat(new THREE.PlaneGeometry(0.9 + wide, 0.9), 0xffcd75, 0.4, at, 0.045);
				flat(new THREE.RingGeometry(0.42, 0.5, 32), 0xffcd75, 1, at, 0.05);
			} else if (mark.kind === 'move') {
				flat(new THREE.CircleGeometry(0.16, 24), 0xffcd75, 0.95, at, 0.06);
			} else if (mark.kind === 'attack') {
				flat(new THREE.PlaneGeometry(0.9 + wide, 0.9), 0xff5d5d, 0.3, at, 0.045);
				flat(new THREE.RingGeometry(0.4, 0.5, 4, 1, Math.PI / 4), 0xff5d5d, 1, at, 0.05);
			} else if (mark.kind === 'place') {
				flat(new THREE.PlaneGeometry(0.9 + wide, 0.9), 0x9be28f, 0.22, at, 0.04);
			} else {
				flat(new THREE.RingGeometry(0.46, 0.56, 4, 1, Math.PI / 4), 0xffffff, 1, at, 0.07);
			}
		}
		dirty = true;
	}

	function yawFor(kind: PieceKind | null, owner: Player) {
		if (kind === 'flag') return 0;
		if (kind && DIRECTIONAL.has(kind)) return (owner === perspective ? 0 : Math.PI) + 0.45;
		return Math.PI;
	}

	function discard(entry: Entry) {
		piecesGroup.remove(entry.group);
		disposeObject(entry.group);
	}

	function rebuild(entry: Entry, kind: PieceKind | null) {
		if (entry.model) {
			entry.group.remove(entry.model);
			disposeObject(entry.model);
		}
		if (entry.label) {
			entry.group.remove(entry.label);
			disposeObject(entry.label);
		}
		const models = getModelSet(variant);
		const paint = paintFor(entry.owner, viewer, colours.mode);
		const model = kind ? models.build(kind, paint) : models.buildHidden(paint);
		entry.model = model;
		entry.paint = paint;
		entry.shown = kind;
		entry.setId = models.id;
		entry.cloth = (model.getObjectByName('cloth') as THREE.Mesh | undefined) ?? null;
		entry.hover = model.getObjectByName('hover') ?? null;
		entry.prop = model.getObjectByName('prop') ?? null;
		entry.group.add(model);
		const label = kind ? null : rankLabel(null, 0.26);
		if (label) label.position.set(0, models.hiddenHeight() + 0.2, 0);
		entry.label = label;
		if (label) entry.group.add(label);
	}

	/** A gold sticker carrying the rank's own icon. The icon comes from the hidden SVG copies in the template. */
	function stampTexture(kind: PieceKind): THREE.CanvasTexture {
		const cached = stampTextures.get(kind);
		if (cached) return cached;
		const size = 192;
		const canvas = document.createElement('canvas');
		canvas.width = size;
		canvas.height = size;
		const ctx = canvas.getContext('2d')!;
		ctx.fillStyle = '#ffd84d';
		ctx.strokeStyle = '#2b2200';
		ctx.lineWidth = 10;
		ctx.beginPath();
		ctx.arc(size / 2, size / 2, size / 2 - 8, 0, Math.PI * 2);
		ctx.fill();
		ctx.stroke();
		const texture = new THREE.CanvasTexture(canvas);
		texture.colorSpace = THREE.SRGBColorSpace;
		stampTextures.set(kind, texture);
		const source = glyphHost?.querySelector(`svg[data-kind="${kind}"]`);
		if (source) {
			const clone = source.cloneNode(true) as SVGSVGElement;
			// Scoped component styles don't survive serialising, so inline the two rules the glyphs rely on.
			const style = document.createElementNS('http://www.w3.org/2000/svg', 'style');
			style.textContent = '.cut{fill:#ffd84d}.cloth{animation:none}';
			clone.prepend(style);
			const image = new Image();
			image.onload = () => {
				ctx.drawImage(image, size * 0.16, size * 0.16, size * 0.68, size * 0.68);
				texture.needsUpdate = true;
				dirty = true;
			};
			image.src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(new XMLSerializer().serializeToString(clone))}`;
		}
		return texture;
	}

	function setSeal(entry: Entry, kind: PieceKind | null) {
		if (entry.sealKind === kind) return;
		if (entry.seal) {
			entry.group.remove(entry.seal);
			disposeObject(entry.seal);
			entry.seal = null;
		}
		entry.sealKind = kind;
		if (kind) {
			const sticker = labelSprite(stampTexture(kind), 0.34);
			sticker.position.set(0.34, 0.62, 0.12);
			entry.seal = sticker;
			entry.group.add(sticker);
		}
	}

	function syncPieces() {
		const list = $state.snapshot(pieces);
		const sealMap = $state.snapshot(seals);
		const seen = new Set<number>();
		const instant = snap || motion.reduced;
		for (const piece of list) {
			seen.add(piece.id);
			const target = worldOf(piece.pos);
			let entry = entries.get(piece.id);
			if (!entry) {
				const group = new THREE.Group();
				group.userData.entryId = piece.id;
				group.position.copy(target);
				piecesGroup.add(group);
				entry = {
					id: piece.id,
					owner: piece.owner,
					paint: paintFor(piece.owner, viewer, colours.mode),
					pos: piece.pos,
					group,
					model: null,
					label: null,
					seal: null,
					sealKind: null,
					shown: undefined,
					setId: '',
					start: target.clone(),
					target: target.clone(),
					travel: 1,
					fadeAt: null,
					fade: 0,
					sealable: false,
					cloth: null,
					hover: null,
					prop: null
				};
				entries.set(piece.id, entry);
			} else if (!entry.target.equals(target)) {
				entry.start.copy(entry.group.position);
				entry.target.copy(target);
				entry.travel = instant ? 1 : 0;
			}
			if (entry.travel >= 1) entry.group.position.copy(entry.target);
			entry.pos = piece.pos;

			const shown = piece.kind !== null && (revealed || piece.owner === perspective);
			const kind = shown ? piece.kind : null;
			if (
				entry.shown !== kind ||
				entry.setId !== getModelSet(variant).id ||
				entry.paint !== paintFor(entry.owner, viewer, colours.mode)
			) {
				rebuild(entry, kind);
			}
			entry.model!.rotation.y = yawFor(kind, piece.owner);
			entry.sealable = !shown && !interactive;
			setSeal(entry, shown ? null : (sealMap[piece.id] ?? null));

			if (piece.fading && entry.fadeAt === null) {
				entry.fadeAt = clock + 0.5;
				entry.fade = 0;
			} else if (!piece.fading && entry.fadeAt !== null) {
				entry.fadeAt = null;
				entry.fade = 0;
			}
			entry.group.visible = !(piece.fading && instant);
			if (!piece.fading) entry.group.scale.setScalar(1);
		}
		for (const [id, entry] of entries) {
			if (!seen.has(id)) {
				discard(entry);
				entries.delete(id);
			}
		}
		dirty = true;
	}

	function updateRing() {
		const id = hoverId ?? focusId;
		const entry = id === null ? undefined : entries.get(id);
		ring.visible = Boolean(entry);
		if (entry) ring.position.set(entry.target.x, 0.04, entry.target.z);
		dirty = true;
	}

	function fit() {
		if (!renderer || !host) return;
		const width = host.clientWidth;
		const height = host.clientHeight;
		if (!width || !height) return;
		renderer.setSize(width, height, false);
		camera.aspect = width / height;
		camera.updateProjectionMatrix();
		const tanV = Math.tan(THREE.MathUtils.degToRad(camera.fov) / 2);
		const tanH = tanV * camera.aspect;
		const distance = Math.max((4.9 * Math.sin(ELEVATION) + 0.6) / tanV, 3.7 / tanH) * 1.06;
		camera.position.set(0, Math.sin(ELEVATION) * distance, Math.cos(ELEVATION) * distance + 0.45);
		camera.lookAt(0, 0, 0.45);
		dirty = true;
	}

	function ease(t: number) {
		return t < 0.5 ? 2 * t * t : 1 - Math.pow(-2 * t + 2, 2) / 2;
	}

	function frame(now: number) {
		raf = requestAnimationFrame(frame);
		const dt = Math.min((now - lastTime) / 1000, 0.1);
		lastTime = now;
		clock += dt;
		const still = motion.reduced;

		for (const entry of entries.values()) {
			if (entry.travel < 1) {
				entry.travel = still ? 1 : Math.min(1, entry.travel + dt / 0.6);
				const t = ease(entry.travel);
				entry.group.position.lerpVectors(entry.start, entry.target, t);
				entry.group.position.y = still ? 0 : Math.sin(Math.PI * t) * 0.4;
				dirty = true;
			}
			if (entry.fadeAt !== null && clock >= entry.fadeAt && entry.group.visible) {
				entry.fade = still ? 1 : Math.min(1, entry.fade + dt / 0.35);
				entry.group.scale.setScalar(Math.max(0.001, 1 - entry.fade));
				if (entry.fade >= 1) entry.group.visible = false;
				dirty = true;
			}
		}

		if (!still) {
			if (waterTexture) waterTexture.offset.x = (clock * 0.06) % 1;
			if (foamTexture) foamTexture.offset.x = (clock * 0.14) % 1;
			for (const entry of entries.values()) {
				if (entry.cloth) rippleCloth(entry.cloth, clock + entry.id, 0.08);
				if (entry.hover) entry.hover.position.y = 0.62 + Math.sin(clock * 2 + entry.id) * 0.04;
				if (entry.prop) entry.prop.rotation.z = clock * 30;
			}
			dirty = true;
		}

		if (dirty && renderer) {
			renderer.render(scene, camera);
			dirty = false;
			if (!ready) ready = true;
		}
	}

	function pick(event: { clientX: number; clientY: number }): Entry | null {
		if (!canvas) return null;
		const rect = canvas.getBoundingClientRect();
		pointer.set(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
		raycaster.setFromCamera(pointer, camera);
		const targets = [...entries.values()].filter((entry) => entry.sealable && entry.group.visible).map((entry) => entry.group);
		const hit = raycaster.intersectObjects(targets, true).find((result) => !(result.object as THREE.Sprite).isSprite);
		if (!hit) return null;
		let node: THREE.Object3D | null = hit.object;
		while (node && node.userData.entryId === undefined) node = node.parent;
		return node ? (entries.get(node.userData.entryId as number) ?? null) : null;
	}

	const ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);

	/** The cell under the pointer: a piece's own cell if one is hit, otherwise the board point behind the pointer. */
	function pickCell(event: { clientX: number; clientY: number }): Pos | null {
		if (!canvas || !camera) return null;
		const rect = canvas.getBoundingClientRect();
		pointer.set(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
		raycaster.setFromCamera(pointer, camera);
		const targets = [...entries.values()].filter((entry) => entry.group.visible).map((entry) => entry.group);
		const hit = raycaster.intersectObjects(targets, true).find((result) => !(result.object as THREE.Sprite).isSprite);
		if (hit) {
			let node: THREE.Object3D | null = hit.object;
			while (node && node.userData.entryId === undefined) node = node.parent;
			const entry = node ? entries.get(node.userData.entryId as number) : undefined;
			if (entry) return entry.pos;
		}
		const point = raycaster.ray.intersectPlane(ground, new THREE.Vector3());
		if (!point) return null;
		const x = point.x * CELL + BOARD_WIDTH / 2;
		const y = point.z * CELL + BOARD_HEIGHT / 2;
		return (
			allCells().find((cell) => {
				const r = cellRect(cell, perspective);
				return x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height;
			}) ?? null
		);
	}

	onMount(() => {
		if (!canvas || !host) return;
		try {
			renderer = new THREE.WebGLRenderer({ canvas, antialias: true });
		} catch {
			failed = true;
			return;
		}
		renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
		renderer.setClearColor(0x0e1319, 1);
		renderer.shadowMap.enabled = true;
		renderer.shadowMap.type = THREE.PCFShadowMap;

		scene = new THREE.Scene();
		camera = new THREE.PerspectiveCamera(32, 1, 0.1, 100);
		scene.add(new THREE.HemisphereLight(0xe6f0ff, 0x3b5a3b, 1.35));
		const sun = new THREE.DirectionalLight(0xfff0d2, 2.6);
		sun.position.set(-4, 9, 6);
		sun.castShadow = true;
		sun.shadow.mapSize.set(2048, 2048);
		Object.assign(sun.shadow.camera, { left: -6, right: 6, top: 7, bottom: -7, near: 1, far: 24 });
		sun.shadow.bias = -0.0005;
		sun.shadow.normalBias = 0.02;
		scene.add(sun, boardGroup, marksGroup, hintsGroup, piecesGroup);

		ring = new THREE.Mesh(
			new THREE.RingGeometry(0.44, 0.54, 32),
			new THREE.MeshBasicMaterial({ color: 0xffffff, transparent: true, opacity: 0.9, side: THREE.DoubleSide })
		);
		ring.rotation.x = -Math.PI / 2;
		ring.visible = false;
		scene.add(ring);

		buildBoard();
		const observer = new ResizeObserver(fit);
		observer.observe(host);
		fit();
		mounted = true;
		raf = requestAnimationFrame((now) => {
			lastTime = now;
			frame(now);
		});

		return () => {
			mounted = false;
			cancelAnimationFrame(raf);
			observer.disconnect();
			clear(boardGroup);
			clear(marksGroup);
			clear(hintsGroup);
			clear(piecesGroup);
			entries.clear();
			waterTexture?.dispose();
			foamTexture?.dispose();
			ring.geometry.dispose();
			(ring.material as THREE.Material).dispose();
			disposeAll();
			for (const texture of stampTextures.values()) texture.dispose();
			stampTextures.clear();
			renderer?.dispose();
			renderer = null;
			ready = false;
		};
	});

	$effect(() => {
		if (!mounted) return;
		void perspective;
		void viewer;
		void colours.mode;
		buildBoard();
	});

	$effect(() => {
		if (!mounted) return;
		void pieces;
		void revealed;
		void seals;
		void snap;
		void perspective;
		void viewer;
		void colours.mode;
		void variant;
		syncPieces();
	});

	$effect(() => {
		if (!mounted) return;
		void lastMove;
		void perspective;
		updateMarks();
	});

	$effect(() => {
		if (!mounted) return;
		void marks;
		void perspective;
		updateHints();
	});

	$effect(() => {
		if (!mounted) return;
		void hoverId;
		void focusId;
		void pieces;
		updateRing();
	});

	$effect(() => {
		void motion.reduced;
		dirty = true;
	});

	function dragOver(event: DragEvent) {
		event.preventDefault();
		if (interactive) return;
		const hit = pick(event);
		hoverId = hit ? hit.id : null;
	}

	function drop(event: DragEvent) {
		event.preventDefault();
		if (interactive) {
			const cell = pickCell(event);
			const data = event.dataTransfer?.getData('text/plain');
			if (cell && data) ondropcell?.(cell, data);
			return;
		}
		const hit = pick(event);
		hoverId = null;
		if (!hit) return;
		const kind = event.dataTransfer?.getData('text/plain') as PieceKind | undefined;
		onplaceseal?.(hit.id, kind || undefined);
	}

	function label(piece: BoardPiece) {
		return `Enemy hidden piece on ${cellName(piece.pos)}`;
	}
</script>

<div class="stage" class:armed={armedSeal !== null} bind:this={host} data-ready={ready ? 'true' : 'false'} data-renderer="three">
	<!-- The sealable pieces also get real buttons below, and in play mode the board wrapper handles the keyboard. -->
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_click_events_have_key_events, a11y_no_interactive_element_to_noninteractive_role -->
	<canvas
		bind:this={canvas}
		role="img"
		aria-label="Field Tactics board in 3D"
		class:pickable={hoverId !== null || interactive}
		onpointermove={(event) => {
			if (interactive) return;
			const hit = pick(event);
			hoverId = hit ? hit.id : null;
		}}
		onpointerleave={() => (hoverId = null)}
		onclick={(event) => {
			if (interactive) {
				const cell = pickCell(event);
				if (cell) oncell?.(cell);
				return;
			}
			const hit = pick(event);
			if (hit) onplaceseal?.(hit.id);
		}}
		ondragover={dragOver}
		ondragleave={() => (hoverId = null)}
		ondrop={drop}
	></canvas>
	{#if failed}
		<p class="fallback">This browser can't draw 3D graphics. Pick another style.</p>
	{/if}
	<ul class="sr-only">
		{#each sealable as piece (piece.id)}
			<li>
				<button type="button" aria-label={label(piece)} onfocus={() => (focusId = piece.id)} onblur={() => (focusId = null)} onclick={() => onplaceseal?.(piece.id)}>
					{label(piece)}{seals[piece.id] ? `, stamped as ${pieceName(seals[piece.id])}` : ''}
				</button>
			</li>
		{/each}
	</ul>
	<!-- Source art for the stamp stickers, rasterised once per rank. -->
	<div class="glyph-source" hidden bind:this={glyphHost} aria-hidden="true">
		{#each PIECE_ORDER as kind (kind)}
			<svg data-kind={kind} xmlns="http://www.w3.org/2000/svg" viewBox="0 -8 100 100" width="96" height="96" style="color:#2b2200">
				<PieceGlyph {kind} />
			</svg>
		{/each}
	</div>
</div>

<style>
	.stage {
		position: relative;
		width: 100%;
		aspect-ratio: 22 / 25;
		background: #0e1319;
		overflow: hidden;
	}

	canvas {
		display: block;
		width: 100%;
		height: 100%;
		touch-action: manipulation;
	}

	canvas.pickable {
		cursor: pointer;
	}

	.fallback {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
		margin: 0;
		padding: 1rem;
		text-align: center;
		color: var(--muted, #9aa7b4);
	}

	.sr-only {
		position: absolute;
		width: 1px;
		height: 1px;
		margin: 0;
		padding: 0;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
		list-style: none;
	}
</style>
