import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { combatChart, defaultRules, LocalGame } from './game';
import { loadEngine, EngineError } from './wasm';
import { review_game } from '../pkg/field_tactics_wasm.js';
import { describe as explain, type Decision } from '../replay/review';
import { ROSTER, STRATEGO_ROSTER } from '../pieces';
import type { CombatChart, Outcome, PieceKind, Player, PlayerView, RuleSet, Variant } from './types';

beforeAll(async () => {
	const wasm = fileURLToPath(new URL('../pkg/field_tactics_wasm_bg.wasm', import.meta.url));
	await loadEngine(readFileSync(wasm));
});

const cell = (chart: CombatChart, attacker: PieceKind, defender: PieceKind): Outcome | null => {
	const row = chart.rows.find((entry) => entry.attacker === attacker);
	return row?.results[chart.kinds.indexOf(defender)] ?? null;
};

function started(seed = 7, variant: Variant = 'field_tactics'): { game: LocalGame; first: Player } {
	const game = LocalGame.create(variant, {}, seed);
	for (const player of ['south', 'north'] as const) {
		game.randomFill(player);
		game.ready(player);
	}
	const first = game.view('south').turn;
	if (first === null) throw new Error('the game should be under way');
	return { game, first };
}

describe('the rules core through WASM', () => {
	it.each(['stratego', 'field_tactics'] as const)('reviews a completed %s game through the worker API', (variant) => {
		const { game, first } = started(42, variant);
		let player = first;
		for (let i = 0; i < 8; i++) {
			const view = game.view(player);
			if (view.phase === 'over') break;
			game.play(player, view.legal_moves[0]);
			player = player === 'north' ? 'south' : 'north';
		}
		if (game.view(player).phase !== 'over') game.resign(player);
		const record = game.record()!;
		const rows = JSON.parse(review_game(JSON.stringify(record))) as Decision[];
		expect(rows.length).toBeGreaterThan(0);
		for (const row of rows) {
			expect(record.actions[row.step - 1].player).toBe(row.player);
			expect(explain(row.played, variant, row.player)).not.toMatch(/Hidden piece|NaN/);
			expect(explain(row.alternative, variant, row.player)).not.toMatch(/Hidden piece|NaN/);
		}
		game.free();
	});

	it('keeps the DS defaults for options a caller leaves out', () => {
		const partial = LocalGame.create('field_tactics', { lateral_movement: 'unlimited' }, 1).view('south')
			.rules as RuleSet;
		expect(partial.lateral_movement).toBe('unlimited');
		expect(partial.captured_enemy_visible).toBe(true);
		expect((defaultRules() as RuleSet).lateral_movement).toBe('one_space');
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

	it('never leaks an enemy identity in any serialized view', () => {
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

describe('classic Stratego through WASM', () => {
	it('exposes the 40-piece army and a chart with a real Flag column', () => {
		const chart = combatChart('stratego');
		expect(chart.variant).toBe('stratego');
		expect(chart.kinds).toHaveLength(12);
		expect(chart.rows).toHaveLength(10);
		expect(chart.roster.reduce((sum, entry) => sum + entry.count, 0)).toBe(40);
		for (const entry of chart.roster) expect(STRATEGO_ROSTER[entry.kind as keyof typeof STRATEGO_ROSTER]).toBe(entry.count);
		expect(cell(chart, 'st_marshal', 'st_general')).toBe('attacker_wins');
		expect(cell(chart, 'st_general', 'st_marshal')).toBe('defender_wins');
		expect(cell(chart, 'st_spy', 'st_marshal')).toBe('attacker_wins');
		expect(cell(chart, 'st_miner', 'st_bomb')).toBe('attacker_wins');
		expect(cell(chart, 'st_captain', 'st_bomb')).toBe('defender_wins');
		expect(cell(chart, 'st_captain', 'st_captain')).toBe('both_removed');
		expect(chart.rows.every((row) => row.results[chart.kinds.indexOf('st_flag')] === 'attacker_wins')).toBe(true);
	});

	it('deals 40 pieces a side, red first, with the enemy army hidden', () => {
		const { game, first } = started(5, 'stratego');
		const south = game.view('south');
		expect(south.variant).toBe('stratego');
		expect(first).toBe('south');
		const mine = south.pieces.filter((piece) => piece.owner === 'south');
		const theirs = south.pieces.filter((piece) => piece.owner === 'north');
		expect(mine).toHaveLength(40);
		expect(theirs).toHaveLength(40);
		expect(theirs.every((piece) => piece.kind === null)).toBe(true);
		const counts = new Map<string, number>();
		for (const piece of mine) counts.set(piece.kind!, (counts.get(piece.kind!) ?? 0) + 1);
		for (const [kind, count] of Object.entries(STRATEGO_ROSTER)) expect(counts.get(kind)).toBe(count);
		expect(south.legal_moves.length).toBeGreaterThan(0);
	});

	it('never mixes the two games: a Field Tactics piece is refused in Stratego', () => {
		const game = LocalGame.create('stratego', {}, 1);
		try {
			game.place('south', 'general', { row: 6, col: 0 });
			throw new Error('the placement should have been refused');
		} catch (error) {
			expect(error).toBeInstanceOf(EngineError);
		}
	});
});
