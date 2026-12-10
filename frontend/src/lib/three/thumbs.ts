import * as THREE from 'three';
import type { PieceKind, Player } from '../engine/types';
import { PIECE_ORDER } from '../pieces';
import { ghostify, stampPad } from './ghost';
import { getModelSet } from './sets';

const SIZE = 128;
const DIRECTIONAL = new Set<PieceKind>(['airplane', 'tank', 'cavalry']);

/**
 * Renders every rank's model in the given set as a gold stamp, for the stamp tray.
 * Each picture is a transparent PNG data URL keyed `set|owner|kind`. Resolves to an empty
 * object where WebGL is unavailable, and the tray falls back to the flat artwork.
 */
export async function renderStampThumbs(setId: string, owner: Player): Promise<Record<string, string>> {
	const canvas = document.createElement('canvas');
	canvas.width = SIZE;
	canvas.height = SIZE;
	let renderer: THREE.WebGLRenderer;
	try {
		renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, preserveDrawingBuffer: true });
	} catch {
		return {};
	}
	renderer.setClearColor(0x000000, 0);
	renderer.setPixelRatio(1);
	renderer.setSize(SIZE, SIZE, false);

	const scene = new THREE.Scene();
	scene.add(new THREE.HemisphereLight(0xfff4d6, 0x6b5a2a, 1.6));
	const sun = new THREE.DirectionalLight(0xffffff, 2.2);
	sun.position.set(-2, 4, 3);
	scene.add(sun);
	const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 50);

	const models = getModelSet(setId);
	const out: Record<string, string> = {};
	try {
		for (const kind of PIECE_ORDER) {
			const holder = new THREE.Group();
			const model = models.build(kind, owner);
			ghostify(model);
			model.rotation.y = (kind === 'flag' ? 0 : Math.PI) + (DIRECTIONAL.has(kind) ? 0.45 : 0);
			holder.add(model);
			const pad = stampPad(0.5);
			pad.position.y = -0.01;
			holder.add(pad);
			scene.add(holder);

			const box = new THREE.Box3().setFromObject(holder);
			const center = box.getCenter(new THREE.Vector3());
			const radius = Math.max(box.getSize(new THREE.Vector3()).length() / 2, 0.5);
			const distance = radius / Math.sin(THREE.MathUtils.degToRad(15)) * 0.92;
			camera.position.set(center.x, center.y + distance * 0.5, center.z + distance * 0.86);
			camera.lookAt(center);
			camera.updateProjectionMatrix();

			renderer.render(scene, camera);
			out[`${setId}|${owner}|${kind}`] = canvas.toDataURL('image/png');

			scene.remove(holder);
			holder.traverse((part) => {
				const mesh = part as THREE.Mesh;
				if (mesh.isMesh) mesh.geometry.dispose();
			});
		}
	} catch {
		return {};
	} finally {
		renderer.dispose();
		renderer.forceContextLoss();
	}
	return out;
}
