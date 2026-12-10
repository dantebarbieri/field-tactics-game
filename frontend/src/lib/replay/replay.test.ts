import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { beforeAll, describe, expect, it } from 'vitest';
import { LocalGame, replayLabels, replayViewAs } from '#lib/engine/game.ts';
import type { GameRecord } from '#lib/engine/types.ts';
import { loadEngine } from '#lib/engine/wasm.ts';
import {
	clampStep,
	exportJson,
	isLocalRef,
	loadNotes,
	loadStashed,
	parseReplay,
	saveNotes,
	ReplayError,
	stashReplay,
	stepCount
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

	it('refuses things that are not replays', () => {
		expect(() => parseReplay('not json')).toThrow(ReplayError);
		expect(() => parseReplay('{"hello": 1}')).toThrow(ReplayError);
		expect(() => parseReplay(JSON.stringify({ replay_format: 2, steps: [], record: finished() }))).toThrow(/newer/);
	});

	it('keeps a finished game on this device for the replay page', () => {
		const store = new Map<string, string>();
		const storage = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
		expect(loadStashed(storage)).toBeNull();
		const record = finished();
		expect(stashReplay(storage, record, { south: 'Ann', north: 'Bo' })).toBe(true);
		expect(loadStashed(storage)).toMatchObject({ record, names: { south: 'Ann', north: 'Bo' } });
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

	it('keeps the step within the game and recognises server ids', () => {
		const record = finished();
		const last = stepCount(record) - 1;
		expect(clampStep(-3, record)).toBe(0);
		expect(clampStep(last + 5, record)).toBe(last);
		expect(clampStep(Number.NaN, record)).toBe(0);
		expect(isLocalRef('0123456789abcdef0123456789abcdef')).toBe(true);
		expect(isLocalRef('../etc/passwd')).toBe(false);
		expect(isLocalRef(null)).toBe(false);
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
