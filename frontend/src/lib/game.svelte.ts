// Which game the menus are set up for, remembered on this device. A `?game=` link wins for that visit.

import type { Variant } from './engine/types';
import { isVariant } from './games';

const KEY = 'stratego.game';

class GameChoice {
	variant = $state<Variant>('field_tactics');

	/** Reads the saved choice, then a `?game=` request on top of it. Call once on the client. */
	init() {
		try {
			const saved = localStorage.getItem(KEY);
			if (isVariant(saved)) this.variant = saved;
		} catch {
			// Storage can be blocked; the default stays.
		}
		const asked = typeof location === 'undefined' ? null : new URLSearchParams(location.search).get('game');
		if (isVariant(asked)) this.variant = asked;
	}

	set(variant: Variant) {
		this.variant = variant;
		try {
			localStorage.setItem(KEY, variant);
		} catch {
			// The choice still applies for this visit.
		}
	}
}

export const gameChoice = new GameChoice();
