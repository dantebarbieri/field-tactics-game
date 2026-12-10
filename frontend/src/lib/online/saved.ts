// The one room this device is in, so a reload or a relaunched app can rejoin the same seat.
// The token is the seat's secret: it lives only here and in the socket URL, never on screen.

import type { Role } from './protocol';

export interface SavedRoom {
	code: string;
	token: string;
	role: Role;
	name: string;
	/** A signed-in seat: `token` is empty and the socket signs in with the account instead. */
	account?: boolean;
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
