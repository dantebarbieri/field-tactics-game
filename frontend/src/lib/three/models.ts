import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import type { PieceKind, Player } from '../engine/types';
import { insigniaCount, insigniaPath } from '../glyphs';
import { PIECES } from '../pieces';
import { TEAM } from '../themes';

/*
 * Every model here is built from basic primitives, so the art is original and
 * carries no third-party license.
 * All of them stand on y = 0 and face -z; the board rotates the enemy half round.
 */

const GOLD = 0xf2c94c;
const SILVER = 0xc9d1d9;
const SKIN = 0xf0c8a0;
const OLIVE = 0x6b7a3a;
const INK = 0x23262f;

const materials = new Map<string, THREE.MeshStandardMaterial>();
const textures = new Map<string, THREE.CanvasTexture>();

interface MaterialOptions {
	rough?: number;
	metal?: number;
	double?: boolean;
}

export function material(color: THREE.ColorRepresentation, options: MaterialOptions = {}) {
	const key = `${new THREE.Color(color).getHexString()}|${options.rough ?? 0.75}|${options.metal ?? 0}|${options.double ? 1 : 0}`;
	let found = materials.get(key);
	if (!found) {
		found = new THREE.MeshStandardMaterial({
			color,
			roughness: options.rough ?? 0.75,
			metalness: options.metal ?? 0,
			flatShading: true,
			side: options.double ? THREE.DoubleSide : THREE.FrontSide
		});
		materials.set(key, found);
	}
	return found;
}

function mesh(geometry: THREE.BufferGeometry, mat: THREE.Material, x = 0, y = 0, z = 0) {
	const part = new THREE.Mesh(geometry, mat);
	part.position.set(x, y, z);
	part.castShadow = true;
	part.receiveShadow = true;
	return part;
}

function palette(owner: Player) {
	const team = TEAM[owner];
	return {
		main: material(team.main),
		dark: material(team.dark),
		light: material(team.light)
	};
}

const skin = () => material(SKIN);
const gold = () => material(GOLD, { rough: 0.35, metal: 0.6 });

function cylinder(rTop: number, rBottom: number, height: number, sides = 10) {
	return new THREE.CylinderGeometry(rTop, rBottom, height, sides);
}

function dome(radius: number) {
	return new THREE.SphereGeometry(radius, 12, 6, 0, Math.PI * 2, 0, Math.PI / 2);
}

/** Small gold rank marks on the chest: stars for generals, bars for field officers, cones for company officers. */
function rankPips(kind: PieceKind, y: number, z: number): THREE.Object3D[] {
	const rank = PIECES[kind].rank;
	if (rank === null) return [];
	const group = rank <= 2 ? 'general' : rank <= 5 ? 'field' : 'company';
	const count = insigniaCount(kind);
	const pips: THREE.Object3D[] = [];
	for (let i = 0; i < count; i++) {
		const offset = i - (count - 1) / 2;
		if (group === 'general') {
			pips.push(mesh(new THREE.OctahedronGeometry(0.05), gold(), offset * 0.105, y, z));
		} else if (group === 'field') {
			pips.push(mesh(new THREE.BoxGeometry(0.2, 0.035, 0.03), gold(), 0, y - offset * 0.07, z));
		} else {
			pips.push(mesh(new THREE.ConeGeometry(0.045, 0.1, 5), gold(), offset * 0.12, y, z));
		}
	}
	return pips;
}

/** `plain` leaves off the hat and rank marks, so a specialist can add its own. */
function soldier(kind: PieceKind, owner: Player, plain = false): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	const rank = PIECES[kind].rank ?? 5;
	const scale = 1.1 - rank * 0.022;

	const body = new THREE.Group();
	body.add(mesh(cylinder(0.21, 0.3, 0.5), team.main, 0, 0.25, 0));
	body.add(mesh(cylinder(0.3, 0.3, 0.05), team.dark, 0, 0.06, 0));
	body.add(mesh(cylinder(0.225, 0.225, 0.04), material(INK), 0, 0.32, 0));
	for (const side of [-1, 1]) {
		const arm = mesh(cylinder(0.055, 0.06, 0.34, 6), team.dark, side * 0.28, 0.3, 0);
		arm.rotation.z = side * 0.18;
		body.add(arm, mesh(new THREE.SphereGeometry(0.06, 8, 6), skin(), side * 0.32, 0.13, 0));
	}
	body.add(mesh(new THREE.SphereGeometry(0.17, 12, 10), skin(), 0, 0.66, 0));
	for (const side of [-1, 1]) {
		body.add(mesh(new THREE.SphereGeometry(0.022, 6, 4), material(INK), side * 0.06, 0.68, -0.155));
	}

	if (plain) {
		// No hat or rank marks.
	} else if (rank <= 2) {
		// Peaked cap with a gold band and badge.
		body.add(mesh(cylinder(0.2, 0.2, 0.12), team.dark, 0, 0.84, 0));
		body.add(mesh(cylinder(0.205, 0.205, 0.035), gold(), 0, 0.8, 0));
		body.add(mesh(new THREE.BoxGeometry(0.3, 0.025, 0.14), material(INK), 0, 0.785, -0.19));
		body.add(mesh(new THREE.OctahedronGeometry(0.04), gold(), 0, 0.86, -0.2));
	} else if (rank <= 5) {
		body.add(mesh(cylinder(0.19, 0.2, 0.1), team.light, 0, 0.83, 0));
		body.add(mesh(cylinder(0.205, 0.205, 0.03), material(SILVER, { metal: 0.5 }), 0, 0.8, 0));
		body.add(mesh(new THREE.BoxGeometry(0.28, 0.025, 0.12), material(INK), 0, 0.785, -0.18));
	} else {
		body.add(mesh(dome(0.2), material(OLIVE), 0, 0.7, 0));
		body.add(mesh(cylinder(0.225, 0.225, 0.025), material(OLIVE), 0, 0.71, 0));
	}

	if (!plain) for (const pip of rankPips(kind, 0.4, -0.245)) body.add(pip);
	body.scale.setScalar(scale);
	g.add(body);
	return g;
}

function airplane(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	g.add(mesh(cylinder(0.2, 0.2, 0.04, 16), team.dark, 0, 0.02, 0));
	g.add(mesh(cylinder(0.035, 0.035, 0.45, 6), material(SILVER), 0, 0.25, 0));

	const hover = new THREE.Group();
	hover.name = 'hover';
	hover.position.y = 0.62;
	const fuselage = mesh(new THREE.CapsuleGeometry(0.1, 0.5, 4, 10), team.main);
	fuselage.rotation.x = Math.PI / 2;
	hover.add(fuselage);
	hover.add(mesh(new THREE.BoxGeometry(0.95, 0.035, 0.22), team.light, 0, 0, -0.02));
	hover.add(mesh(new THREE.BoxGeometry(0.36, 0.03, 0.12), team.light, 0, 0, 0.32));
	hover.add(mesh(new THREE.BoxGeometry(0.03, 0.16, 0.12), team.dark, 0, 0.09, 0.32));
	hover.add(mesh(new THREE.SphereGeometry(0.075, 8, 6), material(0x9fd3ff, { rough: 0.2 }), 0, 0.09, -0.1));
	const prop = mesh(new THREE.BoxGeometry(0.34, 0.03, 0.02), material(INK), 0, 0, -0.43);
	prop.name = 'prop';
	hover.add(prop);
	g.add(hover);
	return g;
}

function tank(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	g.add(mesh(new RoundedBoxGeometry(0.6, 0.2, 0.8, 2, 0.04), team.main, 0, 0.2, 0));
	for (const side of [-1, 1]) {
		g.add(mesh(new RoundedBoxGeometry(0.16, 0.22, 0.92, 2, 0.06), material(INK), side * 0.37, 0.12, 0));
		g.add(mesh(new THREE.BoxGeometry(0.03, 0.02, 0.8), material(SILVER), side * 0.46, 0.14, 0));
	}
	g.add(mesh(cylinder(0.2, 0.22, 0.14, 12), team.light, 0, 0.38, 0.05));
	const barrel = mesh(cylinder(0.035, 0.045, 0.52, 8), team.dark, 0, 0.4, -0.36);
	barrel.rotation.x = Math.PI / 2;
	g.add(barrel);
	g.add(mesh(new THREE.SphereGeometry(0.06, 8, 6), team.dark, 0, 0.48, 0.1));
	return g;
}

function cavalry(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	const horse = material(0x8a5a36);
	const mane = material(0x3d2a1b);
	g.add(mesh(new RoundedBoxGeometry(0.32, 0.3, 0.64, 2, 0.07), horse, 0, 0.46, 0.04));
	g.add(mesh(new THREE.BoxGeometry(0.34, 0.06, 0.3), team.main, 0, 0.62, 0.04));
	const neck = mesh(new THREE.BoxGeometry(0.15, 0.32, 0.15), horse, 0, 0.66, -0.3);
	neck.rotation.x = -0.45;
	g.add(neck);
	g.add(mesh(new THREE.BoxGeometry(0.15, 0.15, 0.27), horse, 0, 0.8, -0.44));
	g.add(mesh(new THREE.BoxGeometry(0.04, 0.28, 0.1), mane, 0, 0.74, -0.24));
	g.add(mesh(new THREE.BoxGeometry(0.07, 0.07, 0.2), mane, 0, 0.5, 0.42));
	for (const x of [-0.1, 0.1]) {
		for (const z of [-0.2, 0.28]) {
			g.add(mesh(new THREE.BoxGeometry(0.075, 0.32, 0.075), mane, x, 0.16, z));
		}
	}
	g.add(mesh(cylinder(0.1, 0.13, 0.24, 8), team.main, 0, 0.8, 0.04));
	g.add(mesh(new THREE.SphereGeometry(0.1, 10, 8), skin(), 0, 1.01, 0.04));
	g.add(mesh(dome(0.115), team.dark, 0, 1.03, 0.04));
	return g;
}

/**
 * A combination spanner lying along x: a ring end on the left, an open jaw on the
 * right. It is the Engineer's mark in every style, so it never reads as a Mine.
 * `length` is the overall length; the group is tilted 45 degrees.
 */
export function wrench(length = 0.34, color: THREE.ColorRepresentation = GOLD): THREE.Group {
	const g = new THREE.Group();
	const mat = material(color, { rough: 0.35, metal: 0.6 });
	const head = length * 0.17;
	const tube = length * 0.075;
	const reach = length / 2 - head - tube;
	g.add(mesh(new THREE.BoxGeometry(reach * 2, tube * 1.7, tube * 1.2), mat));
	g.add(mesh(new THREE.TorusGeometry(head * 0.9, tube, 6, 12), mat, -reach, 0, 0));
	const jaw = mesh(new THREE.TorusGeometry(head, tube, 6, 12, Math.PI * 1.5), mat, reach, 0, 0);
	jaw.rotation.z = Math.PI / 4;
	g.add(jaw);
	g.rotation.z = Math.PI / 4;
	return g;
}

function engineer(owner: Player): THREE.Group {
	const g = soldier('second_lieutenant', owner, true);
	const body = g.children[0] as THREE.Group;
	const hat = material(0xf6c026);
	body.add(mesh(dome(0.2), hat, 0, 0.72, 0), mesh(cylinder(0.24, 0.24, 0.025), hat, 0, 0.72, 0));
	body.add(mesh(new THREE.BoxGeometry(0.05, 0.05, 0.3), hat, 0, 0.93, 0));
	const tool = wrench(0.4);
	tool.position.set(0, 0.4, -0.245);
	body.add(tool);
	return g;
}

function spy(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	const coat = material(0x3a3f4b);
	g.add(mesh(cylinder(0.2, 0.31, 0.56, 8), coat, 0, 0.28, 0));
	g.add(mesh(new THREE.TorusGeometry(0.2, 0.05, 6, 10), team.main, 0, 0.55, 0).rotateX(Math.PI / 2));
	g.add(mesh(new THREE.BoxGeometry(0.1, 0.18, 0.06), team.main, -0.06, 0.45, -0.19));
	g.add(mesh(new THREE.SphereGeometry(0.16, 12, 10), skin(), 0, 0.7, 0));
	g.add(mesh(new THREE.BoxGeometry(0.26, 0.05, 0.03), material(0x0d0f14), 0, 0.72, -0.15));
	g.add(mesh(cylinder(0.27, 0.27, 0.025, 14), material(INK), 0, 0.82, 0));
	g.add(mesh(cylinder(0.14, 0.16, 0.14, 12), material(INK), 0, 0.89, 0));
	g.add(mesh(cylinder(0.162, 0.162, 0.035, 12), team.main, 0, 0.84, 0));
	return g;
}

function mine(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	const shell = material(0x4b505c, { metal: 0.3, rough: 0.5 });
	g.add(mesh(cylinder(0.36, 0.38, 0.07, 16), team.dark, 0, 0.035, 0));
	g.add(mesh(dome(0.3), shell, 0, 0.07, 0));
	g.add(mesh(new THREE.TorusGeometry(0.3, 0.025, 6, 20), team.main, 0, 0.09, 0).rotateX(Math.PI / 2));
	for (let i = 0; i < 6; i++) {
		const angle = (i / 6) * Math.PI * 2;
		const spike = mesh(new THREE.ConeGeometry(0.045, 0.14, 6), shell);
		spike.position.set(Math.cos(angle) * 0.16, 0.27, Math.sin(angle) * 0.16);
		spike.rotation.set(Math.sin(angle) * 0.55, 0, -Math.cos(angle) * 0.55);
		g.add(spike);
	}
	g.add(mesh(new THREE.SphereGeometry(0.06, 8, 6), material(0xe0483a, { rough: 0.3 }), 0, 0.36, 0));
	return g;
}

/** A flag cloth that can ripple: keep the rest position so each frame is computed from scratch. */
export function makeCloth(color: THREE.ColorRepresentation, width = 0.5, height = 0.34) {
	const geometry = new THREE.PlaneGeometry(width, height, 12, 4);
	geometry.translate(width / 2, 0, 0);
	const cloth = new THREE.Mesh(geometry, material(color, { double: true, rough: 0.9 }));
	cloth.castShadow = true;
	cloth.userData.base = Float32Array.from(geometry.attributes.position.array as ArrayLike<number>);
	cloth.userData.width = width;
	return cloth;
}

export function rippleCloth(cloth: THREE.Mesh, time: number, amount = 0.07) {
	const base = cloth.userData.base as Float32Array;
	const width = cloth.userData.width as number;
	const position = cloth.geometry.attributes.position as THREE.BufferAttribute;
	for (let i = 0; i < position.count; i++) {
		const x = base[i * 3];
		const k = x / width;
		position.setZ(i, Math.sin(x * 11 - time * 5) * amount * k);
		position.setY(i, base[i * 3 + 1] + Math.sin(x * 8 - time * 4) * amount * 0.4 * k);
	}
	position.needsUpdate = true;
	cloth.geometry.computeVertexNormals();
}

function regiment(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	g.add(mesh(cylinder(0.34, 0.38, 0.1, 14), team.dark, 0, 0.05, 0));
	g.add(mesh(cylinder(0.2, 0.26, 0.12, 10), team.main, 0, 0.16, 0));
	g.add(mesh(cylinder(0.025, 0.03, 1.0, 6), material(SILVER, { metal: 0.5 }), 0, 0.72, 0));
	g.add(mesh(new THREE.SphereGeometry(0.055, 8, 6), gold(), 0, 1.24, 0));
	const cloth = makeCloth(TEAM[owner].main);
	cloth.name = 'cloth';
	cloth.position.set(0.03, 1.02, 0);
	g.add(cloth);
	return g;
}

const HEIGHTS: Partial<Record<PieceKind, number>> = {
	general: 1.0,
	lt_general: 0.98,
	major_general: 0.96,
	colonel: 0.94,
	lt_colonel: 0.92,
	major: 0.9,
	captain: 0.88,
	first_lieutenant: 0.86,
	second_lieutenant: 0.84,
	airplane: 0.8,
	tank: 0.55,
	cavalry: 1.15,
	engineer: 0.95,
	spy: 0.97,
	mine: 0.45,
	flag: 1.3
};

export function modelHeight(kind: PieceKind): number {
	return HEIGHTS[kind] ?? 1;
}

export function buildModel(kind: PieceKind, owner: Player): THREE.Group {
	switch (kind) {
		case 'airplane':
			return airplane(owner);
		case 'tank':
			return tank(owner);
		case 'cavalry':
			return cavalry(owner);
		case 'engineer':
			return engineer(owner);
		case 'spy':
			return spy(owner);
		case 'mine':
			return mine(owner);
		case 'flag':
			return regiment(owner);
		default:
			return soldier(kind, owner);
	}
}

/** What the opponent sees of a piece: a plain block in the owner's colors. */
export function buildHidden(owner: Player): THREE.Group {
	const g = new THREE.Group();
	const team = palette(owner);
	g.add(mesh(cylinder(0.36, 0.38, 0.06, 14), team.dark, 0, 0.03, 0));
	g.add(mesh(new RoundedBoxGeometry(0.62, 0.5, 0.62, 3, 0.1), team.main, 0, 0.31, 0));
	g.add(mesh(new RoundedBoxGeometry(0.5, 0.06, 0.5, 2, 0.02), team.light, 0, 0.58, 0));
	return g;
}

export function hiddenHeight() {
	return 0.62;
}

export function labelTexture(text: string, fg = '#10141c', bg = '#f5d76e', shape: 'pill' | 'circle' = 'pill') {
	const key = `${text}|${fg}|${bg}|${shape}`;
	const cached = textures.get(key);
	if (cached) return cached;
	const w = shape === 'circle' ? 96 : 128;
	const h = shape === 'circle' ? 96 : 64;
	const canvas = document.createElement('canvas');
	canvas.width = w * 2;
	canvas.height = h * 2;
	const ctx = canvas.getContext('2d')!;
	ctx.scale(2, 2);
	ctx.fillStyle = bg;
	ctx.strokeStyle = 'rgba(10,12,18,0.85)';
	ctx.lineWidth = 5;
	ctx.beginPath();
	if (shape === 'circle') {
		ctx.arc(w / 2, h / 2, w / 2 - 5, 0, Math.PI * 2);
	} else {
		ctx.roundRect(5, 5, w - 10, h - 10, 18);
	}
	ctx.fill();
	ctx.stroke();
	ctx.fillStyle = fg;
	ctx.font = `700 ${text.length > 3 ? 24 : text.length > 2 ? 28 : 34}px system-ui, sans-serif`;
	ctx.textAlign = 'center';
	ctx.textBaseline = 'middle';
	ctx.fillText(text, w / 2, h / 2 + 2);
	const texture = new THREE.CanvasTexture(canvas);
	texture.colorSpace = THREE.SRGBColorSpace;
	texture.anisotropy = 4;
	textures.set(key, texture);
	return texture;
}

/** A label that always faces the camera and never hides behind other pieces. */
export function labelSprite(texture: THREE.CanvasTexture, height: number) {
	const sprite = new THREE.Sprite(new THREE.SpriteMaterial({ map: texture, depthTest: false, transparent: true }));
	const image = texture.image as HTMLCanvasElement;
	sprite.scale.set((height * image.width) / image.height, height, 1);
	sprite.renderOrder = 10;
	return sprite;
}

export function rankLabel(kind: PieceKind | null, height = 0.26) {
	const text = kind ? PIECES[kind].short : '?';
	return labelSprite(labelTexture(text, '#10141c', kind ? '#f4f1e6' : '#e8e8e8'), height);
}

/** A small enamel cap badge, readable even when the soldier faces away. */
export function capBadge(kind: PieceKind | null, paint: Player) {
	const key = `cap:${paint}:${kind}`;
	let texture = textures.get(key);
	if (!texture) {
		const canvas = document.createElement('canvas');
		canvas.width = canvas.height = 200;
		const ctx = canvas.getContext('2d')!;
		ctx.scale(2, 2);
		ctx.fillStyle = TEAM[paint].dark;
		ctx.beginPath();
		ctx.roundRect(4, 4, 92, 92, 25);
		ctx.fill();
		ctx.strokeStyle = kind ? '#ffda79' : TEAM[paint].light;
		ctx.lineWidth = 6;
		ctx.stroke();
		ctx.fillStyle = '#fff9e1';
		if (kind) {
			ctx.translate(50, 50);
			ctx.scale(1.15, 1.15);
			ctx.translate(-50, -42);
			ctx.fill(new Path2D(insigniaPath(kind)));
		} else {
			ctx.font = '800 78px system-ui';
			ctx.textAlign = 'center';
			ctx.fillText('?', 50, 78);
		}
		texture = new THREE.CanvasTexture(canvas);
		texture.colorSpace = THREE.SRGBColorSpace;
		textures.set(key, texture);
	}
	return labelSprite(texture, kind ? 0.51 : 0.4);
}

/** Edge lettering turns toward the viewer, but can be obscured by pieces. */
export function edgeLetter(text: string) {
	let texture = textures.get(text);
	if (!texture) {
		const canvas = document.createElement('canvas');
		canvas.width = canvas.height = 64;
		const ctx = canvas.getContext('2d')!;
		ctx.font = '700 54px system-ui';
		ctx.textAlign = 'center';
		ctx.fillStyle = '#ffe5a5';
		ctx.fillText(text, 32, 49);
		texture = new THREE.CanvasTexture(canvas);
		texture.colorSpace = THREE.SRGBColorSpace;
		textures.set(text, texture);
	}
	const sprite = labelSprite(texture, 0.26);
	sprite.material.depthTest = true;
	sprite.material.depthWrite = false;
	return sprite;
}

/** Frees the geometries and sprite materials of a removed model; shared materials and textures stay cached. */
export function disposeObject(object: THREE.Object3D) {
	object.traverse((child) => {
		const part = child as THREE.Mesh | THREE.Sprite;
		if ((part as THREE.Mesh).isMesh) (part as THREE.Mesh).geometry.dispose();
		if ((part as THREE.Sprite).isSprite) (part as THREE.Sprite).material.dispose();
	});
}

export function disposeAll() {
	for (const mat of materials.values()) mat.dispose();
	for (const texture of textures.values()) texture.dispose();
	materials.clear();
	textures.clear();
}
