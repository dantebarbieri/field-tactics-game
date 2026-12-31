// The computer opponents in the words the interface uses, and which seats they hold.

import { DIFFICULTIES, type Difficulty, type Player, type Variant } from './engine/types';

export interface BotLevel {
	id: Difficulty;
	label: string;
	blurb: string;
}

export const LEVELS: Record<Variant, readonly BotLevel[]> = {
	field_tactics: [
		{ id: 'recruit', label: 'Recruit', blurb: 'Plays almost at random. A gentle first game.' },
		{ id: 'sergeant', label: 'Sergeant', blurb: 'Easy. Sensible, but readable.' },
		{ id: 'commander', label: 'Commander', blurb: 'Normal. Guards its Regiment and probes yours.' },
		{ id: 'general', label: 'General', blurb: 'Hard. Thinks a few moves ahead.' }
	],
	stratego: [
		{ id: 'recruit', label: 'Recruit', blurb: 'Plays almost at random. A gentle first game.' },
		{ id: 'sergeant', label: 'Sergeant', blurb: 'Easy. Sensible, but readable.' },
		{ id: 'commander', label: 'Commander', blurb: 'Normal. Remembers every piece it has seen and plays the odds.' },
		{ id: 'general', label: 'General', blurb: 'Hard. Weighs risk and progress most carefully.' }
	]
};

/** A bot's strength, or `unknown` for a replay file that did not keep it. */
export type BotKind = Difficulty | 'unknown';

/** The bot in each seat; `null` for a person. */
export type BotSeats = Readonly<Record<Player, BotKind | null>>;

export const NO_BOTS: BotSeats = { south: null, north: null };

export function botLevel(game: Variant, bot: BotKind): BotLevel | null {
	return LEVELS[game].find((level) => level.id === bot) ?? null;
}

/** A name as shown beside the badge: without the "(bot)" the server puts in "General (bot)". */
export function shownName(name: string, bot: BotKind | null): string {
	return bot ? name.replace(/ \(bot\)$/, '') : name;
}

export function shownNames(names: Readonly<Record<Player, string>>, bots: BotSeats): Record<Player, string> {
	return { south: shownName(names.south, bots.south), north: shownName(names.north, bots.north) };
}

/** "General (bot)", or a bot account from `bots.json` such as "Stratego-General". */
const BOT_NAME = new RegExp(`^(?:(?:Tactics|Stratego)-(${DIFFICULTIES.join('|')})|(${DIFFICULTIES.join('|')}) \\(bot\\))$`, 'i');

/** The bots in a replay, which keeps names but not who was a bot. */
export function botsFromNames(names: Readonly<Record<Player, string | null>>): BotSeats {
	const bot = (seat: Player): BotKind | null => {
		const match = BOT_NAME.exec(names[seat] ?? '');
		if (match) return (match[1] ?? match[2]).toLowerCase() as Difficulty;
		// How a game against the computer on this device names its seats.
		return names[seat] === 'Computer' && names[seat === 'south' ? 'north' : 'south'] === 'You' ? 'unknown' : null;
	};
	return { south: bot('south'), north: bot('north') };
}
