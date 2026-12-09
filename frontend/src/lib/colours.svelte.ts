// The viewer's army-colour preference, shared by every board and panel.

import { DEFAULT_COLOUR_MODE, isColourMode, type ColourMode } from './colours';

const KEY = 'ft.colours';

class Colours {
	mode = $state<ColourMode>(DEFAULT_COLOUR_MODE);

	/** Reads the saved choice. Call once on the client. */
	init() {
		try {
			const saved = localStorage.getItem(KEY);
			if (isColourMode(saved)) this.mode = saved;
		} catch {
			// Storage can be blocked; the default stays.
		}
	}

	set(mode: ColourMode) {
		this.mode = mode;
		try {
			localStorage.setItem(KEY, mode);
		} catch {
			// The choice still applies for this visit.
		}
	}
}

export const colours = new Colours();
