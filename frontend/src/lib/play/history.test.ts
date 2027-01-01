import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { LocalGame, pieceHints, replayHistory, replayViewAs } from '#lib/engine/game.ts';
import type { GameRecord, Player, PlayerView } from '#lib/engine/types.ts';
import { loadEngine } from '#lib/engine/wasm.ts';
import { moveLog, pastView } from './history';

beforeAll(async () => {
	const wasm = fileURLToPath(new URL('../pkg/field_tactics_wasm_bg.wasm', import.meta.url));
	await loadEngine(readFileSync(wasm));
});

/** The Field Tactics game a player reported, South against the computer. */
const reported = JSON.parse(
	readFileSync(fileURLToPath(new URL('../../../../fixtures/user-game-field-tactics.json', import.meta.url)), 'utf8')
) as { record: GameRecord };

/** A Stratego game played with the first legal move each turn, stopped mid-game. */
function strategoRecord(): GameRecord {
	const game = LocalGame.create('stratego', {}, 5);
	for (const player of ['south', 'north'] as const) {
		game.randomFill(player);
		game.ready(player);
	}
	for (let i = 0; i < 80; i++) {
		const view = game.view('all');
		if (view.phase !== 'play' || !view.turn) break;
		const mine = game.view(view.turn);
		const move = mine.legal_moves[(i * 7) % mine.legal_moves.length];
		game.play(view.turn, move);
	}
	const record = game.record()!;
	game.free();
	return record;
}

const shape = (view: PlayerView) => ({
	ply: view.ply,
	turn: view.turn,
	pieces: [...view.pieces].sort((a, b) => a.id - b.id),
	captured: {
		south: [...view.captured.south].sort((a, b) => a.id - b.id),
		north: [...view.captured.north].sort((a, b) => a.id - b.id)
	},
	last_move: view.last_move,
	prior_move: view.prior_move
});

describe('pastView', () => {
	const cases: [string, () => GameRecord, number][] = [
		['field tactics', () => reported.record, 50],
		['stratego', strategoRecord, 60]
	];
	for (const [name, make, plies] of cases) {
		for (const side of ['south', 'north'] as Player[]) {
			it(`${name}: matches what ${side} saw at every earlier move`, () => {
				const record = make();
				const history = replayHistory(record).slice(0, plies);
				const now = replayViewAs(record, plies, side);
				expect(now.phase).toBe('play');
				for (let ply = 0; ply <= plies; ply++) {
					const past = pastView(now, history, ply);
					expect(shape(past), `ply ${ply}`).toEqual(shape(replayViewAs(record, ply, side)));
					if (ply < plies) expect(past.legal_moves).toEqual([]);
				}
			});
		}
	}
});

describe('moveLog and hints on the reported game', () => {
	const history = () => replayHistory(reported.record);

	it('names your own pieces and keeps the enemy hidden unless captured face-up', () => {
		const now = replayViewAs(reported.record, 20, 'south');
		const log = moveLog(now, history().slice(0, 20));
		expect(log).toHaveLength(20);
		expect(log[0]).toMatchObject({ ply: 1, turn: 1, mover: 'south', kind: 'tank', route: 'b4×b5', result: 'won' });
		expect(log[7].route).toBe('NHQ×c2');
		expect(log[1].kind).toBeNull();
		expect(log[1].turn).toBe(1);
		const hiddenNorth = new Set(now.pieces.filter((piece) => piece.owner === 'north').map((piece) => piece.id));
		for (const entry of log)
			if (entry.mover === 'north' && hiddenNorth.has(history()[entry.ply - 1].piece_id)) {
				expect(entry.kind).toBeNull();
			}
	});

	it('rewinding a player replay retracts future identities, outcomes and public reveals', () => {
		const record = strategoRecord();
		const reports = replayHistory(record);
		const through = reports.findIndex((move) => move.combat);
		const view = replayViewAs(record, through, 'south');
		const moves = moveLog(view, reports, through);
		expect(moves.slice(0, through)).toEqual(moveLog(view, reports.slice(0, through)));
		for (const entry of moves.slice(through)) {
			expect(entry).toMatchObject({ kind: null, result: null, defender: null });
			expect(entry.route).toContain('→');
			expect(entry.text).toMatch(/piece moved/i);
		}
	});

	it('keeps both icons anonymous for a spectator, including an unknown defender', () => {
		const reports = history().slice(0, 20);
		const record = { ...reported.record, rules: { ...reported.record.rules, captured_enemy_visible: false } };
		const now = replayViewAs(record, 20, 'spectator');
		const log = moveLog(now, reports);
		const fight = log.find((entry) => entry.defender && !entry.defender.kind);
		expect(fight?.kind).toBeNull();
		expect(fight?.route).toContain('×');
		expect(fight?.result).toBeTruthy();
		expect(log.find((entry) => !entry.defender)?.route).toContain('–');
	});

	it('uses both publicly revealed ranks in Classic fights', () => {
		const record = strategoRecord();
		const reports = replayHistory(record);
		const index = reports.findIndex((move) => move.combat);
		const now = replayViewAs(record, index + 1, 'spectator');
		const fight = moveLog(now, reports.slice(0, index + 1))[index];
		const revealed = new Map(reports[index].revealed?.map((p) => [p.id, p.kind]));
		expect(fight.kind).toEqual(revealed.get(reports[index].piece_id));
		expect(fight.defender?.kind).toEqual(revealed.get(reports[index].combat!.defender.id));
	});

	it('works out that a piece that flew four rows is an Airplane', () => {
		const now = replayViewAs(reported.record, 2, 'south');
		const all = history();
		const hints = pieceHints(now, all.slice(0, 2));
		const flier = hints.find((hint) => hint.id === all[1].piece_id);
		expect(flier?.kinds).toEqual(['airplane']);
		expect(hints.every((hint) => hint.owner === 'north')).toBe(true);
	});
});
