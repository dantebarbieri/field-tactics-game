<script lang="ts">
	import * as THREE from 'three';
	import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
	import { onMount } from 'svelte';
	import type { BoardMark, BoardPiece } from '#lib/boardTypes.ts';
	import { paintFor, type Paint } from '#lib/colors.ts';
	import { colors } from '#lib/colors.svelte.ts';
	import type { PieceKind, Player, Pos } from '#lib/engine/types.ts';
	import { boardLabels, CELL, geometryFor } from '#lib/geometry.ts';
	import { isInsignia } from '#lib/glyphs.ts';
	import { motion } from '#lib/motion.svelte.ts';
	import { pieceName } from '#lib/pieces.ts';
	import { TEAM } from '#lib/themes.ts';
	import { aimCamera, DEFAULT_TILT, MAX_TILT, MIN_TILT } from '#lib/three/camera.ts';
	import { capBadge, disposeAll, disposeObject, edgeLetter, material, rippleCloth } from '#lib/three/models.ts';
	import { disposeGhosts, ghostify, stampPad } from '#lib/three/ghost.ts';
	import { getModelSet } from '#lib/three/sets.ts';

	// The 3D board is Field Tactics only.
	const geometry = geometryFor('field_tactics');
	const { cellCenter, cellName, cellRect, isHq } = geometry;
	const allCells = () => geometry.allCells();
	const BOARD_WIDTH = geometry.width;
	const BOARD_HEIGHT = geometry.height;
	const BRIDGE_COLS = geometry.bridgeCols;
	let {
		variant,
		azimuth = $bindable(0),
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
		ondropcell,
		onhover
	}: {
		/** A model set id from `MODEL_SETS`. */
		variant?: string;
		/** View angle in degrees, for the play board's keyboard cursor. */
		azimuth?: number;
		perspective?: Player;
		/**
		 * Whose army is "mine" for coloring: `null` for a spectator, who sees fixed
		 * army colors. Defaults to the player the board faces.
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
		/** Play mode: the pointer is over a cell, or `null` when it leaves the board. */
		onhover?: (pos: Pos | null, event: PointerEvent) => void;
	} = $props();

	interface Entry {
		id: number;
		owner: Player;
		/** The paint the current model was built with, so a color change rebuilds it. */
		paint: Paint;
		pos: Pos;
		group: THREE.Group;
		model: THREE.Object3D | null;
		label: THREE.Sprite | null;
		seal: THREE.Object3D | null;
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

	let tilt = $state(DEFAULT_TILT);
	let drag: { id: number; x: number; y: number; angle: number; tilt: number } | null = null;
	let orbiting = $state(false);
	let suppressClick = false;
	let previewName = $state('');
	const DIRECTIONAL = new Set<PieceKind>(['airplane', 'tank', 'cavalry']);

	let host = $state<HTMLDivElement>();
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
		fill.addColorStop(0, '#207b92');
		fill.addColorStop(0.45, '#45c6cc');
		fill.addColorStop(1, '#126888');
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

		const wood = material(0x774333, { rough: 0.42 });
		const woodDark = material(0x3b2330);
		const brass = material(0xffce70, { metal: 0.32, rough: 0.3 });
		const grass = [material(0x579181), material(0x78ab86)];
		const sand = material(0xf5d9a3);

		// Walnut rails with brass stringing and four pinned corner plates.
		boardGroup.add(box(6.9, 0.3, 9.3, woodDark, 0, -0.3, 0), box(6.87, 0.035, 9.27, brass, 0, -0.155, 0));
		for (const side of [-1, 1]) {
			boardGroup.add(box(0.4, 0.2, 8.4, wood, side * 3.2, -0.05), box(6.8, 0.2, 0.4, wood, 0, -0.05, side * 4.4));
			for (const inset of [0.055, 0.34]) {
				boardGroup.add(box(0.022, 0.015, 8.9, brass, side * (3 + inset), 0.055), box(6.5, 0.015, 0.022, brass, 0, 0.055, side * (4.2 + inset)));
			}
			for (const end of [-1, 1]) {
				const x = side * 3.2;
				const z = end * 4.4;
				boardGroup.add(box(0.405, 0.23, 0.405, brass, x, -0.04, z));
				const inlay = box(0.2, 0.025, 0.2, woodDark, x, 0.08, z);
				inlay.rotation.y = Math.PI / 4;
				boardGroup.add(inlay, box(0.07, 0.025, 0.07, brass, x, 0.1, z));
			}
		}

		const { files, ranks } = boardLabels(geometry, perspective);
		for (const side of [-1, 1]) {
			for (const { text, x } of files) {
				const letter = edgeLetter(text);
				letter.position.set((x - BOARD_WIDTH / 2) / CELL, 0.17, side * 4.43);
				boardGroup.add(letter);
			}
			for (const { text, y } of ranks) {
				const number = edgeLetter(text);
				number.position.set(side * 3.2, 0.13, (y - BOARD_HEIGHT / 2) / CELL);
				boardGroup.add(number);
			}
		}

		for (const cell of allCells()) {
			const rect = cellRect(cell, perspective);
			const x = (rect.x + rect.width / 2 - BOARD_WIDTH / 2) / CELL;
			const z = (rect.y + rect.height / 2 - BOARD_HEIGHT / 2) / CELL;
			const hq = isHq(cell);
			const tile = new THREE.Mesh(
				new RoundedBoxGeometry(rect.width / CELL - 0.012, 0.15, rect.height / CELL - 0.012, 1, 0.04),
				hq ? sand : grass[(cell.row + cell.col) % 2]
			);
			tile.position.set(x, -0.075, z);
			tile.receiveShadow = true;
			boardGroup.add(tile);
			if (hq) {
				// One continuous camp: a single raised pad with a team-colored border.
				const owner: Player = cell.row === 0 ? 'north' : 'south';
				const trim = material(TEAM[paintFor(owner, viewer, colors.mode)].main);
				for (const side of [-1, 1]) {
					const diamond = box(0.19, 0.015, 0.19, trim, x + side * 0.68, 0.01, z);
					diamond.rotation.y = Math.PI / 4;
					boardGroup.add(diamond, box(0.08, 0.012, 0.08, brass, diamond.position.x, 0.025, z));
				}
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
				for (const z of [-0.3, -0.1, 0.1, 0.3]) {
					bridge.add(box(0.07, 0.26, 0.07, woodDark, side * edge, 0.13, z), box(0.085, 0.04, 0.085, brass, side * edge, 0.27, z));
				}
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
		// The stamp copies the active model set and army color, so it is redrawn with the piece.
		clearSeal(entry);
		if (entry.model) {
			entry.group.remove(entry.model);
			disposeObject(entry.model);
		}
		if (entry.label) {
			entry.group.remove(entry.label);
			disposeObject(entry.label);
		}
		const models = getModelSet(variant);
		const paint = paintFor(entry.owner, viewer, colors.mode);
		const model = kind ? models.build(kind, paint) : models.buildHidden(paint);
		entry.model = model;
		entry.paint = paint;
		entry.shown = kind;
		entry.setId = models.id;
		entry.cloth = (model.getObjectByName('cloth') as THREE.Mesh | undefined) ?? null;
		entry.hover = model.getObjectByName('hover') ?? null;
		entry.prop = model.getObjectByName('prop') ?? null;
		entry.group.add(model);
		const label = kind && !isInsignia(kind) ? null : capBadge(kind, paint);
		if (label) label.position.set(0, kind ? models.height(kind) : models.hiddenHeight(), 0);
		entry.label = label;
		if (label) entry.group.add(label);
	}

	/** A gold copy of the piece's own model, floating on a gold pad above the hidden piece it was stamped on. */
	function buildStamp(entry: Entry, kind: PieceKind): THREE.Group {
		const models = getModelSet(variant);
		const ghost = models.build(kind, entry.paint);
		ghostify(ghost);
		ghost.scale.setScalar(0.62);
		ghost.rotation.y = yawFor(kind, entry.owner);
		const stamp = new THREE.Group();
		const pad = stampPad();
		stamp.add(pad, ghost);
		stamp.position.set(0, models.hiddenHeight() + 0.04, 0);
		return stamp;
	}

	function clearSeal(entry: Entry) {
		if (entry.seal) {
			entry.group.remove(entry.seal);
			disposeObject(entry.seal);
			entry.seal = null;
		}
		entry.sealKind = null;
	}

	function setSeal(entry: Entry, kind: PieceKind | null) {
		if (entry.sealKind === kind) return;
		clearSeal(entry);
		entry.sealKind = kind;
		// The floating "?" would sit on top of the stamped model.
		if (entry.label) entry.label.visible = kind === null;
		if (kind) {
			entry.seal = buildStamp(entry, kind);
			entry.group.add(entry.seal);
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
					paint: paintFor(piece.owner, viewer, colors.mode),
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
				entry.paint !== paintFor(entry.owner, viewer, colors.mode)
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
		aimCamera(camera, azimuth, tilt);
		dirty = true;
	}

	function orbit(angle: number, elevation: number) {
		azimuth = angle % 360;
		tilt = THREE.MathUtils.clamp(elevation, MIN_TILT, MAX_TILT);
		aimCamera(camera, azimuth, tilt);
		dirty = true;
	}

	function startDrag(event: PointerEvent) {
		if (!canvas || !ready || !event.isPrimary || event.button !== 0) return;
		suppressClick = false;
		drag = { id: event.pointerId, x: event.clientX, y: event.clientY, angle: azimuth, tilt };
		canvas.setPointerCapture(event.pointerId);
	}

	function movePointer(event: PointerEvent) {
		if (!canvas || !ready || !event.isPrimary) return;
		if (drag && drag.id === event.pointerId) {
			const dx = event.clientX - drag.x;
			const dy = event.clientY - drag.y;
			if (!orbiting && Math.hypot(dx, dy) < 6) return;
			if (!orbiting) {
				orbiting = true;
				suppressClick = true;
				hoverId = null;
				previewName = '';
				onhover?.(null, event);
			}
			orbit(drag.angle - dx * 180 / canvas.clientWidth, drag.tilt + dy * 90 / canvas.clientHeight);
		} else if (interactive) {
			onhover?.(pickCell(event), event);
		} else {
			const hit = pick(event);
			hoverId = hit?.sealable ? hit.id : null;
			previewName = hit ? pieceName(hit.shown) : '';
		}
	}

	function endDrag(event: PointerEvent) {
		if (drag?.id !== event.pointerId) return;
		drag = null;
		orbiting = false;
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
		if (!canvas || !camera) return null;
		const rect = canvas.getBoundingClientRect();
		pointer.set(((event.clientX - rect.left) / rect.width) * 2 - 1, -((event.clientY - rect.top) / rect.height) * 2 + 1);
		raycaster.setFromCamera(pointer, camera);
		const targets = [...entries.values()].filter((entry) => entry.group.visible).map((entry) => entry.group);
		const hit = raycaster.intersectObjects(targets, true).find((result) => result.object.visible);
		if (!hit) return null;
		let node: THREE.Object3D | null = hit.object;
		while (node && node.userData.entryId === undefined) node = node.parent;
		return node ? (entries.get(node.userData.entryId as number) ?? null) : null;
	}

	const ground = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);

	/** The cell under the pointer: a piece's own cell if one is hit, otherwise the board point behind the pointer. */
	function pickCell(event: { clientX: number; clientY: number }): Pos | null {
		if (!canvas || !camera) return null;
		const hit = pick(event);
		if (hit) return hit.pos;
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
			renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true });
		} catch {
			failed = true;
			return;
		}
		renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
		renderer.setClearColor(0x0e1319, 0);
		renderer.shadowMap.enabled = true;
		renderer.shadowMap.type = THREE.PCFShadowMap;

		scene = new THREE.Scene();
		camera = new THREE.PerspectiveCamera(32, 1, 0.1, 100);
		scene.add(new THREE.HemisphereLight(0xe6f0ff, 0x785449, 1.8));
		const sun = new THREE.DirectionalLight(0xffefdb, 2.2);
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
			disposeGhosts();
			renderer?.dispose();
			renderer = null;
			ready = false;
		};
	});

	$effect(() => {
		if (!mounted) return;
		void perspective;
		void viewer;
		void colors.mode;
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
		void colors.mode;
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
		hoverId = hit?.sealable ? hit.id : null;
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
		if (!hit?.sealable) return;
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
		title={interactive ? undefined : previewName}
		class:pickable={hoverId !== null || interactive}
		class:orbiting
		onpointerdown={startDrag}
		onpointermove={movePointer}
		onpointerup={endDrag}
		onpointercancel={endDrag}
		onlostpointercapture={endDrag}
		onpointerleave={(event) => {
			hoverId = null;
			previewName = '';
			if (interactive) onhover?.(null, event);
		}}
		onclick={(event) => {
			if (suppressClick || !ready) return;
			if (interactive) {
				const cell = pickCell(event);
				if (cell) oncell?.(cell);
				return;
			}
			const hit = pick(event);
			if (hit?.sealable) onplaceseal?.(hit.id);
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
					{label(piece)}{seals[piece.id] ? `, stamped as ${pieceName(seals[piece.id])} (your guess)` : ''}
				</button>
			</li>
		{/each}
	</ul>
</div>

{#if ready}
	<div class="camera" role="group" aria-label="3D camera">
		<span>Drag to orbit</span>
		<button type="button" title="Orbit left" aria-label="Orbit left" onclick={() => orbit(azimuth - 30, tilt)}>↶</button>
		<button type="button" title="Orbit right" aria-label="Orbit right" onclick={() => orbit(azimuth + 30, tilt)}>↷</button>
		<button type="button" title="Raise camera" aria-label="Raise camera" disabled={tilt >= MAX_TILT} onclick={() => orbit(azimuth, tilt + 10)}>↑</button>
		<button type="button" title="Lower camera" aria-label="Lower camera" disabled={tilt <= MIN_TILT} onclick={() => orbit(azimuth, tilt - 10)}>↓</button>
		<button type="button" title="Reset camera" aria-label="Reset camera" onclick={() => orbit(0, DEFAULT_TILT)}>Reset</button>
	</div>
{/if}

<style>
	.stage {
		position: relative;
		width: 100%;
		aspect-ratio: 22 / 25;
		background: radial-gradient(ellipse, #274351, #141f2a 62%, #0e1319 85%);
		border-radius: 14px;
		overflow: hidden;
	}

	canvas {
		display: block;
		width: 100%;
		height: 100%;
		touch-action: pan-y pinch-zoom;
		cursor: grab;
	}

	canvas.pickable {
		cursor: pointer;
	}

	canvas.orbiting { cursor: grabbing; }

	.camera {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: center;
		gap: 0.3rem;
		color: var(--muted);
		font-size: 0.82rem;
		container-type: inline-size;
	}
	.camera span { margin-right: 0.4rem; }
	@container (width < 22rem) {
		.camera span { display: none; }
	}
	.camera button {
		cursor: pointer;
		min-width: 2.75rem;
		min-height: 2.75rem;
		border-radius: 10px;
		border: 1px solid var(--line);
		color: var(--text);
		background: var(--panel);
	}
	.camera button:not(:last-child) { font-size: 1.2rem; }
	.camera button:hover { background: var(--panel-2); }
	.camera button:disabled { opacity: 0.45; cursor: default; }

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
