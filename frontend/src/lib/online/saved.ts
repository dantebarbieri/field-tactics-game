// The one room this device is in, so a reload or a relaunched app can rejoin the same seat.
// The token is the seat's secret: it lives only here and in the socket URL, never on screen.

import type { Variant } from '#lib/engine/types.ts';
import { isVariant } from '#lib/games.ts';
import type { Entered, Role } from './protocol';

export interface SavedRoom {
	code: string;
	token: string;
	role: Role;
	name: string;
	/** A signed-in seat: `token` is empty and the socket signs in with the account instead. */
	account?: boolean;
	/** The party link this seat came from. */
	party?: string;
	/** The game the party's room plays, in case it has to be made again. */
	game?: Variant;
	/** Still in the party's lobby: if the room closes, the player goes back through the link. */
	waiting?: boolean;
	/** This seat already came from going back, and has not connected since. */
	rejoined?: boolean;
}

const ROOM_KEY = 'field-tactics.online.room';
const NAME_KEY = 'field-tactics.online.name';

type Store = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

function store(): Store | null {
	try {
		return typeof localStorage === 'undefined' ? null : localStorage;
	} catch {
		return null;
	}
}

export function loadSaved(from: Store | null = store()): SavedRoom | null {
	try {
		const raw = from?.getItem(ROOM_KEY);
		if (!raw) return null;
		const data = JSON.parse(raw) as Partial<SavedRoom>;
		const roleOk = data.role === 'south' || data.role === 'north' || data.role === 'spectator';
		if (typeof data.code !== 'string' || typeof data.token !== 'string' || !roleOk) return null;
		const room: SavedRoom = { code: data.code, token: data.token, role: data.role!, name: typeof data.name === 'string' ? data.name : '' };
		if (data.account === true) room.account = true;
		if (typeof data.party === 'string') room.party = data.party;
		if (isVariant(data.game)) room.game = data.game;
		if (data.waiting === true) room.waiting = true;
		if (data.rejoined === true) room.rejoined = true;
		return room;
	} catch {
		return null;
	}
}

export function saveRoom(room: SavedRoom, to: Store | null = store()): void {
	try {
		to?.setItem(ROOM_KEY, JSON.stringify(room));
	} catch {
		// storage can be full or blocked; the game still works, it just cannot be resumed
	}
}

/** Keeps the place the server just gave this device. */
export function saveEntered(entered: Entered, role: Role, name: string, extra: Partial<SavedRoom> = {}, to: Store | null = store()): SavedRoom {
	const room: SavedRoom = { code: entered.code, token: entered.token ?? '', role, name, ...extra };
	if (!entered.token && role !== 'spectator') room.account = true;
	saveRoom(room, to);
	return room;
}

export function forgetRoom(from: Store | null = store()): void {
	try {
		from?.removeItem(ROOM_KEY);
	} catch {
		// ignore
	}
}

export function loadName(from: Store | null = store()): string {
	try {
		return from?.getItem(NAME_KEY) ?? '';
	} catch {
		return '';
	}
}

export function saveName(name: string, to: Store | null = store()): void {
	try {
		to?.setItem(NAME_KEY, name);
	} catch {
		// ignore
	}
}
