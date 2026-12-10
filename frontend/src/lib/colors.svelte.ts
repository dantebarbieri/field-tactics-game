// The viewer's army-color preference, shared by every board and panel.

import { DEFAULT_COLOR_MODE, isColorMode, type ColorMode } from './colors';

// Kept as saved by earlier versions so existing settings still load.
const KEY = 'ft.colours';

class Colors {
	mode = $state<ColorMode>(DEFAULT_COLOR_MODE);

	/** Reads the saved choice. Call once on the client. */
	init() {
		try {
			const saved = localStorage.getItem(KEY);
			if (isColorMode(saved)) this.mode = saved;
		} catch {
			// Storage can be blocked; the default stays.
		}
	}

	set(mode: ColorMode) {
		this.mode = mode;
		try {
			localStorage.setItem(KEY, mode);
		} catch {
			// The choice still applies for this visit.
		}
	}
}

export const colors = new Colors();
