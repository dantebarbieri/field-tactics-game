import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { LocalGame, replayLabels, replayViewAs } from '#lib/engine/game.ts';
import type { GameRecord } from '#lib/engine/types.ts';
import { loadEngine } from '#lib/engine/wasm.ts';
import {
	bundleBots,
	clampStep,
	exportFileName,
	exportJson,
	loadNotes,
	loadStashed,
	parseLocalRef,
	parseReplay,
	saveNotes,
	ReplayError,
	ReplayUnsupported,
	replayPageHref,
	replayTarget,
	RULES_REV,
	stashReplay,
	stepCount,
	storedView,
	UNSUPPORTED_MESSAGE
} from './replay';

beforeAll(async () => {
	const wasm = fileURLToPath(new URL('../pkg/field_tactics_wasm_bg.wasm', import.meta.url));
	await loadEngine(readFileSync(wasm));
});

/** A short finished game: both sides set up at random and south resigns. */
function finished(): GameRecord {
	const game = LocalGame.create('stratego', {}, 11);
	for (const player of ['south', 'north'] as const) {
		game.randomFill(player);
		game.ready(player);
	}
	game.resign('south');
	const record = game.record();
	if (!record) throw new Error('a finished game has a record');
	return record;
}

describe('loading a replay', () => {
	it('reads a bare record, a saved record with names, and a server bundle', () => {
		const record = finished();
		expect(parseReplay(JSON.stringify(record)).record).toEqual(record);

		const named = parseReplay(JSON.stringify({ record, names: { south: 'Ann', north: 7 } }));
		expect(named.names).toEqual({ south: 'Ann', north: null });

		const bundle = {
			replay_format: 1,
			game: 'stratego',
			variant: 'stratego',
			rules_rev: 2,
			engine_build: 'test',
			seed: '1',
			header: { seats: [{ seat: 'north', display_name: 'Bo', symbol: 'N' }], room_code: 'ABCD', outcome: null },
			record,
			steps: [{ idx: 0, actor_seat: null, label: 'Start', view_after: {} }]
		};
		const loaded = parseReplay(JSON.stringify(bundle), 'ab'.repeat(16));
		expect(loaded.names).toEqual({ south: null, north: 'Bo' });
		expect(loaded.labels).toEqual(['Start']);
		expect(loaded.localRef).toBe('ab'.repeat(16));
		expect(JSON.parse(exportJson(loaded))).toEqual(bundle);
	});

	it('reads a public copy, which names its bots and has no room', () => {
		const record = finished();
		const seats = [
			{ seat: 'south', display_name: 'Player 1', symbol: 'S', bot: 'general' },
			{ seat: 'north', display_name: 'Stratego-Recruit', symbol: 'N' }
		];
		const copy = { replay_format: 1, game: 'stratego', variant: 'stratego', rules_rev: 2, engine_build: 'test', shared_by: 'north', header: { seats, outcome: null }, record, steps: [] };
		const loaded = parseReplay(JSON.stringify(copy));
		expect(bundleBots(loaded)).toEqual({ south: 'general', north: null });
		expect(exportFileName(loaded)).toBe('stratego-replay-game.json');
		expect(bundleBots(parseReplay(JSON.stringify({ ...copy, shared_by: undefined })))).toBeNull();
	});

	it('refuses things that are not replays', () => {
		expect(() => parseReplay('not json')).toThrow(ReplayError);
		expect(() => parseReplay('{"hello": 1}')).toThrow(ReplayError);
		expect(() => parseReplay(JSON.stringify({ replay_format: 2, steps: [], record: finished() }))).toThrow(ReplayUnsupported);
	});

	it('offers an unsupported bundle for download and plays another rules revision from its stored views', () => {
		const record = finished();
		const text = JSON.stringify({ replay_format: 99, steps: [], record });
		try {
			parseReplay(text);
			expect.unreachable();
		} catch (error) {
			expect(error).toBeInstanceOf(ReplayUnsupported);
			expect((error as ReplayUnsupported).text).toBe(text);
			expect((error as Error).message).toBe(UNSUPPORTED_MESSAGE);
		}
		const steps = Array.from({ length: stepCount(record) }, (_, idx) => ({
			idx,
			actor_seat: null,
			label: idx ? `Step ${idx}` : 'Start',
			view_after: replayViewAs(record, idx, 'all')
		}));
		const bundle = { replay_format: 1, rules_rev: RULES_REV + 1, record, steps, header: { seats: [] } };
		const old = parseReplay(JSON.stringify(bundle));
		expect(old.frozen).toBe(true);
		expect(storedView(old, 1)).toEqual(steps[1].view_after);
		expect(old.labels).toEqual(steps.map((step) => step.label));
		const current = parseReplay(JSON.stringify({ ...bundle, rules_rev: RULES_REV }));
		expect(current.frozen).toBe(false);
		// Another rules revision without usable stored views cannot be shown.
		const broken = { ...bundle, steps: steps.map((step) => ({ ...step, view_after: {} })) };
		expect(() => parseReplay(JSON.stringify(broken))).toThrow(ReplayUnsupported);
	});

	it('matches the engine rules revision and links replays by id', () => {
		const core = readFileSync(fileURLToPath(new URL('../../../../field-tactics-core/src/lib.rs', import.meta.url)), 'utf8');
		expect(core).toContain(`pub const RULES_REV: u32 = ${RULES_REV};`);
		expect(replayPageHref('ab'.repeat(16))).toBe(`/stratego/replay/${'ab'.repeat(16)}`);
	});

	it('keeps a finished game on this device for the replay page', () => {
		const store = new Map<string, string>();
		const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
		expect(loadStashed(storage)).toBeNull();
		const record = finished();
		expect(stashReplay(storage, record, { south: 'Ann', north: 'Bo' })).toBe(true);
		expect(loadStashed(storage)).toMatchObject({ record, names: { south: 'Ann', north: 'Bo' } });
	});

	it('opens the server replay when it may, else the copy on this device, else nothing', () => {
		const ref = 'ab'.repeat(16);
		expect(replayTarget(ref, true)).toBe(`/stratego/replay/${ref}`);
		expect(replayTarget(ref, false)).toBe(`/stratego/replay/${ref}`);
		expect(replayTarget(null, true)).toBe('/stratego/replay?from=device');
		const full = {
			setItem: () => {
				throw new Error('quota');
			}
		};
		expect(replayTarget(null, stashReplay(full, finished(), { south: 'Ann', north: 'Bo' }))).toBeNull();
	});

	it('carries private stamps only when asked, and still loads replays without them', () => {
		const record = finished();
		const old = parseReplay(JSON.stringify({ record, names: { south: 'Ann', north: 'Bo' } }));
		expect(old.notes).toEqual({});
		expect(old.seat).toBeNull();

		const stamps = {
			south: [
				{ ply: 0, id: 30, kind: 'flag' },
				{ ply: 2, id: 30, kind: null },
				{ ply: 1, id: 'x', kind: 'nope' }
			]
		};
		const mine = parseReplay(JSON.stringify({ record, names: {}, stamps, seat: 'south' }));
		expect(mine.notes).toEqual({ south: [stamps.south[0], stamps.south[1]] });
		expect(mine.seat).toBe('south');
		expect(JSON.parse(exportJson(mine)).stamps).toBeUndefined();
		expect(JSON.parse(exportJson(mine, true)).stamps).toEqual(mine.notes);

		const store = new Map<string, string>();
		const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
		const ref = 'cd'.repeat(16);
		expect(loadNotes(storage, ref)).toEqual({ notes: {}, seat: null });
		saveNotes(storage, ref, mine.notes, 'south');
		expect(loadNotes(storage, ref)).toEqual({ notes: mine.notes, seat: 'south' });
	});

	it('keeps the step within the game and recognizes server ids', () => {
		const record = finished();
		const last = stepCount(record) - 1;
		expect(clampStep(-3, record)).toBe(0);
		expect(clampStep(last + 5, record)).toBe(last);
		expect(clampStep(Number.NaN, record)).toBe(0);
	});

	it('opens a replay by its stored id or by the UUID accounts history links', () => {
		const stored = '150f23d2d2887f9b8687915a5f0431d5';
		const linked = '150f23d2-d288-7f9b-8687-915a5f0431d5';
		expect(parseLocalRef(stored)).toBe(stored);
		expect(parseLocalRef(linked)).toBe(stored);
		for (const wrong of [
			null,
			'',
			'../etc/passwd',
			stored.toUpperCase(),
			linked.toUpperCase(),
			stored.slice(1),
			linked.slice(1),
			`{${linked}}`,
			`${linked}\n`,
			'150f23d2d288-7f9b-8687-915a5f0431d5',
			'150f23d-2d288-7f9b-8687-915a5f0431d5',
			'g50f23d2-d288-7f9b-8687-915a5f0431d5'
		]) {
			expect(parseLocalRef(wrong)).toBeNull();
		}
	});
});

describe('stepping through a replay', () => {
	it('labels every action and hides what a seat could not see', () => {
		const record = finished();
		const labels = replayLabels(record);
		expect(labels).toHaveLength(record.actions.length);

		const before = record.actions.length - 1;
		const south = replayViewAs(record, before, 'south');
		const north = replayViewAs(record, before, 'north');
		const everything = replayViewAs(record, before, 'all');
		const hidden = (view: typeof south, owner: 'south' | 'north') =>
			view.pieces.filter((piece) => piece.owner === owner && piece.kind === null).length;
		expect(hidden(south, 'north')).toBeGreaterThan(0);
		expect(hidden(south, 'south')).toBe(0);
		expect(hidden(north, 'south')).toBeGreaterThan(0);
		expect(hidden(everything, 'south') + hidden(everything, 'north')).toBe(0);
		expect(replayViewAs(record, record.actions.length, 'all').phase).toBe('over');
	});
});
