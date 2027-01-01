import { PerspectiveCamera, Vector3 } from 'three';
import { describe, expect, it } from 'vitest';
import { aimCamera, boardDirection, DEFAULT_TILT, MAX_TILT, MIN_TILT } from './camera';

describe('board camera', () => {
	it('keeps corners and tall pieces in view throughout an orbit', () => {
		const camera = new PerspectiveCamera(32, 22 / 25, 0.1, 100);
		for (const tilt of [MIN_TILT, DEFAULT_TILT, MAX_TILT]) {
			for (let angle = 0; angle < 360; angle += 15) {
				aimCamera(camera, angle, tilt);
				for (const x of [-1, 1]) for (const z of [-1, 1]) {
					for (const corner of [new Vector3(x * 3.45, -0.45, z * 4.65), new Vector3(x * 3, 1.7, z * 4.2)]) {
						const point = corner.project(camera);
						expect(Math.max(Math.abs(point.x), Math.abs(point.y), Math.abs(point.z))).toBeLessThan(1);
					}
				}
			}
		}
	});

	it('maps the keyboard to the closest edge, including after a full turn', () => {
		expect(boardDirection('up', 30)).toBe('up');
		expect(boardDirection('up', 90)).toBe('left');
		expect(boardDirection('right', -90)).toBe('down');
		expect(boardDirection('up', -540)).toBe('down');
	});
});
