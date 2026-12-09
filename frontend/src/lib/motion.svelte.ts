// Shared reduced-motion state. Animations are off when the operating system asks
// for reduced motion, or when the viewer turns it on in the page.

export type MotionSetting = 'system' | 'reduce';

class Motion {
	setting = $state<MotionSetting>('system');
	system = $state(false);

	get reduced(): boolean {
		return this.system || this.setting === 'reduce';
	}

	init(): () => void {
		const query = window.matchMedia('(prefers-reduced-motion: reduce)');
		this.system = query.matches;
		const listener = (event: MediaQueryListEvent) => (this.system = event.matches);
		query.addEventListener('change', listener);
		return () => query.removeEventListener('change', listener);
	}
}

export const motion = new Motion();
