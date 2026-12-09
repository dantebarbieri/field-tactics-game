import * as THREE from 'three';
import type { PieceKind, Player } from '../../engine/types';
import { PIECES } from '../../pieces';
import { TEAM } from '../../themes';
import { makeCloth, material, wrench } from '../models';
import type { ModelSet } from '../sets';

/*
 * Blocky voxel set: everything is a BoxGeometry, flat shaded, like a toy brick
 * or a voxel game. Marks that identify a rank sit on the TOP of the hat, because
 * the fixed 62 degree camera sees tops almost square-on and front faces squashed.
 * Every model stands on a studded team-coloured plate and faces -z.
 */

const GOLD = 0xf2c94c;
const SILVER = 0xdde3ea;
const SKIN = 0xe9b98c;
const OLIVE = 0x667a36;
const INK = 0x20232b;
const COAT = 0x30343f;
const GLASS = 0x9fd3ff;
const HARD_HAT = 0xf6c026;
const HORSE = 0x8a5a36;
const MANE = 0x3d2a1b;

/** A box whose bottom face sits at `y`, so blocks stack the way bricks do. */
function block(w: number, h: number, d: number, mat: THREE.Material, x = 0, y = 0, z = 0) {
	const part = new THREE.Mesh(new THREE.BoxGeometry(w, h, d), mat);
	part.position.set(x, y + h / 2, z);
	part.castShadow = true;
	part.receiveShadow = true;
	return part;
}

function palette(owner: Player) {
	const team = TEAM[owner];
	return { main: material(team.main), dark: material(team.dark), light: material(team.light) };
}

const gold = () => material(GOLD, { rough: 0.4, metal: 0.3 });
const silver = () => material(SILVER, { rough: 0.4, metal: 0.2 });

/** The studded plate every piece stands on; its top is at y = 0.06. */
function plate(owner: Player, w = 0.66, d = 0.66) {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(block(w, 0.06, d, team.dark));
	for (const sx of [-1, 1]) {
		for (const sz of [-1, 1]) g.add(block(0.1, 0.035, 0.1, team.light, sx * (w / 2 - 0.09), 0.06, sz * (d / 2 - 0.09)));
	}
	return g;
}

function groupOf(rank: number) {
	return rank <= 2 ? 'general' : rank <= 5 ? 'field' : 'company';
}

/** How many marks a rank carries: 3, 2 or 1 within its group. */
function markCount(rank: number) {
	return 3 - (rank - (rank <= 2 ? 0 : rank <= 5 ? 3 : 6));
}

/** A voxel star: a plus with a taller middle. */
function star(y: number, x: number, z: number) {
	const g = new THREE.Group();
	g.add(block(0.115, 0.03, 0.035, gold(), x, y, z), block(0.035, 0.03, 0.115, gold(), x, y, z), block(0.06, 0.05, 0.06, gold(), x, y, z));
	return g;
}

/** A flat chevron with its point toward the back of the head, so it reads as a ^ from the camera. */
function chevron(y: number, z: number) {
	const g = new THREE.Group();
	const phi = 0.75;
	const length = 0.15;
	for (const side of [-1, 1]) {
		const arm = block(length, 0.03, 0.04, gold(), side * (length / 2) * Math.sin(phi), y, z - (length / 2) * Math.cos(phi));
		arm.rotation.y = side * (Math.PI / 2 - phi);
		g.add(arm);
	}
	return g;
}

/** Rank marks laid flat on the top of the hat. */
function topMarks(kind: PieceKind, y: number, z = 0): THREE.Object3D[] {
	const rank = PIECES[kind].rank;
	if (rank === null) return [];
	const count = markCount(rank);
	const marks: THREE.Object3D[] = [];
	for (let i = 0; i < count; i++) {
		const offset = i - (count - 1) / 2;
		if (groupOf(rank) === 'general') marks.push(star(y, offset * 0.12, z));
		else if (groupOf(rank) === 'field') marks.push(block(0.27, 0.03, 0.045, silver(), 0, y, z + offset * 0.085));
		else marks.push(chevron(y, z + offset * 0.1 + 0.02));
	}
	return marks;
}

/** Legs, torso, arms, head and a plate; the hat is added by the caller (head top is y = 0.86). */
function person(owner: Player, torso?: THREE.Material, legs?: THREE.Material): THREE.Group {
	const team = palette(owner);
	const coat = torso ?? team.main;
	const skin = material(SKIN);
	const g = new THREE.Group();
	g.add(plate(owner));
	for (const side of [-1, 1]) {
		g.add(block(0.16, 0.22, 0.18, legs ?? team.dark, side * 0.1, 0.06, 0));
		g.add(block(0.12, 0.22, 0.14, coat, side * 0.28, 0.36, 0));
		g.add(block(0.12, 0.08, 0.14, skin, side * 0.28, 0.28, 0));
	}
	g.add(block(0.44, 0.3, 0.26, coat, 0, 0.28, 0));
	g.add(block(0.45, 0.04, 0.27, material(INK), 0, 0.28, 0));
	g.add(block(0.3, 0.28, 0.28, skin, 0, 0.58, 0));
	for (const side of [-1, 1]) g.add(block(0.055, 0.055, 0.02, material(INK), side * 0.075, 0.7, -0.15));
	return g;
}

function officer(kind: PieceKind, owner: Player): THREE.Group {
	const team = palette(owner);
	const rank = PIECES[kind].rank ?? 8;
	const g = person(owner);
	const ink = material(INK);

	if (groupOf(rank) === 'general') {
		g.add(block(0.34, 0.04, 0.32, gold(), 0, 0.86, 0));
		g.add(block(0.32, 0.1, 0.3, team.dark, 0, 0.9, 0));
		g.add(block(0.4, 0.04, 0.36, team.dark, 0, 1.0, 0));
		g.add(block(0.3, 0.025, 0.14, ink, 0, 0.87, -0.2));
		g.add(block(0.07, 0.07, 0.03, gold(), 0, 0.9, -0.17));
		for (const side of [-1, 1]) g.add(block(0.17, 0.04, 0.2, gold(), side * 0.275, 0.58, 0));
		for (const mark of topMarks(kind, 1.04)) g.add(mark);
	} else if (groupOf(rank) === 'field') {
		g.add(block(0.32, 0.1, 0.3, team.light, 0, 0.86, 0));
		g.add(block(0.34, 0.03, 0.32, silver(), 0, 0.86, 0));
		g.add(block(0.34, 0.025, 0.3, team.light, 0, 0.96, 0));
		g.add(block(0.3, 0.025, 0.13, ink, 0, 0.87, -0.19));
		for (const side of [-1, 1]) g.add(block(0.15, 0.035, 0.17, silver(), side * 0.275, 0.58, 0));
		for (const mark of topMarks(kind, 0.985)) g.add(mark);
	} else {
		const olive = material(OLIVE);
		g.add(block(0.32, 0.1, 0.3, olive, 0, 0.86, 0));
		g.add(block(0.4, 0.03, 0.38, olive, 0, 0.86, 0));
		for (const mark of topMarks(kind, 0.96)) g.add(mark);
	}
	g.scale.setScalar(1.1 - rank * 0.018);
	return g;
}

function engineer(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = person(owner);
	const hat = material(HARD_HAT);
	g.add(block(0.33, 0.1, 0.31, hat, 0, 0.86, 0));
	g.add(block(0.4, 0.03, 0.4, hat, 0, 0.86, 0));
	g.add(block(0.07, 0.05, 0.33, hat, 0, 0.96, 0));
	g.add(block(0.08, 0.06, 0.04, material(0xfff3b0, { rough: 0.3 }), 0, 0.88, -0.2));
	g.add(block(0.46, 0.05, 0.27, team.light, 0, 0.4, 0));
	const holder = new THREE.Group();
	const tool = wrench(0.7, 0xe9eef5);
	tool.rotation.z = Math.PI / 2 - 0.35;
	holder.add(tool);
	holder.position.set(0.4, 0.5, -0.12);
	holder.rotation.x = 0.6;
	g.add(holder);
	return g;
}

function spy(owner: Player): THREE.Group {
	const team = palette(owner);
	const coat = material(COAT);
	const ink = material(INK);
	const g = person(owner, coat, ink);
	g.add(block(0.5, 0.12, 0.3, coat, 0, 0.2, 0));
	g.add(block(0.36, 0.06, 0.32, team.main, 0, 0.56, 0));
	g.add(block(0.07, 0.24, 0.03, team.main, 0, 0.3, -0.14));
	g.add(block(0.32, 0.07, 0.03, ink, 0, 0.67, -0.145));
	g.add(block(0.52, 0.03, 0.52, ink, 0, 0.86, 0));
	g.add(block(0.3, 0.13, 0.3, ink, 0, 0.89, 0));
	g.add(block(0.32, 0.04, 0.32, team.main, 0, 0.89, 0));
	return g;
}

function mine(owner: Player): THREE.Group {
	const team = palette(owner);
	const shell = material(0x2b2f3a, { rough: 0.5 });
	const spike = material(0xc3cad6, { rough: 0.4 });
	const tip = material(0xe0483a, { rough: 0.4 });
	const fuse = material(MANE);
	const g = new THREE.Group();
	g.add(plate(owner, 0.7, 0.7));
	g.add(block(0.36, 0.36, 0.36, shell, 0, 0.1, 0));
	g.add(block(0.4, 0.07, 0.4, team.main, 0, 0.245, 0));
	// A stepped spike on every side, a stud on each upper corner and a big one on top.
	for (const [dx, dz] of [
		[-1, 0],
		[1, 0],
		[0, -1],
		[0, 1]
	]) {
		g.add(block(0.14, 0.14, 0.14, spike, dx * 0.25, 0.21, dz * 0.25), block(0.08, 0.08, 0.08, tip, dx * 0.36, 0.24, dz * 0.36));
	}
	for (const sx of [-1, 1]) {
		for (const sz of [-1, 1]) {
			g.add(block(0.1, 0.1, 0.1, spike, sx * 0.19, 0.4, sz * 0.19), block(0.06, 0.06, 0.06, tip, sx * 0.25, 0.46, sz * 0.25));
		}
	}
	g.add(block(0.16, 0.1, 0.16, spike, 0, 0.46, 0), block(0.09, 0.08, 0.09, tip, 0, 0.56, 0));
	// Fuse: a few bent sticks and a spark.
	g.add(block(0.04, 0.2, 0.04, fuse, 0, 0.64, 0), block(0.04, 0.04, 0.12, fuse, 0, 0.84, -0.04));
	g.add(block(0.12, 0.12, 0.12, material(0xff8a1f, { rough: 0.3 }), 0, 0.82, -0.14), block(0.06, 0.06, 0.06, material(0xfff3b0, { rough: 0.3 }), 0, 0.94, -0.14));
	return g;
}

function airplane(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(plate(owner, 0.5, 0.5));
	g.add(block(0.08, 0.4, 0.08, silver(), 0, 0.06, 0));
	g.add(block(0.16, 0.05, 0.16, team.main, 0, 0.12, 0));

	const hover = new THREE.Group();
	hover.name = 'hover';
	hover.position.y = 0.62;
	hover.add(block(0.2, 0.2, 0.62, team.main, 0, -0.1, 0));
	hover.add(block(0.14, 0.14, 0.1, team.light, 0, -0.07, -0.36));
	hover.add(block(0.8, 0.04, 0.22, team.light, 0, -0.04, -0.02));
	for (const side of [-1, 1]) hover.add(block(0.14, 0.05, 0.22, team.dark, side * 0.33, -0.045, -0.02));
	hover.add(block(0.36, 0.035, 0.12, team.light, 0, -0.04, 0.3));
	hover.add(block(0.04, 0.18, 0.14, team.dark, 0, 0.06, 0.3));
	hover.add(block(0.14, 0.08, 0.2, material(GLASS, { rough: 0.2 }), 0, 0.1, -0.1));
	hover.add(block(0.06, 0.06, 0.04, silver(), 0, -0.03, -0.43));
	const prop = new THREE.Group();
	prop.name = 'prop';
	prop.position.set(0, 0, -0.47);
	prop.add(block(0.44, 0.045, 0.025, material(INK), 0, -0.0225, 0), block(0.045, 0.44, 0.025, material(INK), 0, -0.22, 0));
	hover.add(prop);
	g.add(hover);
	return g;
}

function tank(owner: Player): THREE.Group {
	const team = palette(owner);
	const ink = material(INK);
	const g = new THREE.Group();
	g.add(plate(owner, 0.62, 0.86));
	g.add(block(0.5, 0.18, 0.78, team.main, 0, 0.06, 0));
	g.add(block(0.4, 0.04, 0.2, team.light, 0, 0.24, -0.32));
	for (const side of [-1, 1]) {
		g.add(block(0.15, 0.2, 0.86, ink, side * 0.32, 0.06, 0));
		for (const z of [-0.3, -0.1, 0.1, 0.3]) g.add(block(0.17, 0.08, 0.1, silver(), side * 0.32, 0.12, z));
	}
	g.add(block(0.34, 0.14, 0.34, team.light, 0, 0.26, 0.06));
	g.add(block(0.09, 0.09, 0.5, team.dark, 0, 0.3, -0.36));
	g.add(block(0.12, 0.11, 0.06, ink, 0, 0.29, -0.6));
	g.add(block(0.11, 0.05, 0.11, team.dark, 0.07, 0.4, 0.1));
	return g;
}

function cavalry(owner: Player): THREE.Group {
	const team = palette(owner);
	const horse = material(HORSE);
	const mane = material(MANE);
	const skin = material(SKIN);
	const g = new THREE.Group();
	g.add(plate(owner, 0.52, 0.86));
	g.add(block(0.28, 0.26, 0.6, horse, 0, 0.3, 0.06));
	for (const x of [-0.08, 0.08]) {
		for (const z of [-0.16, 0.3]) {
			g.add(block(0.09, 0.24, 0.09, horse, x, 0.06, z), block(0.1, 0.05, 0.1, mane, x, 0.06, z));
		}
	}
	const neck = block(0.15, 0.34, 0.15, horse, 0, 0, 0);
	neck.position.set(0, 0.64, -0.28);
	neck.rotation.x = 0.5;
	g.add(neck);
	g.add(block(0.15, 0.15, 0.28, horse, 0, 0.7, -0.5), block(0.15, 0.04, 0.1, material(0xf3ead8), 0, 0.7, -0.64));
	for (const side of [-1, 1]) g.add(block(0.04, 0.07, 0.04, mane, side * 0.05, 0.85, -0.4));
	g.add(block(0.04, 0.26, 0.1, mane, 0, 0.6, -0.3), block(0.07, 0.07, 0.2, mane, 0, 0.5, 0.42));
	g.add(block(0.32, 0.06, 0.3, team.main, 0, 0.56, 0.06));
	g.add(block(0.22, 0.22, 0.18, team.main, 0, 0.62, 0.06));
	g.add(block(0.2, 0.2, 0.2, skin, 0, 0.84, 0.06));
	g.add(block(0.22, 0.09, 0.22, team.dark, 0, 1.0, 0.06));
	g.add(block(0.03, 0.58, 0.03, silver(), 0.19, 0.6, -0.02));
	g.add(block(0.15, 0.09, 0.03, team.main, 0.255, 1.1, -0.02));
	return g;
}

function regiment(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(plate(owner, 0.74, 0.74));
	g.add(block(0.32, 0.2, 0.32, team.light, 0, 0.06, 0));
	for (const sx of [-1, 1]) {
		for (const sz of [-1, 1]) {
			g.add(block(0.15, 0.2, 0.15, team.main, sx * 0.26, 0.06, sz * 0.26), block(0.08, 0.06, 0.08, team.light, sx * 0.26, 0.26, sz * 0.26));
		}
	}
	g.add(block(0.045, 1.0, 0.045, silver(), 0, 0.26, 0));
	g.add(block(0.1, 0.1, 0.1, gold(), 0, 1.24, 0));
	const cloth = makeCloth(TEAM[owner].main);
	cloth.name = 'cloth';
	cloth.position.set(0.03, 0.94, 0);
	g.add(cloth);
	return g;
}

const HEIGHTS: Partial<Record<PieceKind, number>> = {
	general: 1.18,
	lt_general: 1.16,
	major_general: 1.14,
	colonel: 1.08,
	lt_colonel: 1.06,
	major: 1.04,
	captain: 0.98,
	first_lieutenant: 0.96,
	second_lieutenant: 0.94,
	airplane: 0.85,
	tank: 0.55,
	cavalry: 1.2,
	engineer: 1.02,
	spy: 1.0,
	mine: 0.95,
	flag: 1.3
};

function build(kind: PieceKind, owner: Player): THREE.Group {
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
			return officer(kind, owner);
	}
}

function buildHidden(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(plate(owner));
	g.add(block(0.5, 0.46, 0.5, team.main, 0, 0.06, 0));
	g.add(block(0.56, 0.06, 0.56, team.light, 0, 0.52, 0));
	return g;
}

export const BLOCK_SET: ModelSet = {
	id: 'block',
	label: 'Blocky voxel',
	blurb: 'Chunky brick-style cubes: boxy soldiers on a studded plate under every piece.',
	build,
	height: (kind) => HEIGHTS[kind] ?? 1,
	buildHidden,
	hiddenHeight: () => 0.62
};
