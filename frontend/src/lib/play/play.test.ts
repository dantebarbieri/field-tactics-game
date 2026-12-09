import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { combatChart, LocalGame } from '../engine/game';
import { loadEngine } from '../engine/wasm';
import type { CombatChart, GameResult, PieceKind, Player, PlayerView } from '../engine/types';
import { regimentColumn, matchupsFor } from './chart';
import { enemyLeft, inspectCell, stampCounts } from './inspect';
import { replayPlan } from './frames';
import { LocalSession } from './local.svelte';
import { resultText } from './result';
import { planRearrange, undoSteps } from './setup';
import { geometryFor } from '../geometry';
import { ROSTER } from '../pieces';

const { stepCell } = geometryFor('field_tactics');

beforeAll(async () => {
	const wasm = fileURLToPath(new URL('../pkg/field_tactics_wasm_bg.wasm', import.meta.url));
	await loadEngine(readFileSync(wasm));
});

const NAMES = { south: 'Ada', north: 'Bo' };

describe('resultText', () => {
	const won: GameResult = { winner: 'south', reason: 'headquarters_entered' };

	it('speaks to the viewer against the computer', () => {
		const text = resultText(won, 'south', NAMES, 'bot');
		expect(text.headline).toBe('You won');
		expect(text.outcome).toBe('win');
		expect(resultText(won, 'north', NAMES, 'bot').outcome).toBe('loss');
	});

	it('uses names, and no personal outcome, when two people share a screen', () => {
		const text = resultText({ winner: 'north', reason: 'resigned' }, 'south', NAMES, 'hotseat');
		expect(text.headline).toBe('Bo won');
		expect(text.reason).toBe('Ada resigned.');
		expect(text.outcome).toBeNull();
	});

	it('calls mutual annihilation a draw that counts against both', () => {
		const text = resultText({ winner: null, reason: 'mutual_annihilation' }, 'south', NAMES, 'bot');
		expect(text.headline).toBe('Draw');
		expect(text.outcome).toBe('draw');
		expect(text.reason).toContain('loss for both');
	});
});

describe('the Regiment column', () => {
	const chart: CombatChart = {
		variant: 'field_tactics',
		roster: [],
		kinds: ['captain', 'major', 'flag'],
		rows: [
			{ attacker: 'captain', results: ['both_removed', 'defender_wins', null] },
			{ attacker: 'major', results: ['attacker_wins', 'both_removed', null] }
		]
	};

	it('copies the column of the piece standing behind it', () => {
		expect(regimentColumn(chart, 'captain')).toEqual(['both_removed', 'attacker_wins']);
	});

	it('loses to anything when nothing is behind it, and is unknown when the layout is', () => {
		expect(regimentColumn(chart, null)).toEqual(['attacker_wins', 'attacker_wins']);
		expect(regimentColumn(chart, undefined)).toBeNull();
	});

	it('feeds the matchup lists, leaving the Regiment out when it is unknown', () => {
		expect(matchupsFor(chart, 'major', 'captain')).toEqual({
			wins: ['captain', 'flag'],
			loses: [],
			ties: ['major']
		});
		expect(matchupsFor(chart, 'major', undefined).wins).toEqual(['captain']);
		expect(matchupsFor(chart, 'flag', 'captain')).toEqual({ wins: [], loses: [], ties: [] });
	});

	it('matches the Captain column cell for cell when a Captain stands behind it, as on the DS', () => {
		const real = combatChart();
		const regiment = regimentColumn(real, 'captain');
		const captain = real.kinds.indexOf('captain');
		expect(regiment).toEqual(real.rows.map((row) => row.results[captain]));
	});
});

function started(seed: number): { game: LocalGame; first: Player } {
	const game = LocalGame.create('field_tactics', {}, seed);
	for (const player of ['south', 'north'] as const) {
		game.randomFill(player);
		game.ready(player);
	}
	return { game, first: game.view('south').turn! };
}

describe('what a viewer may be told about a cell', () => {
	it('names your own piece, hides an enemy one and keeps a stamp as a guess', () => {
		const { game, first } = started(5);
		const view = game.view(first);
		const own = view.pieces.find((piece) => piece.owner === first)!;
		const enemy = view.pieces.find((piece) => piece.owner !== first)!;

		const mine = inspectCell(view, {}, own.pos);
		expect(mine.mine).toBe(true);
		expect(mine.kind).toBe(own.kind);
		expect(mine.title.startsWith('Your ')).toBe(true);

		const hidden = inspectCell(view, {}, enemy.pos);
		expect(hidden.kind).toBeNull();
		expect(hidden.title).toBe('An enemy piece, identity hidden');

		const guessed = inspectCell(view, { [enemy.id]: 'general' }, enemy.pos);
		expect(guessed.kind).toBeNull();
		expect(guessed.stamp).toBe('general');
		expect(guessed.title).toBe('An enemy piece, stamped General (your guess)');
	});

	it('ignores a stamp on your own piece and reports an empty cell', () => {
		const { game, first } = started(5);
		const view = game.view(first);
		const own = view.pieces.find((piece) => piece.owner === first)!;
		expect(inspectCell(view, { [own.id]: 'spy' }, own.pos).stamp).toBeNull();
		const setupView = LocalGame.create('field_tactics', {}, 1).view('south');
		expect(inspectCell(setupView, {}, { row: 5, col: 0 }).title).toBe('Empty cell');
	});

	it('shows every identity once the game is over', () => {
		const { game, first } = started(5);
		game.resign(first);
		const view = game.view(first);
		expect(view.phase).toBe('over');
		const enemy = view.pieces.find((piece) => piece.owner !== first)!;
		const info = inspectCell(view, { [enemy.id]: 'spy' }, enemy.pos);
		expect(info.kind).toBe(enemy.kind);
		expect(info.stamp).toBeNull();
	});
});

describe('stamp bookkeeping', () => {
	it('counts the enemy left from the roster less the face-up captures', () => {
		const view = {
			captured: {
				south: [{ id: 1, owner: 'south', kind: 'general' }],
				north: [
					{ id: 2, owner: 'north', kind: 'captain' },
					{ id: 3, owner: 'north', kind: 'engineer' },
					{ id: 4, owner: 'north', kind: null }
				]
			}
		} as unknown as PlayerView;
		const left = enemyLeft(view, 'south');
		expect(left.captain).toBe(ROSTER.captain - 1);
		expect(left.engineer).toBe(ROSTER.engineer - 1);
		expect(left.general).toBe(ROSTER.general);
		expect(enemyLeft(view, null)).toEqual(ROSTER);
	});

	it('counts stamps on hidden pieces still in play, without a cap', () => {
		const view = {
			pieces: [
				{ id: 10, owner: 'north', kind: null, pos: { row: 1, col: 0 } },
				{ id: 11, owner: 'north', kind: null, pos: { row: 1, col: 1 } },
				{ id: 12, owner: 'north', kind: null, pos: { row: 1, col: 2 } },
				{ id: 13, owner: 'south', kind: 'spy', pos: { row: 6, col: 0 } }
			]
		} as unknown as PlayerView;
		const stamps: Record<number, PieceKind> = { 10: 'general', 11: 'general', 12: 'general', 13: 'general', 99: 'spy' };
		expect(stampCounts(stamps, view)).toEqual({ general: 3 });
	});
});

describe('replay', () => {
	it('rebuilds the last move without showing more than the original animation did', () => {
		const { game, first } = started(9);
		const move = game.view(first).legal_moves[0];
		const report = game.play(first, move);

		for (const viewer of ['south', 'north'] as const) {
			const view = game.view(viewer);
			const plan = replayPlan(view)!;
			expect(plan.report).toEqual(report);
			expect(plan.text.length).toBeGreaterThan(0);
			expect(plan.before.some((piece) => piece.id === report.piece_id)).toBe(true);
			// A surviving enemy piece stays face-down; only face-up captures may be named.
			const alive = plan.after.filter((piece) => !piece.fading && piece.owner !== viewer);
			expect(alive.every((piece) => piece.kind === null)).toBe(true);
		}
	});

	it('has nothing to replay before the first move', () => {
		const { game, first } = started(9);
		expect(replayPlan(game.view(first))).toBeNull();
	});
});

describe('setup rearranging', () => {
	const placements = [
		{ kind: 'captain' as const, pos: { row: 5, col: 0 } },
		{ kind: 'mine' as const, pos: { row: 6, col: 0 } },
		{ kind: 'spy' as const, pos: { row: 4, col: 1 } }
	];
	const bridgeFronts = [
		{ row: 4, col: 1 },
		{ row: 4, col: 4 }
	];

	it('moves a piece to an empty cell and swaps two pieces', () => {
		const move = planRearrange('south', placements, bridgeFronts, { row: 5, col: 0 }, { row: 5, col: 2 });
		expect(move).toEqual({
			ok: true,
			steps: [
				{ op: 'remove', pos: { row: 5, col: 0 } },
				{ op: 'place', kind: 'captain', pos: { row: 5, col: 2 } }
			]
		});
		const swap = planRearrange('south', placements, bridgeFronts, { row: 5, col: 0 }, { row: 6, col: 0 });
		expect(swap.ok && swap.steps).toHaveLength(4);
	});

	it('refuses what the engine would refuse, with a reason, before touching the board', () => {
		const notYours = planRearrange('south', placements, bridgeFronts, { row: 5, col: 0 }, { row: 2, col: 0 });
		expect(notYours).toEqual({ ok: false, reason: 'Pieces start on your own half of the board.' });
		const mineOnBridge = planRearrange('south', placements, bridgeFronts, { row: 6, col: 0 }, { row: 4, col: 4 });
		expect(mineOnBridge.ok).toBe(false);
		const swapMineToBridge = planRearrange('south', placements, bridgeFronts, { row: 6, col: 0 }, { row: 4, col: 1 });
		expect(swapMineToBridge).toEqual({
			ok: false,
			reason: 'Mines and the Regiment cannot start on the cells in front of a bridge.'
		});
		const swapMineFromBridge = planRearrange('south', placements, bridgeFronts, { row: 4, col: 1 }, { row: 6, col: 0 });
		expect(swapMineFromBridge).toEqual({
			ok: false,
			reason: 'That swap would put a Mine or the Regiment in front of a bridge.'
		});
		const captainOntoSpy = planRearrange('south', placements, bridgeFronts, { row: 5, col: 0 }, { row: 4, col: 1 });
		expect(captainOntoSpy.ok).toBe(true);
	});

	it('builds the steps that put the board back', () => {
		const plan = planRearrange('south', placements, bridgeFronts, { row: 5, col: 0 }, { row: 6, col: 0 });
		if (!plan.ok) throw new Error('the swap should be allowed');
		const undo = undoSteps(placements, plan.steps.slice(0, 2));
		expect(undo.filter((step) => step.op === 'remove')).toHaveLength(2);
		expect(undo.filter((step) => step.op === 'place')).toEqual([
			{ op: 'place', kind: 'captain', pos: { row: 5, col: 0 } },
			{ op: 'place', kind: 'mine', pos: { row: 6, col: 0 } }
		]);
	});
});

describe('keyboard steps follow the screen', () => {
	it('moves up the screen toward the enemy for either seat', () => {
		expect(stepCell({ row: 5, col: 1 }, 'up', 'south')).toEqual({ row: 4, col: 1 });
		expect(stepCell({ row: 2, col: 1 }, 'up', 'north')).toEqual({ row: 3, col: 1 });
	});

	it('crosses a two-cell base camp in one step and stays on the board', () => {
		expect(stepCell({ row: 7, col: 2 }, 'right', 'south')).toEqual({ row: 7, col: 4 });
		expect(stepCell({ row: 7, col: 2 }, 'down', 'south')).toEqual({ row: 7, col: 2 });
		expect(stepCell({ row: 0, col: 0 }, 'left', 'south')).toEqual({ row: 0, col: 0 });
	});
});

describe('pass-and-play', () => {
	it('hides the board behind a curtain between turns and keeps stamps with their seat', async () => {
		const session = await LocalSession.create({ kind: 'hotseat', seed: 5 });
		try {
			await session.ready();
			expect(session.curtain).toBe('north');
			expect(session.view.viewer).toBeNull();
			expect(session.place('captain', { row: 4, col: 0 })).toBe(false);
			session.dismissCurtain();
			expect(session.viewer).toBe('north');
			await session.ready();

			const first = (session.curtain ?? session.viewer)!;
			if (session.curtain) session.dismissCurtain();
			expect(session.viewer).toBe(first);
			expect(session.view.phase).toBe('play');
			expect(session.view.legal_moves.length).toBeGreaterThan(0);

			const enemy = session.view.pieces.find((piece) => piece.owner !== first)!;
			const own = session.view.pieces.find((piece) => piece.owner === first)!;
			session.stamp(own.id, 'spy');
			expect(session.stamps()).toEqual({});
			session.stamp(enemy.id, 'general');
			expect(session.stamps()).toEqual({ [enemy.id]: 'general' });

			await session.move(session.view.legal_moves[0]);
			expect(session.curtain).not.toBeNull();
			expect(session.view.viewer).toBeNull();
			expect(session.view.pieces.every((piece) => piece.kind === null)).toBe(true);
			expect(session.stamps()).toEqual({});
			session.dismissCurtain();
			expect(session.viewer).not.toBe(first);
			expect(session.stamps()).toEqual({});
		} finally {
			session.dispose();
		}
	});
});
