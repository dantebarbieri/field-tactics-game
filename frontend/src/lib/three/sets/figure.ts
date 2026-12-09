import * as THREE from 'three';
import type { PieceKind, Player } from '../../engine/types';
import { PIECES } from '../../pieces';
import { TEAM } from '../../themes';
import { makeCloth, material, wrench } from '../models';
import type { ModelSet } from '../sets';

/*
 * Chess figurines: turned (LatheGeometry) bodies on a round base, one silhouette
 * per role. Generals take the king, queen and bishop shapes, field officers are
 * castles, company officers are pawns, and the specialists get their own topper.
 * Rank is told by gold rings (generals and field officers) or gold pips (company
 * officers), which the fixed 62 degree camera sees from above. Faces -z.
 */

const GOLD = 0xf2c94c;
const SILVER = 0xdde3ea;
const SKIN = 0xe9b98c;
const INK = 0x20232b;
const COAT = 0x30343f;
const STEEL = 0x3b404c;
const HARD_HAT = 0xf6c026;
const SEGMENTS = 28;
const BASE_TOP = 0.1;

type Profile = [number, number][];

function palette(owner: Player) {
	const team = TEAM[owner];
	return { main: material(team.main), dark: material(team.dark), light: material(team.light) };
}

const gold = () => material(GOLD, { rough: 0.35, metal: 0.35 });
const silver = () => material(SILVER, { rough: 0.4, metal: 0.2 });

function shadowed<T extends THREE.Mesh>(mesh: T): T {
	mesh.castShadow = true;
	mesh.receiveShadow = true;
	return mesh;
}

function at<T extends THREE.Object3D>(object: T, x: number, y: number, z: number): T {
	object.position.set(x, y, z);
	return object;
}

/** A turned solid: the profile is (radius, height) pairs, from the bottom axis up and back in to the top axis. */
function turned(profile: Profile, mat: THREE.Material, segments = SEGMENTS) {
	return shadowed(new THREE.Mesh(new THREE.LatheGeometry(profile.map(([r, y]) => new THREE.Vector2(r, y)), segments), mat));
}

function ball(radius: number, mat: THREE.Material, x = 0, y = 0, z = 0) {
	return at(shadowed(new THREE.Mesh(new THREE.SphereGeometry(radius, 16, 12), mat)), x, y, z);
}

function slab(w: number, h: number, d: number, mat: THREE.Material, x = 0, y = 0, z = 0) {
	return at(shadowed(new THREE.Mesh(new THREE.BoxGeometry(w, h, d), mat)), x, y, z);
}

/** A flat ring around the vertical axis. */
function band(radius: number, tube: number, y: number, mat: THREE.Material) {
	return at(shadowed(new THREE.Mesh(new THREE.TorusGeometry(radius, tube, 6, SEGMENTS).rotateX(Math.PI / 2), mat)), 0, y, 0);
}

/** The round team-coloured foot every piece stands on; its top is at y = 0.1. */
function base(owner: Player) {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(
		turned(
			[
				[0, 0],
				[0.37, 0],
				[0.385, 0.02],
				[0.385, 0.045],
				[0.35, 0.065],
				[0.3, 0.075],
				[0.3, BASE_TOP],
				[0, BASE_TOP]
			],
			team.dark
		)
	);
	g.add(band(0.385, 0.014, 0.035, team.light));
	return g;
}

function groupOf(rank: number) {
	return rank <= 2 ? 'general' : rank <= 5 ? 'field' : 'company';
}

/** How many marks a rank carries: 3, 2 or 1 within its group. */
function markCount(rank: number) {
	return 3 - (rank - (rank <= 2 ? 0 : rank <= 5 ? 3 : 6));
}

/** `count` gold rings stacked up a stem of the given radius. */
function rings(count: number, radius: number, y0: number, gap = 0.085) {
	const g = new THREE.Group();
	for (let i = 0; i < count; i++) g.add(band(radius, 0.03, y0 + i * gap, gold()));
	return g;
}

/** The flared foot every standing piece shares, from the base up to a stem of radius `stem`. */
function footing(stem: number): Profile {
	return [
		[0, BASE_TOP],
		[0.27, BASE_TOP],
		[0.285, 0.14],
		[0.23, 0.2],
		[stem + 0.04, 0.27],
		[stem, 0.34]
	];
}

/** Company officers: a pawn whose gold pips sit on its shoulders. */
function pawn(kind: PieceKind, owner: Player): THREE.Group {
	const team = palette(owner);
	const rank = PIECES[kind].rank ?? 8;
	const lift = (8 - rank) * 0.03;
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				...footing(0.1),
				[0.095, 0.42 + lift],
				[0.15, 0.46 + lift],
				[0.15, 0.5 + lift],
				[0.1, 0.52 + lift],
				[0, 0.52 + lift]
			],
			team.main
		)
	);
	g.add(ball(0.14, team.main, 0, 0.64 + lift, 0));
	g.add(band(0.12, 0.022, 0.5 + lift, team.light));
	const count = markCount(rank);
	for (let i = 0; i < count; i++) {
		const offset = i - (count - 1) / 2;
		g.add(ball(0.05, gold(), offset * 0.12, 0.24, -0.2));
	}
	return g;
}

/** Field officers: a castle tower with gold rings up the stem. */
function rook(kind: PieceKind, owner: Player): THREE.Group {
	const team = palette(owner);
	const rank = PIECES[kind].rank ?? 4;
	const top = 0.86 - (rank - 3) * 0.06;
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				...footing(0.17),
				[0.165, top - 0.1],
				[0.2, top - 0.07],
				[0.255, top - 0.04],
				[0.255, top],
				[0, top]
			],
			team.main
		)
	);
	g.add(band(0.255, 0.018, top - 0.04, team.light));
	for (let i = 0; i < 6; i++) {
		const angle = (i / 6) * Math.PI * 2;
		const merlon = slab(0.13, 0.1, 0.1, team.main, Math.cos(angle) * 0.2, top + 0.05, Math.sin(angle) * 0.2);
		merlon.rotation.y = -angle;
		g.add(merlon);
	}
	g.add(rings(markCount(rank), 0.18, 0.4));
	return g;
}

/** Generals: the king, queen and bishop, each with 3, 2 or 1 gold rings. */
function royal(kind: PieceKind, owner: Player): THREE.Group {
	const team = palette(owner);
	const rank = PIECES[kind].rank ?? 0;
	const g = new THREE.Group();
	g.add(base(owner));
	const neck = rank === 0 ? 0.84 : rank === 1 ? 0.78 : 0.7;
	g.add(
		turned(
			[
				...footing(0.14),
				[0.12, 0.5],
				[0.1, neck - 0.1],
				[0.15, neck - 0.05],
				[0.17, neck],
				[0, neck]
			],
			team.main
		)
	);
	g.add(rings(markCount(rank), 0.16, 0.38));
	g.add(band(0.17, 0.02, neck - 0.01, gold()));
	if (rank === 0) {
		g.add(
			turned(
				[
					[0, neck],
					[0.12, neck],
					[0.15, neck + 0.05],
					[0.22, neck + 0.19],
					[0.22, neck + 0.22],
					[0.17, neck + 0.22],
					[0, neck + 0.18]
				],
				team.light
			)
		);
		g.add(slab(0.055, 0.26, 0.055, gold(), 0, neck + 0.34, 0));
		g.add(slab(0.2, 0.055, 0.055, gold(), 0, neck + 0.4, 0));
	} else if (rank === 1) {
		g.add(
			turned(
				[
					[0, neck],
					[0.12, neck],
					[0.15, neck + 0.05],
					[0.2, neck + 0.15],
					[0.2, neck + 0.18],
					[0, neck + 0.14]
				],
				team.light
			)
		);
		for (let i = 0; i < 8; i++) {
			const angle = (i / 8) * Math.PI * 2;
			g.add(ball(0.04, gold(), Math.cos(angle) * 0.19, neck + 0.2, Math.sin(angle) * 0.19));
		}
		g.add(ball(0.075, gold(), 0, neck + 0.22, 0));
	} else {
		g.add(
			turned(
				[
					[0, neck],
					[0.15, neck + 0.02],
					[0.19, neck + 0.1],
					[0.16, neck + 0.21],
					[0.08, neck + 0.28],
					[0, neck + 0.3]
				],
				team.main
			)
		);
		const slit = slab(0.26, 0.04, 0.04, material(INK), 0, neck + 0.17, -0.1);
		slit.rotation.z = 0.6;
		g.add(slit);
		g.add(ball(0.055, gold(), 0, neck + 0.34, 0));
	}
	return g;
}

function engineer(owner: Player): THREE.Group {
	const team = palette(owner);
	const hat = material(HARD_HAT);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				...footing(0.1),
				[0.095, 0.46],
				[0.15, 0.5],
				[0.15, 0.54],
				[0.1, 0.56],
				[0, 0.56]
			],
			team.main
		)
	);
	g.add(ball(0.14, material(SKIN), -0.07, 0.68, 0));
	g.add(band(0.12, 0.022, 0.54, team.light));
	g.add(at(turned([[0, 0], [0.16, 0], [0.15, 0.09], [0.1, 0.14], [0, 0.15]], hat), -0.07, 0.7, 0));
	g.add(at(turned([[0, 0], [0.24, 0], [0.24, 0.02], [0, 0.02]], hat), -0.07, 0.69, 0));
	const holder = new THREE.Group();
	const tool = wrench(0.8, 0xe9eef5);
	tool.rotation.z = Math.PI / 2 - 0.3;
	holder.add(tool);
	holder.position.set(0.34, 0.5, -0.08);
	holder.rotation.x = 0.6;
	g.add(holder);
	return g;
}

function spy(owner: Player): THREE.Group {
	const team = palette(owner);
	const ink = material(INK);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				[0, BASE_TOP],
				[0.28, BASE_TOP],
				[0.27, 0.16],
				[0.22, 0.34],
				[0.17, 0.52],
				[0.15, 0.6],
				[0, 0.6]
			],
			material(COAT)
		)
	);
	g.add(band(0.17, 0.04, 0.56, team.main));
	g.add(ball(0.13, material(SKIN), 0, 0.72, 0));
	g.add(slab(0.2, 0.045, 0.04, ink, 0, 0.73, -0.11));
	g.add(at(turned([[0, 0], [0.3, 0], [0.3, 0.02], [0, 0.02]], ink), 0, 0.79, 0));
	g.add(at(turned([[0, 0], [0.13, 0], [0.125, 0.11], [0.1, 0.14], [0, 0.14]], ink), 0, 0.8, 0));
	g.add(at(turned([[0.128, 0], [0.135, 0], [0.135, 0.04], [0.128, 0.04]], team.main), 0, 0.8, 0));
	return g;
}

/** Spike directions for the mine: one on top, a ring leaning up and a ring leaning down. */
function spikeDirections() {
	const directions = [new THREE.Vector3(0, 1, 0)];
	for (let i = 0; i < 6; i++) {
		const angle = (i / 6) * Math.PI * 2;
		directions.push(new THREE.Vector3(Math.cos(angle) * 0.8, 0.6, Math.sin(angle) * 0.8));
		directions.push(new THREE.Vector3(Math.cos(angle + 0.52) * 0.97, -0.2, Math.sin(angle + 0.52) * 0.97));
	}
	return directions.map((direction) => direction.normalize());
}

function mine(owner: Player): THREE.Group {
	const team = palette(owner);
	const shell = material(STEEL, { rough: 0.5 });
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				[0, BASE_TOP],
				[0.2, BASE_TOP],
				[0.22, 0.13],
				[0.14, 0.19],
				[0.1, 0.24],
				[0, 0.24]
			],
			shell
		)
	);
	const centre = new THREE.Vector3(0, 0.5, 0);
	g.add(ball(0.27, shell, centre.x, centre.y, centre.z));
	g.add(band(0.272, 0.03, 0.5, team.main));
	for (const direction of spikeDirections()) {
		const spike = shadowed(new THREE.Mesh(new THREE.ConeGeometry(0.055, 0.18, 6), shell));
		spike.position.copy(centre).addScaledVector(direction, 0.27 + 0.05);
		spike.quaternion.setFromUnitVectors(new THREE.Vector3(0, 1, 0), direction);
		g.add(spike);
	}
	g.add(ball(0.06, material(0xe0483a, { rough: 0.3 }), 0, 0.84, 0));
	return g;
}

function airplane(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				[0, BASE_TOP],
				[0.2, BASE_TOP],
				[0.2, 0.15],
				[0.1, 0.2],
				[0.045, 0.3],
				[0.045, 0.46],
				[0.09, 0.5],
				[0, 0.5]
			],
			team.main
		)
	);
	g.add(band(0.2, 0.02, 0.145, team.light));

	const hover = new THREE.Group();
	hover.name = 'hover';
	hover.position.y = 0.62;
	// A cigar-shaped fuselage turned on its axis, then laid along z with the nose at -z.
	const fuselage = turned(
		[
			[0, -0.4],
			[0.06, -0.37],
			[0.11, -0.28],
			[0.125, -0.1],
			[0.1, 0.18],
			[0.05, 0.36],
			[0, 0.4]
		],
		team.main,
		20
	);
	fuselage.geometry.rotateX(Math.PI / 2);
	hover.add(fuselage);
	const wing = shadowed(new THREE.Mesh(new THREE.CylinderGeometry(0.4, 0.4, 0.035, 24), team.light));
	wing.scale.set(1, 1, 0.3);
	wing.position.set(0, -0.02, -0.04);
	hover.add(wing);
	const tailplane = shadowed(new THREE.Mesh(new THREE.CylinderGeometry(0.18, 0.18, 0.03, 16), team.light));
	tailplane.scale.set(1, 1, 0.38);
	tailplane.position.set(0, 0, 0.32);
	hover.add(tailplane);
	hover.add(slab(0.035, 0.2, 0.14, team.dark, 0, 0.1, 0.32));
	hover.add(ball(0.08, material(0x9fd3ff, { rough: 0.2 }), 0, 0.1, -0.08));
	hover.add(ball(0.045, silver(), 0, 0, -0.41));
	const prop = new THREE.Group();
	prop.name = 'prop';
	prop.position.set(0, 0, -0.45);
	prop.add(slab(0.44, 0.04, 0.02, material(INK)), slab(0.04, 0.44, 0.02, material(INK)));
	hover.add(prop);
	g.add(hover);
	return g;
}

function tank(owner: Player): THREE.Group {
	const team = palette(owner);
	const ink = material(INK);
	const g = new THREE.Group();
	g.add(base(owner));
	const hull = turned(
		[
			[0, 0],
			[0.3, 0],
			[0.32, 0.05],
			[0.3, 0.13],
			[0.22, 0.18],
			[0, 0.19]
		],
		team.main
	);
	hull.scale.set(0.95, 1, 1.4);
	hull.position.y = 0.16;
	g.add(hull);
	for (const side of [-1, 1]) {
		const track = turned(
			[
				[0, -0.4],
				[0.08, -0.38],
				[0.115, -0.3],
				[0.115, 0.3],
				[0.08, 0.38],
				[0, 0.4]
			],
			ink,
			14
		);
		track.geometry.rotateX(Math.PI / 2);
		track.scale.set(1, 1.2, 1);
		track.position.set(side * 0.32, 0.2, 0);
		g.add(track);
		g.add(at(slab(0.04, 0.04, 0.6, silver()), side * 0.4, 0.2, 0));
	}
	g.add(at(turned([[0, 0], [0.2, 0], [0.21, 0.04], [0.17, 0.1], [0.1, 0.13], [0, 0.14]], team.light), 0, 0.34, 0.05));
	const barrel = shadowed(new THREE.Mesh(new THREE.CylinderGeometry(0.035, 0.045, 0.52, 10), team.dark));
	barrel.rotation.x = Math.PI / 2;
	barrel.position.set(0, 0.42, -0.36);
	g.add(barrel);
	g.add(at(turned([[0, 0], [0.055, 0], [0.055, 0.04], [0, 0.04]], ink), 0, 0.52, -0.52).rotateX(Math.PI / 2));
	g.add(ball(0.055, team.dark, 0.07, 0.5, 0.1));
	return g;
}

/** The knight's head and neck, drawn in profile (forward, up) and extruded. */
function horseHead(mat: THREE.Material) {
	const outline: [number, number][] = [
		[-0.2, 0],
		[-0.24, 0.16],
		[-0.2, 0.36],
		[-0.15, 0.52],
		[-0.1, 0.62],
		[-0.06, 0.7],
		[-0.02, 0.62],
		[0.05, 0.62],
		[0.12, 0.54],
		[0.3, 0.4],
		[0.34, 0.33],
		[0.3, 0.27],
		[0.17, 0.32],
		[0.1, 0.27],
		[0.2, 0.12],
		[0.2, 0]
	];
	const shape = new THREE.Shape(outline.map(([u, v]) => new THREE.Vector2(u, v)));
	const depth = 0.18;
	const geometry = new THREE.ExtrudeGeometry(shape, { depth, bevelEnabled: true, bevelThickness: 0.03, bevelSize: 0.03, bevelSegments: 1 });
	geometry.translate(0, 0, -depth / 2);
	geometry.rotateY(Math.PI / 2);
	return shadowed(new THREE.Mesh(geometry, mat));
}

function cavalry(owner: Player): THREE.Group {
	const team = palette(owner);
	const ink = material(INK);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(turned([[0, BASE_TOP], [0.27, BASE_TOP], [0.285, 0.14], [0.22, 0.2], [0.16, 0.28], [0, 0.28]], team.main));
	g.add(band(0.2, 0.025, 0.2, gold()));
	const head = horseHead(team.main);
	for (const side of [-1, 1]) {
		head.add(ball(0.025, ink, side * 0.125, 0.54, -0.12));
		const ear = shadowed(new THREE.Mesh(new THREE.ConeGeometry(0.04, 0.12, 6), team.dark));
		ear.position.set(side * 0.05, 0.74, 0.05);
		head.add(ear);
	}
	for (const [v, u] of [[0.64, -0.09], [0.5, -0.15], [0.36, -0.2], [0.22, -0.23]]) {
		head.add(slab(0.06, 0.13, 0.07, gold(), 0, v, -u + 0.03));
	}
	head.add(slab(0.08, 0.05, 0.1, ink, 0, 0.33, -0.33));
	head.position.y = 0.26;
	head.rotation.x = -0.3;
	// Turned to a three-quarter view so the knight's profile is readable from the board camera.
	const turn = new THREE.Group();
	turn.rotation.y = 1;
	turn.add(head);
	g.add(turn);
	return g;
}

function regiment(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				[0, BASE_TOP],
				[0.3, BASE_TOP],
				[0.31, 0.14],
				[0.26, 0.28],
				[0.3, 0.32],
				[0.3, 0.4],
				[0.15, 0.42],
				[0, 0.42]
			],
			team.main
		)
	);
	g.add(band(0.3, 0.02, 0.36, team.light));
	for (let i = 0; i < 8; i++) {
		const angle = (i / 8) * Math.PI * 2;
		const merlon = slab(0.11, 0.08, 0.07, team.dark, Math.cos(angle) * 0.25, 0.44, Math.sin(angle) * 0.25);
		merlon.rotation.y = -angle;
		g.add(merlon);
	}
	g.add(turned([[0, 0.4], [0.032, 0.4], [0.026, 1.2], [0, 1.2]], silver(), 10));
	g.add(ball(0.06, gold(), 0, 1.25, 0));
	const cloth = makeCloth(TEAM[owner].main);
	cloth.name = 'cloth';
	cloth.position.set(0.03, 1.0, 0);
	g.add(cloth);
	return g;
}

const HEIGHTS: Partial<Record<PieceKind, number>> = {
	general: 1.3,
	lt_general: 1.2,
	major_general: 1.1,
	colonel: 1.02,
	lt_colonel: 0.96,
	major: 0.9,
	captain: 0.84,
	first_lieutenant: 0.81,
	second_lieutenant: 0.78,
	airplane: 0.85,
	tank: 0.55,
	cavalry: 0.98,
	engineer: 0.95,
	spy: 0.95,
	mine: 0.95,
	flag: 1.32
};

function build(kind: PieceKind, owner: Player): THREE.Group {
	switch (kind) {
		case 'general':
		case 'lt_general':
		case 'major_general':
			return royal(kind, owner);
		case 'colonel':
		case 'lt_colonel':
		case 'major':
			return rook(kind, owner);
		case 'captain':
		case 'first_lieutenant':
		case 'second_lieutenant':
			return pawn(kind, owner);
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
			// The 3D board is Field Tactics only, so no Stratego kind reaches here.
			return pawn(kind, owner);
	}
}

/** A plain turned dome, like a cloche over the piece. */
function buildHidden(owner: Player): THREE.Group {
	const team = palette(owner);
	const g = new THREE.Group();
	g.add(base(owner));
	g.add(
		turned(
			[
				[0, BASE_TOP],
				[0.29, BASE_TOP],
				[0.3, 0.16],
				[0.28, 0.3],
				[0.21, 0.43],
				[0.11, 0.5],
				[0, 0.52]
			],
			team.main
		)
	);
	g.add(band(0.3, 0.02, 0.15, team.light));
	g.add(ball(0.05, team.light, 0, 0.54, 0));
	return g;
}

export const FIGURE_SET: ModelSet = {
	id: 'figure',
	label: 'Chess figurines',
	blurb: 'Turned chess-style pieces on round bases, with gold rings and pips for rank.',
	build,
	height: (kind) => HEIGHTS[kind] ?? 1,
	buildHidden,
	hiddenHeight: () => 0.62
};
