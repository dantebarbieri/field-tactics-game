import * as THREE from 'three';

/*
 * A stamp in 3D is the piece's own model drawn in gold. Every colour is mapped by its brightness
 * onto a dark-brown to bright-gold ramp, which keeps the model's details legible on any ground and
 * matches the flat themes' gold tint.
 */

const DARK = new THREE.Color('#4a3400');
const LIGHT = new THREE.Color('#ffe066');
const GLOW = new THREE.Color('#3a2a00');

const ghosts = new Map<string, THREE.MeshStandardMaterial>();
let padMaterial: THREE.MeshBasicMaterial | null = null;

function goldOf(source: THREE.Material): THREE.Material {
	const base = source as THREE.MeshStandardMaterial;
	const color = base.color ?? new THREE.Color('#888888');
	const key = `${color.getHexString()}|${base.side}`;
	let found = ghosts.get(key);
	if (!found) {
		const brightness = THREE.MathUtils.clamp(color.r * 0.3 + color.g * 0.59 + color.b * 0.11, 0, 1);
		found = new THREE.MeshStandardMaterial({
			color: DARK.clone().lerp(LIGHT, Math.sqrt(brightness)),
			emissive: GLOW,
			roughness: 0.6,
			flatShading: true,
			side: base.side ?? THREE.FrontSide,
			transparent: true,
			opacity: 0.9
		});
		ghosts.set(key, found);
	}
	return found;
}

/** Recolours a freshly built model in place. The shared source materials are left alone. */
export function ghostify(model: THREE.Object3D): void {
	model.traverse((part) => {
		const mesh = part as THREE.Mesh;
		if (!mesh.isMesh) return;
		mesh.castShadow = false;
		mesh.receiveShadow = false;
		mesh.material = Array.isArray(mesh.material) ? mesh.material.map(goldOf) : goldOf(mesh.material);
	});
}

/** A flat gold disc that the ghost stands on, so a stamp reads as a sticker lying over the piece. */
export function stampPad(radius = 0.36): THREE.Mesh {
	padMaterial ??= new THREE.MeshBasicMaterial({
		color: '#ffd84d',
		transparent: true,
		opacity: 0.6,
		depthWrite: false,
		side: THREE.DoubleSide
	});
	const geometry = new THREE.CircleGeometry(radius, 32);
	geometry.rotateX(-Math.PI / 2);
	const pad = new THREE.Mesh(geometry, padMaterial);
	pad.renderOrder = 3;
	return pad;
}

export function disposeGhosts(): void {
	for (const material of ghosts.values()) material.dispose();
	ghosts.clear();
	padMaterial?.dispose();
	padMaterial = null;
}
