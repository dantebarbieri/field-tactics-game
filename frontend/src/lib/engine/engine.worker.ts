/// <reference lib="webworker" />
// Runs computer opponents and bot-versus-bot simulations off the main thread.
// A bot is only ever handed its own `PlayerView`, so it cannot see hidden pieces.

import * as wasm from '#lib/pkg/field_tactics_wasm.js';
import { loadEngine, toEngineError } from './wasm';
import type { Difficulty, Move, Player, Variant } from './types';

export type WorkerRequest =
	| { id: number; type: 'review'; record: string }
	| { id: number; type: 'bot'; variant: Variant; difficulty: Difficulty; player: Player; seed: number }
	| { id: number; type: 'choose'; player: Player; view: string }
	| {
			id: number;
			type: 'simulate';
			rules: string;
			a: Difficulty;
			b: Difficulty;
			games: number;
			seed: number;
	  };

export type WorkerResponse =
	| { id: number; ok: true; result: Move | null | string | true }
	| { id: number; ok: false; code: string; message: string };

const bots = new Map<Player, wasm.WasmBot>();

async function handle(request: WorkerRequest): Promise<WorkerResponse> {
	try {
		await loadEngine();
		switch (request.type) {
			case 'review':
				return { id: request.id, ok: true, result: wasm.review_game(request.record) };
			case 'bot': {
				bots.get(request.player)?.free();
				bots.set(request.player, new wasm.WasmBot(request.variant, request.difficulty, request.player, request.seed));
				return { id: request.id, ok: true, result: true };
			}
			case 'choose': {
				const bot = bots.get(request.player);
				if (!bot) throw new Error(`no bot for ${request.player}`);
				const move = bot.chooseMove(request.view);
				return { id: request.id, ok: true, result: move === undefined ? null : (JSON.parse(move) as Move) };
			}
			case 'simulate': {
				const stats = wasm.simulate(request.rules, request.a, request.b, request.games, request.seed);
				return { id: request.id, ok: true, result: stats };
			}
		}
	} catch (error) {
		const failure = toEngineError(error);
		return { id: request.id, ok: false, code: failure.code, message: failure.message };
	}
}

self.onmessage = (event: MessageEvent<WorkerRequest>) => {
	void handle(event.data).then((response) => self.postMessage(response));
};
