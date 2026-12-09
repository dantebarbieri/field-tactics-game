import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { combatChart, defaultRules, LocalGame } from './game';
import { loadEngine, EngineError } from './wasm';
import { ROSTER } from '../pieces';
import type { CombatChart, Outcome, PieceKind, Player, PlayerView } from './types';

beforeAll(async () => {
	const wasm = fileURLToPath(new URL('../pkg/field_tactics_wasm_bg.wasm', import.meta.url));
	await loadEngine(readFileSync(wasm));
});

const cell = (chart: CombatChart, attacker: PieceKind, defender: PieceKind): Outcome | null => {
	const row = chart.rows.find((entry) => entry.attacker === attacker);
	return row?.results[chart.kinds.indexOf(defender)] ?? null;
};

function started(seed = 7): { game: LocalGame; first: Player } {
	const game = LocalGame.create({}, seed);
	for (const player of ['south', 'north'] as const) {
		game.randomFill(player);
		game.ready(player);
	}
	const first = game.view('south').turn;
	if (first === null) throw new Error('the game should be under way');
	return { game, first };
}

describe('the rules core through WASM', () => {
	it('keeps the DS defaults for options a caller leaves out', () => {
		const partial = LocalGame.create({ lateral_movement: 'unlimited' }, 1).view('south').rules;
		expect(partial.lateral_movement).toBe('unlimited');
		expect(partial.captured_enemy_visible).toBe(true);
		expect(defaultRules().lateral_movement).toBe('one_space');
	});

	it('exposes the official strength chart, with no fixed Regiment column', () => {
		const chart = combatChart();
		expect(chart.rows).toHaveLength(14);
		expect(chart.kinds).toHaveLength(16);
		expect(chart.rows.some((row) => row.attacker === 'flag' || row.attacker === 'mine')).toBe(false);
		expect(chart.rows.every((row) => row.results[chart.kinds.indexOf('flag')] === null)).toBe(true);
		expect(cell(chart, 'general', 'spy')).toBe('defender_wins');
		expect(cell(chart, 'spy', 'general')).toBe('attacker_wins');
		expect(cell(chart, 'captain', 'captain')).toBe('both_removed');
		expect(cell(chart, 'engineer', 'mine')).toBe('attacker_wins');
		expect(cell(chart, 'airplane', 'mine')).toBe('attacker_wins');
		expect(cell(chart, 'general', 'airplane')).toBe('attacker_wins');
		expect(cell(chart, 'colonel', 'airplane')).toBe('defender_wins');
	});

	it('deals 23 pieces a side and only shows a player their own army', () => {
		const { game, first } = started();
		const south = game.view('south');
		expect(south.phase).toBe('play');
		const mine = south.pieces.filter((piece) => piece.owner === 'south');
		const theirs = south.pieces.filter((piece) => piece.owner === 'north');
		expect(mine).toHaveLength(23);
		expect(theirs).toHaveLength(23);
		expect(mine.every((piece) => piece.kind !== null)).toBe(true);
		expect(theirs.every((piece) => piece.kind === null)).toBe(true);
		const counts = new Map<string, number>();
		for (const piece of mine) counts.set(piece.kind!, (counts.get(piece.kind!) ?? 0) + 1);
		for (const [kind, count] of Object.entries(ROSTER)) expect(counts.get(kind)).toBe(count);
		expect(south.legal_moves.length > 0).toBe(first === 'south');
	});

	it('never leaks an enemy identity in any serialised view', () => {
		const { game } = started(11);
		const hidden = (view: PlayerView, enemy: Player) =>
			view.pieces.filter((piece) => piece.owner === enemy).every((piece) => piece.kind === null);
		expect(hidden(game.view('south'), 'north')).toBe(true);
		expect(hidden(game.view('north'), 'south')).toBe(true);
		expect(game.view('spectator').pieces.every((piece) => piece.kind === null)).toBe(true);
	});

	it('reports an out-of-turn move as a typed error', () => {
		const { game, first } = started();
		const other: Player = first === 'south' ? 'north' : 'south';
		try {
			game.play(other, { from: { row: 0, col: 0 }, to: { row: 1, col: 0 } });
			throw new Error('the move should have been refused');
		} catch (error) {
			expect(error).toBeInstanceOf(EngineError);
			expect((error as EngineError).code).toBe('not_your_turn');
		}
	});

	it('shows captured kinds face-up to both sides while the game is on', () => {
		const { game, first } = started(3);
		const opening = game.view(first).legal_moves;
		// Packed armies leave only the bridge crossings, and every one of them is an attack.
		expect(opening.length).toBeGreaterThan(0);
		const report = game.play(first, opening[0]);
		expect(report.combat).not.toBeNull();
		for (const viewer of ['south', 'north'] as const) {
			const view = game.view(viewer);
			const lost = [...view.captured.south, ...view.captured.north];
			expect(lost.length).toBeGreaterThan(0);
			expect(lost.every((piece) => piece.kind !== null)).toBe(true);
			expect(view.last_move?.piece_id).toBe(report.piece_id);
		}
	});
});
