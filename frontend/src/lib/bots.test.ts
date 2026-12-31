import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { botLevel, botsFromNames, NO_BOTS, shownNames } from './bots';
import { loadLastBots, saveLastBots } from './replay/replay';

describe('bot names', () => {
	it('drops "(bot)" only from a seat a bot holds', () => {
		const names = { south: 'General (bot)', north: 'General (bot)' };
		expect(shownNames(names, { south: null, north: 'general' })).toEqual({ south: 'General (bot)', north: 'General' });
		expect(shownNames({ south: 'Ada', north: 'Stratego-General' }, { south: null, north: 'general' }).north).toBe('Stratego-General');
	});

	it('has a label and a line for every strength in both games', () => {
		expect(botLevel('stratego', 'general')).toMatchObject({ label: 'General', blurb: 'Hard. Weighs risk and progress most carefully.' });
		expect(botLevel('field_tactics', 'recruit')?.label).toBe('Recruit');
		expect(botLevel('stratego', 'unknown')).toBeNull();
	});
});

describe('the bots in a replay', () => {
	it('recognizes every bot account and the names used without accounts', () => {
		const manifest = JSON.parse(readFileSync(new URL('../../../bots.json', import.meta.url), 'utf8')) as {
			bots: { strategy: string; name: string }[];
		};
		for (const bot of manifest.bots) {
			expect(botsFromNames({ south: 'Ada', north: bot.name })).toEqual({ south: null, north: bot.strategy.split('-')[1] });
		}
		expect(botsFromNames({ south: 'Sergeant (bot)', north: 'Ada' })).toEqual({ south: 'sergeant', north: null });
	});

	it('leaves people alone', () => {
		expect(botsFromNames({ south: 'General', north: 'Robo (bot)' })).toEqual(NO_BOTS);
		expect(botsFromNames({ south: 'Ada', north: 'Computer' })).toEqual(NO_BOTS);
		expect(botsFromNames({ south: null, north: null })).toEqual(NO_BOTS);
	});

	it('knows the computer from a game on this device, and its strength when that was kept', () => {
		expect(botsFromNames({ south: 'You', north: 'Computer' })).toEqual({ south: null, north: 'unknown' });
		const kept = new Map<string, string>();
		const storage = { getItem: (key: string) => kept.get(key) ?? null, setItem: (key: string, value: string) => void kept.set(key, value) };
		expect(loadLastBots(storage)).toBeNull();
		saveLastBots(storage, { south: null, north: 'general' });
		expect(loadLastBots(storage)).toEqual({ south: null, north: 'general' });
		kept.forEach((_, key) => kept.set(key, '{"north":"wizard"}'));
		expect(loadLastBots(storage)).toEqual(NO_BOTS);
	});
});
