import type { PerspectiveCamera } from 'three';
import type { Direction } from '../geometry';

export const DEFAULT_TILT = 62;
export const MIN_TILT = 35;
export const MAX_TILT = 88;
const rad = Math.PI / 180;

/** Board directions in screen order when viewed from South. Rotating the camera never changes seats. */
const directions: Direction[] = ['up', 'right', 'down', 'left'];
export function boardDirection(direction: Direction, azimuth: number): Direction {
	const quarterTurns = Math.round(azimuth / 90) % 4;
	return directions[(directions.indexOf(direction) - quarterTurns + 4) % 4];
}

/** Fit the wood frame and the volume above the playable squares, even when a corner is nearest. */
export function aimCamera(camera: PerspectiveCamera, azimuth: number, tilt: number) {
	const sin = Math.sin(tilt * rad);
	const cos = Math.cos(tilt * rad);
	const x = Math.sin(azimuth * rad);
	const z = Math.cos(azimuth * rad);
	const tanV = Math.tan(camera.fov * rad / 2);
	const tanH = tanV * camera.aspect;
	// Look slightly toward the near edge to balance the perspective foreshortening.
	const offset = cos * 1.05;
	let distance = 0;
	// Project each corner onto the camera's right, up and facing axes. The closest
	// distance at which it fits is its depth plus the space its projection needs.
	for (const [halfWidth, y, halfDepth] of [[3.45, -0.45, 4.65], [3.45, 0.1, 4.65], [3, 1.7, 4.2]]) {
		for (const i of [-halfWidth, halfWidth]) {
			for (const j of [-halfDepth, halfDepth]) {
				const along = i * x + j * z - offset;
				const right = i * z - j * x;
				const up = y * cos - along * sin;
				const depth = y * sin + along * cos;
				distance = Math.max(distance, depth + Math.max(Math.abs(right) / tanH, Math.abs(up) / tanV));
			}
		}
	}
	distance *= 1.035;
	camera.position.set(x * (cos * distance + offset), sin * distance, z * (cos * distance + offset));
	camera.lookAt(x * offset, 0, z * offset);
	camera.updateMatrixWorld(); // A tap can arrive before the next render.
}
