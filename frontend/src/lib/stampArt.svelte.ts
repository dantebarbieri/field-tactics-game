// Stamp pictures for the 3D theme. Rendering a model needs WebGL, so each set is drawn once, on
// first use, and cached here. Flat themes never touch this module.

import type { PieceKind, Player } from './engine/types';

class StampArt {
	private urls = $state<Record<string, string>>({});
	private started = new Set<string>();

	url(setId: string, owner: Player, kind: PieceKind): string | null {
		return this.urls[`${setId}|${owner}|${kind}`] ?? null;
	}

	async ensure(setId: string, owner: Player): Promise<void> {
		const key = `${setId}|${owner}`;
		if (this.started.has(key)) return;
		this.started.add(key);
		try {
			const { renderStampThumbs } = await import('./three/thumbs');
			this.urls = { ...this.urls, ...(await renderStampThumbs(setId, owner)) };
		} catch {
			// No WebGL here: callers keep showing the flat artwork.
		}
	}
}

export const stampArt = new StampArt();
