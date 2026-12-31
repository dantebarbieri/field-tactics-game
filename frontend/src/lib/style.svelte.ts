// The board style the player has chosen: a theme plus, for each theme, a piece design and
// board colors. Stored in the browser under the same keys the preview page uses.

import { DEFAULT_CHOICES, isThemeId, PIECE_VARIANTS, BOARD_PALETTES, resolveChoice, type StyleChoice, type ThemeId } from './themes';

const THEME_KEY = 'stratego.theme';
const CHOICE_KEY = 'stratego.style';
export const DEFAULT_THEME: ThemeId = '2d';

function read(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}

function write(key: string, value: string): void {
	try {
		localStorage.setItem(key, value);
	} catch {
		// Private mode or a full store: the choice just lasts for this visit.
	}
}

const THEME_IDS: readonly ThemeId[] = ['minimal', '2d', '8bit', '3d'];

class StyleStore {
	theme = $state<ThemeId>(DEFAULT_THEME);
	choices = $state<Record<ThemeId, StyleChoice>>({
		minimal: { ...DEFAULT_CHOICES.minimal },
		'2d': { ...DEFAULT_CHOICES['2d'] },
		'8bit': { ...DEFAULT_CHOICES['8bit'] },
		'3d': { ...DEFAULT_CHOICES['3d'] }
	});

	/** The SVG style used when the 3D board is off or not yet loaded. */
	flat = $derived<'minimal' | '2d' | '8bit'>(this.theme === '3d' ? '2d' : this.theme);
	choice = $derived(this.choices[this.theme]);

	init(): void {
		const saved = read(THEME_KEY);
		if (isThemeId(saved)) this.theme = saved;
		let stored: Partial<Record<ThemeId, StyleChoice>> = {};
		try {
			stored = JSON.parse(read(CHOICE_KEY) ?? '{}') ?? {};
		} catch {
			stored = {};
		}
		for (const id of THEME_IDS) this.choices[id] = resolveChoice(id, stored[id]?.piece, stored[id]?.board);
	}

	setTheme(theme: ThemeId): void {
		this.theme = theme;
		write(THEME_KEY, theme);
	}

	setPiece(piece: string, theme: ThemeId = this.theme): void {
		if (!PIECE_VARIANTS[theme].some((entry) => entry.id === piece)) return;
		this.choices[theme].piece = piece;
		this.save();
	}

	setBoard(board: string, theme: ThemeId = this.theme): void {
		if (!BOARD_PALETTES[theme].some((entry) => entry.id === board)) return;
		this.choices[theme].board = board;
		this.save();
	}

	private save(): void {
		write(CHOICE_KEY, JSON.stringify(this.choices));
	}
}

export const style = new StyleStore();
