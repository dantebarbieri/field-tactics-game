import { EngineError } from './wasm';
import type { GameRecord } from './types';
import type { Decision } from '../replay/review';
import type { Difficulty, EngineErrorCode, MatchStats, Move, Player, PlayerView, RuleSet, Variant } from './types';
import type { WorkerRequest, WorkerResponse } from './engine.worker';

type Distribute<T> = T extends unknown ? Omit<T, 'id'> : never;

/** Promise-based handle on the engine worker (computer players and simulations). */
export class EngineWorker {
	private readonly worker: Worker;
	private nextId = 1;
	private readonly pending = new Map<
		number,
		{ resolve: (value: WorkerResponse & { ok: true }) => void; reject: (error: Error) => void }
	>();

	constructor() {
		this.worker = new Worker(new URL('./engine.worker.ts', import.meta.url), { type: 'module' });
		this.worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
			const reply = event.data;
			const waiting = this.pending.get(reply.id);
			if (!waiting) return;
			this.pending.delete(reply.id);
			if (reply.ok) waiting.resolve(reply);
			else waiting.reject(new EngineError(reply.code as EngineErrorCode, reply.message));
		};
		this.worker.onerror = (event) => {
			const failure = new Error(event.message || 'the engine worker crashed');
			for (const waiting of this.pending.values()) waiting.reject(failure);
			this.pending.clear();
		};
	}

	private call(request: Distribute<WorkerRequest>): Promise<WorkerResponse & { ok: true }> {
		const id = this.nextId++;
		return new Promise((resolve, reject) => {
			this.pending.set(id, { resolve, reject });
			this.worker.postMessage({ ...request, id });
		});
	}

	async addBot(variant: Variant, difficulty: Difficulty, player: Player, seed: number): Promise<void> {
		await this.call({ type: 'bot', variant, difficulty, player, seed });
	}

	/** `null` when it is not that bot's turn. */
	async chooseMove(player: Player, view: PlayerView): Promise<Move | null> {
		const reply = await this.call({ type: 'choose', player, view: JSON.stringify(view) });
		return reply.result as Move | null;
	}

	async review(record: GameRecord): Promise<Decision[]> {
		const reply = await this.call({ type: 'review', record: JSON.stringify(record) });
		return JSON.parse(reply.result as string) as Decision[];
	}

	async simulate(
		rules: Partial<RuleSet>,
		a: Difficulty,
		b: Difficulty,
		games: number,
		seed: number
	): Promise<MatchStats> {
		const reply = await this.call({
			type: 'simulate',
			rules: JSON.stringify(rules),
			a,
			b,
			games,
			seed
		});
		return JSON.parse(reply.result as string) as MatchStats;
	}

	terminate(): void {
		this.worker.terminate();
		for (const waiting of this.pending.values()) waiting.reject(new Error('the engine worker was stopped'));
		this.pending.clear();
	}
}
