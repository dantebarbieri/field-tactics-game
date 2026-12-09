// Wording and arithmetic the room page needs, kept apart from the markup so it can be tested.

import type { Player } from '#lib/engine/types.ts';
import type { RoomSummary } from './protocol';

export interface RematchOffer {
	label: string;
	note: string | null;
	/** What pressing the button votes for. */
	vote: boolean;
}

/** A rematch needs both players to ask for it; either can take the request back. */
export function rematchOffer(room: RoomSummary | null, me: Player, names: Record<Player, string>): RematchOffer {
	const them: Player = me === 'south' ? 'north' : 'south';
	const mine = room?.rematch[me] ?? false;
	const theirs = room?.rematch[them] ?? false;
	if (mine) return { label: 'Cancel rematch request', note: `Waiting for ${names[them]} to accept.`, vote: false };
	if (theirs) return { label: 'Accept rematch', note: `${names[them]} wants a rematch.`, vote: true };
	return { label: 'Rematch', note: null, vote: true };
}

export type SeatPresence = 'empty' | 'offline' | 'here';

export function presence(room: RoomSummary | null, player: Player): SeatPresence {
	if (!room || room.names[player] === null) return 'empty';
	return room.connected[player] ? 'here' : 'offline';
}

/** Milliseconds left on a countdown that ends at `endsAt`, never negative. */
export function remaining(endsAt: number, now: number): number {
	return Math.max(0, endsAt - now);
}

/** "30 s" or "2 min", short enough for a button. */
export function shortTimer(seconds: number): string {
	return seconds % 60 === 0 ? `${seconds / 60} min` : `${seconds} s`;
}
