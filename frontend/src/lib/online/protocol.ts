// The online wire format and the small pure rules around it. docs/PROTOCOL.md is the
// description; the Rust server types are the source of truth.

import { resolve } from '$app/paths';
import type {
	AnyRuleSet,
	Difficulty,
	GameRecord,
	GameResult,
	MoveReport,
	PerPlayer,
	PieceKind,
	Player,
	PlayerView,
	Variant
} from '#lib/engine/types.ts';
import { API } from '#lib/paths.ts';

export type Role = Player | 'spectator';
export type RoomPhase = 'waiting' | 'setup' | 'play' | 'over';

export interface RoomSummary {
	code: string;
	phase: RoomPhase;
	/** Which game the room plays. Rooms from before variants were added read as Field Tactics. */
	variant?: Variant;
	/** Plain text from another person: never render it as HTML. */
	names: PerPlayer<string | null>;
	connected: PerPlayer<boolean>;
	spectators: number;
	rules: AnyRuleSet;
	timer_seconds: number | null;
	rematch: PerPlayer<boolean>;
	games: number;
	abandon: { player: Player; remaining_ms: number } | null;
	/** Present and true when the room was created with beginner hints (never rated). */
	hints?: boolean;
	/** Seats held by a server bot, with its difficulty. Absent when the room has none. */
	bots?: PerPlayer<Difficulty | null>;
}

export interface Deadline {
	player: Player;
	remaining_ms: number;
}

export type ServerFrame =
	| {
			type: 'welcome';
			role: Role;
			room: RoomSummary;
			view: PlayerView;
			deadline: Deadline | null;
			history?: MoveReport[];
			record?: GameRecord;
			local_ref?: string;
	  }
	| { type: 'room'; room: RoomSummary }
	| { type: 'view'; game: number; view: PlayerView; report: MoveReport | null; deadline: Deadline | null }
	| { type: 'game_over'; game: number; view: PlayerView; record: GameRecord; result: GameResult; local_ref?: string }
	| { type: 'error'; code: string; message: string }
	/** A deploy is holding writes for a moment. `action` is the refused frame, to send again. */
	| { type: 'paused'; retry_after_ms: number; action?: ClientFrame }
	| { type: 'pong' };

export type SetupFrame =
	| { type: 'setup'; action: 'place'; kind: PieceKind; row: number; col: number }
	| { type: 'setup'; action: 'remove'; row: number; col: number }
	| { type: 'setup'; action: 'clear' | 'random_fill' | 'ready' | 'unready' };

export type ClientFrame =
	| { type: 'ping' }
	/** A signed-in seat's first frame: proves who is connecting. */
	| { type: 'Hello'; token: string }
	| SetupFrame
	| { type: 'move'; from: { row: number; col: number }; to: { row: number; col: number } }
	| { type: 'resign' }
	| { type: 'rematch'; vote?: boolean };

export interface ServerLimits {
	room_code_len: number;
	max_name_chars: number;
	ping_interval_secs: number;
	abandon_secs: number;
}

export interface ServerMeta {
	name: string;
	version: string;
	online: boolean;
	/** Games this server hosts. Older servers omit it and host Field Tactics only. */
	variants?: Variant[];
	timer_options: number[];
	limits: ServerLimits;
	/** Present when this server signs players in: where the shared accounts live. */
	accounts?: { public_url: string };
}

export interface Entered {
	code: string;
	/** A seat's secret. Absent for a signed-in player, who proves who they are on the socket instead. */
	token?: string;
	seat?: Player;
	room: RoomSummary;
}

/** A room the signed-in player holds a seat in (`GET /api/me/rooms`). */
export interface MyRoom {
	seat: Player;
	room: RoomSummary;
}

/** The server's room-code alphabet: no I, L, O, 0 or 1. */
export const CODE_ALPHABET = 'ABCDEFGHJKMNPQRSTUVWXYZ23456789';
export const CODE_LENGTH = 5;

/** A room code typed by a person, or null when it cannot be one. */
export function normalizeCode(input: string): string | null {
	const code = input.trim().toUpperCase();
	if (code.length !== CODE_LENGTH) return null;
	for (const ch of code) if (!CODE_ALPHABET.includes(ch)) return null;
	return code;
}

/** A code from whatever was pasted: the bare code, or an invitation link that carries one. */
export function parseInvite(input: string): string | null {
	const text = input.trim();
	if (!text) return null;
	const direct = normalizeCode(text);
	if (direct) return direct;
	try {
		const url = new URL(text, 'https://invite.invalid');
		const fromQuery = url.searchParams.get('code');
		return fromQuery ? normalizeCode(fromQuery) : null;
	} catch {
		return null;
	}
}

export function inviteLink(origin: string, code: string): string {
	return `${origin}${resolve(`/online?code=${encodeURIComponent(code)}`)}`;
}

export function socketUrl(location: { protocol: string; host: string }, code: string, token: string): string {
	const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
	const base = `${scheme}://${location.host}${API}/rooms/${encodeURIComponent(code)}/ws`;
	// A signed-in seat has no room token; it sends a Hello frame instead.
	return token ? `${base}?token=${encodeURIComponent(token)}` : base;
}

export const BACKOFF_FIRST_MS = 1000;
export const BACKOFF_MAX_MS = 15000;

/** Reconnect delay for the nth failed attempt (0-based): 1, 2, 4 ... 15 seconds, lightly jittered. */
export function backoffMs(attempt: number, random: () => number = Math.random): number {
	const base = Math.min(BACKOFF_MAX_MS, BACKOFF_FIRST_MS * 2 ** Math.max(0, attempt));
	return Math.min(BACKOFF_MAX_MS, Math.round(base * (0.8 + 0.4 * random())));
}

export type CloseAction =
	| { retry: true; minDelayMs: number }
	| { retry: false; forget: boolean; reason: 'invalid' | 'gone' | 'replaced' | 'refused' | 'sign_in'; message: string };

/** What to do when the socket closes with `code`. */
export function closePolicy(code: number): CloseAction {
	switch (code) {
		case 4401:
			return {
				retry: false,
				forget: true,
				reason: 'invalid',
				message: 'This seat is no longer yours. The link or saved game is out of date.'
			};
		case 4404:
			return { retry: false, forget: true, reason: 'gone', message: 'This room has closed.' };
		case 4409:
			return { retry: false, forget: false, reason: 'replaced', message: 'This game was opened in another tab or window.' };
		case 1003:
		case 1008:
		case 1009:
		case 4400:
			return { retry: false, forget: false, reason: 'refused', message: 'The server stopped the connection.' };
		case 4410:
			return { retry: false, forget: true, reason: 'gone', message: "This game couldn't be restored after a server update." };
		case 1012:
			// The server is restarting for an update and keeps the game; give it a moment.
			return { retry: true, minDelayMs: 3000 };
		case 4503:
			return { retry: true, minDelayMs: 5000 };
		default:
			return { retry: true, minDelayMs: 0 };
	}
}

/** An account's seat that this page cannot sign in to now. The account still holds it. */
export function awaitingSignIn(signedOut: boolean): Extract<CloseAction, { retry: false }> {
	return {
		retry: false,
		forget: false,
		reason: 'sign_in',
		message: signedOut
			? 'You are signed out. Sign in to get back to your seat; it is kept for your account.'
			: 'Your account could not be confirmed. Your seat is kept for it. Sign in, then rejoin.'
	};
}

export const REASONS: Record<string, string> = {
	not_a_player: 'Spectators can watch but not play.',
	sign_in_required: 'Your sign-in could not be confirmed. Sign in again, or sign out to play by name.',
	signed_out: 'You are signed out. Sign in again, or enter a name to play without an account.',
	accounts_unavailable: 'Sign-in is briefly unavailable. Try again in a moment.',
	match_starting: 'The game is starting. Try again in a moment.',
	rate_limited: 'Slow down a little.',
	server_updating: 'The server is updating. The game will be back in about a minute.',
	updating: 'Updating… try again in a moment.',
	paused: 'Updating…',
	storage_failed: 'The server could not save that, so it was not played. Try again.',
	game_unrecoverable: "This game couldn't be restored after a server update.",
	bad_message: 'The server could not understand that.',
	too_large: 'That message was too large.',
	room_expired: 'This room has closed.',
	server_full: 'The server is full right now. Try again in a moment.',
	room_not_found: 'There is no room with that code.',
	room_full: 'Both seats in that room are taken.',
	spectators_full: 'That room has as many spectators as it allows.',
	bad_party: 'That party link is not valid.',
	bad_name: 'That name cannot be used.',
	bad_timer: 'That turn timer is not offered.',
	bad_rules: 'Those rules are not allowed.',
	bad_seat: 'That seat is not available.'
};

/** "1:05" for a countdown. */
export function formatClock(ms: number): string {
	const total = Math.max(0, Math.ceil(ms / 1000));
	const minutes = Math.floor(total / 60);
	const seconds = total % 60;
	return `${minutes}:${seconds.toString().padStart(2, '0')}`;
}

export function timerLabel(seconds: number | null): string {
	if (seconds === null) return 'No timer';
	if (seconds % 60 === 0) {
		const minutes = seconds / 60;
		return `${minutes} min per turn`;
	}
	return `${seconds} s per turn`;
}
