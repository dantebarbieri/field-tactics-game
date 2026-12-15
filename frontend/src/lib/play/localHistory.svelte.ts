// The page-wide sender for games played against the computer (see `localHistory.ts`).

import { buildInfo } from '#lib/engine/game.ts';
import type { Difficulty, GameRecord, Player } from '#lib/engine/types.ts';
import { accountStore } from '#lib/online/account.svelte.ts';
import { buildSubmission, enqueue, flush, queued, shouldRecord, type SavedResult, type SendDeps } from './localHistory';

export interface FinishedLocalGame {
	kind: 'bot' | 'hotseat';
	clientGameId: string;
	startedAt: Date;
	humanSeat: Player;
	difficulty: Difficulty | null;
	record: GameRecord | null;
}

class LocalHistory {
	/** Games the server stored, by client game id, for the "Saved to your history" link. */
	saved = $state<Record<string, SavedResult>>({});
	private listening = false;
	private flushing: Promise<void> | null = null;
	private timer: ReturnType<typeof setTimeout> | null = null;
	private readonly submitted = new Set<string>();

	private deps(): SendDeps {
		return {
			storage: localStorage,
			fetch: (input, init) => fetch(input, init),
			token: async (force) => {
				await accountStore.load();
				const client = accountStore.client;
				if (!client || accountStore.account?.kind !== 'full') return null;
				try {
					return await client.getToken('game', force);
				} catch {
					return null;
				}
			},
			now: () => Date.now()
		};
	}

	/** Sends anything left from before, and again when the page comes back online or into view. */
	start(): void {
		if (this.listening || typeof window === 'undefined') return;
		this.listening = true;
		window.addEventListener('online', () => this.flush());
		document.addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'visible') this.flush();
		});
		this.flush();
	}

	/** Records a finished game against the computer, when a full account is signed in. */
	record(game: FinishedLocalGame): void {
		if (this.submitted.has(game.clientGameId)) return;
		if (!game.record || !game.difficulty) return;
		if (!shouldRecord(game.kind, accountStore.account?.kind, true)) return;
		this.submitted.add(game.clientGameId);
		const submission = buildSubmission({
			clientGameId: game.clientGameId,
			engineBuild: buildInfo().version,
			startedAt: game.startedAt,
			endedAt: new Date(),
			humanSeat: game.humanSeat,
			difficulty: game.difficulty,
			record: game.record
		});
		try {
			enqueue(localStorage, submission, Date.now());
		} catch {
			return;
		}
		this.flush();
	}

	flush(): void {
		if (this.flushing) return;
		this.flushing = flush(this.deps(), (id, saved) => (this.saved = { ...this.saved, [id]: saved }))
			.catch(() => {})
			.finally(() => {
				this.flushing = null;
				this.schedule();
			});
	}

	private schedule(): void {
		if (this.timer) clearTimeout(this.timer);
		this.timer = null;
		// Only backed-off games are timed; one kept for a sign-in waits for the next load or wake.
		const now = Date.now();
		const next = Math.min(...queued(localStorage).filter((entry) => entry.nextAt > now).map((entry) => entry.nextAt));
		if (!Number.isFinite(next)) return;
		this.timer = setTimeout(() => this.flush(), Math.max(1_000, next - Date.now()));
	}
}

export const localHistory = new LocalHistory();
