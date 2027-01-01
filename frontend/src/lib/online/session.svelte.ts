// A game on a server: one WebSocket, kept honest.
//
// The server owns the truth and sends each connection only what that seat may know, so this
// class never works out a result itself. Its job is to show the latest view, send the
// player's actions, and be clear about when it cannot vouch for the board. While the socket
// is down `live` is false, nothing is queued or retried for the player, and the screen says
// the position may be out of date; the next `welcome` replaces everything with fresh state.
// The one exception is a deploy's brief pause (a `paused` frame): the server refused the action
// without playing it, so it is held and sent again in order once the pause should be over.

import { NO_BOTS, type BotSeats } from '#lib/bots.ts';
import type { GameRecord, Move, MoveReport, PieceKind, Player, PlayerView, Pos } from '#lib/engine/types.ts';
import { REASONS } from '#lib/play/reasons.ts';
import { planRearrange } from '#lib/play/setup.ts';
import type { PlaySession, SessionNames, StampEvent, StampNotes } from '#lib/play/types.ts';
import { isSignedOut } from './accounts';
import {
	REASONS as ONLINE_REASONS,
	awaitingSignIn,
	backoffMs,
	closePolicy,
	socketUrl,
	type ClientFrame,
	type CloseAction,
	type Role,
	type RoomSummary,
	type ServerFrame
} from './protocol';

export type Connection = 'connecting' | 'live' | 'reconnecting' | 'closed';

/** The part of a WebSocket this class uses, so tests can stand in for the network. */
export interface SocketLike {
	readyState: number;
	onopen: ((event: unknown) => void) | null;
	onmessage: ((event: { data: unknown }) => void) | null;
	onclose: ((event: { code: number }) => void) | null;
	onerror: ((event: unknown) => void) | null;
	send(data: string): void;
	close(code?: number, reason?: string): void;
}

const OPEN = 1;
const PROBE_MS = 5000;
const SIGN_IN_RETRIES = 3;

export interface OnlineOptions {
	code: string;
	token: string;
	/** What this device was given when it created or joined the room. The server confirms it. */
	role: Role;
	createSocket?: (url: string) => SocketLike;
	location?: { protocol: string; host: string };
	/** Milliseconds from a steady clock; clock countdowns are measured against it. */
	now?: () => number;
	random?: () => number;
	pingMs?: number;
	/** The server says this seat or room no longer exists, so a saved copy of it is useless. */
	onForget?: (reason: 'gone' | 'invalid') => void;
	/**
	 * Try harder on the way back from a locked phone: again when the account is not ready in time to
	 * sign in, and again when a connection attempt hangs.
	 */
	persistent?: boolean;
	/**
	 * A signed-in seat (no room token): a fresh game access token, sent as the socket's first
	 * frame on every connection.
	 */
	signIn?: () => Promise<string>;
}

export interface Clock {
	player: Player;
	/** In the units of `now()`. */
	endsAt: number;
}

export class OnlineSession implements PlaySession {
	readonly kind = 'online' as const;
	readonly difficulty = null;
	readonly thinking = false;
	readonly curtain = null;
	readonly code: string;

	viewer = $state<Player | null>(null);
	role = $state<Role>('spectator');
	view = $state.raw<PlayerView>(undefined as unknown as PlayerView);
	/** False until the first `welcome`: there is nothing to show before it. */
	hasView = $state(false);
	room = $state.raw<RoomSummary | null>(null);
	connection = $state<Connection>('connecting');
	/** Failed attempts since the last good connection. */
	attempts = $state(0);
	notice = $state<string | null>(null);
	record = $state.raw<GameRecord | null>(null);
	/** The current game's public move reports: seeded by welcome, one more with each move. */
	history = $state.raw<MoveReport[]>([]);
	/** The server's id for the finished game's replay, once it has one. */
	localRef = $state<string | null>(null);
	game = $state(0);
	closed = $state.raw<Extract<CloseAction, { retry: false }> | null>(null);
	/** Whose turn is being timed, and when it runs out. */
	clock = $state.raw<Clock | null>(null);
	/** A disconnected seat, and when its game is forfeited. */
	abandon = $state.raw<Clock | null>(null);
	/** The server is paused for an update: clocks are stopped and actions wait to be resent. */
	paused = $state(false);

	private marks = $state<Record<number, PieceKind>>({});
	/** Stamp changes for this game. Private: kept on this device and never put on the socket. */
	private notes: StampEvent[] = [];
	private readonly token: string;
	private readonly createSocket: (url: string) => SocketLike;
	private readonly where: { protocol: string; host: string };
	private readonly now: () => number;
	private readonly random: () => number;
	private readonly pingMs: number;
	private readonly onForget: ((reason: 'gone' | 'invalid') => void) | null;
	private readonly persistent: boolean;
	private signInFailures = 0;
	private helloSent = false;
	/** The last attempt to sign in found nobody signed in. */
	private signedOut = false;
	/** The server said this seat is not this account's (or token's). */
	private seatRefused = false;
	/** This account got as far as the server before, so failing to sign in again is an outage. */
	private accountSeen = false;
	private readonly signIn: (() => Promise<string>) | null;
	get historyRef(): string | null {
		return this.signIn && this.viewer ? this.localRef : null;
	}
	private socket: SocketLike | null = null;
	private retryTimer: ReturnType<typeof setTimeout> | null = null;
	private pingTimer: ReturnType<typeof setInterval> | null = null;
	private probeTimer: ReturnType<typeof setTimeout> | null = null;
	private resendTimer: ReturnType<typeof setTimeout> | null = null;
	/** Actions the server refused while paused, oldest first. */
	private held: ClientFrame[] = [];
	private lastSeen = 0;
	private disposed = false;

	constructor(options: OnlineOptions) {
		this.code = options.code;
		this.token = options.token;
		this.role = options.role;
		this.viewer = options.role === 'spectator' ? null : options.role;
		this.createSocket = options.createSocket ?? ((url) => new WebSocket(url) as unknown as SocketLike);
		this.where = options.location ?? globalThis.location;
		this.now = options.now ?? (() => performance.now());
		this.random = options.random ?? Math.random;
		this.pingMs = options.pingMs ?? 20_000;
		this.onForget = options.onForget ?? null;
		this.persistent = options.persistent ?? false;
		this.signIn = options.token ? null : (options.signIn ?? null);
		this.open();
	}

	get live(): boolean {
		return this.connection === 'live';
	}

	get spectating(): boolean {
		return this.viewer === null;
	}

	get names(): SessionNames {
		const names = this.room?.names;
		return { south: names?.south ?? 'Opponent', north: names?.north ?? 'Opponent' };
	}

	get bots(): BotSeats {
		return this.room?.bots ?? NO_BOTS;
	}

	/** True once both seats are filled. */
	get opponentJoined(): boolean {
		const names = this.room?.names;
		return !!names && names.south !== null && names.north !== null;
	}

	// ---- connection ----

	private open(): void {
		if (this.disposed) return;
		const socket = this.createSocket(socketUrl(this.where, this.code, this.token));
		this.socket = socket;
		this.helloSent = false;
		this.signedOut = false;
		this.seatRefused = false;
		socket.onopen = () => {
			if (socket !== this.socket) return;
			this.lastSeen = this.now();
			this.pingTimer = setInterval(() => this.heartbeat(socket), this.pingMs);
			if (this.signIn) this.hello(socket, this.signIn);
		};
		socket.onmessage = (event) => {
			if (socket !== this.socket) return;
			this.lastSeen = this.now();
			this.receive(event.data);
		};
		socket.onclose = (event) => {
			if (socket !== this.socket) return;
			this.lost(event.code);
		};
		socket.onerror = () => {
			// a close always follows; it decides what to do
		};
	}

	/** Proves who is connecting before the server sends anything; it closes with 4401 if this fails. */
	private hello(socket: SocketLike, signIn: () => Promise<string>): void {
		signIn().then(
			(token) => {
				if (socket === this.socket && socket.readyState === OPEN) {
					this.helloSent = true;
					socket.send(JSON.stringify({ type: 'Hello', token } satisfies ClientFrame));
				}
			},
			(error) => {
				if (socket !== this.socket) return;
				this.signedOut = isSignedOut(error);
				this.detach(socket);
				try {
					socket.close(1000, 'not signed in');
				} catch {
					// already gone
				}
				this.lost(4401);
			}
		);
	}

	private heartbeat(socket: SocketLike): void {
		if (socket !== this.socket) return;
		if (this.now() - this.lastSeen > this.pingMs * 2.5) {
			this.drop();
			return;
		}
		this.ping();
	}

	private ping(): void {
		if (this.socket?.readyState === OPEN) this.socket.send(JSON.stringify({ type: 'ping' } satisfies ClientFrame));
	}

	/** Gives up on a socket that has gone quiet and reconnects, rather than trusting it. */
	private drop(): void {
		const socket = this.socket;
		if (!socket) return;
		this.detach(socket);
		try {
			socket.close();
		} catch {
			// already gone
		}
		this.lost(1006);
	}

	private detach(socket: SocketLike): void {
		socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
		this.socket = null;
		this.clearTimers();
	}

	private clearTimers(): void {
		if (this.pingTimer) clearInterval(this.pingTimer);
		if (this.probeTimer) clearTimeout(this.probeTimer);
		if (this.retryTimer) clearTimeout(this.retryTimer);
		if (this.resendTimer) clearTimeout(this.resendTimer);
		this.pingTimer = this.probeTimer = this.retryTimer = this.resendTimer = null;
	}

	private lost(code: number): void {
		if (this.disposed) return;
		this.clearTimers();
		this.socket = null;
		// Nothing is held for a connection that is gone; the next welcome is the truth.
		this.held = [];
		this.paused = false;
		// Refused before it could sign in: the account may only be slow to wake up.
		const unready =
			code === 4401 &&
			this.signIn !== null &&
			!this.helloSent &&
			!this.signedOut &&
			(this.accountSeen || (this.persistent && this.signInFailures < SIGN_IN_RETRIES));
		if (unready) this.signInFailures += 1;
		// Being signed out does not cost an account its seat; only the server's word on the seat does.
		const kept = code === 4401 && !unready && this.signIn !== null && !this.seatRefused;
		const action = kept ? awaitingSignIn(this.signedOut || this.helloSent) : closePolicy(unready ? 1006 : code);
		if (!action.retry) {
			this.connection = 'closed';
			this.closed =
				this.signIn && action.reason === 'invalid'
					? { ...action, message: 'This account has no seat here. Sign in with the account that does, and rejoin from the lobby.' }
					: action;
			this.clock = null;
			if (action.forget) this.onForget?.(action.reason === 'gone' ? 'gone' : 'invalid');
			return;
		}
		this.connection = this.hasView ? 'reconnecting' : 'connecting';
		const delay = Math.max(backoffMs(this.attempts, this.random), action.minDelayMs);
		this.attempts += 1;
		this.retryTimer = setTimeout(() => {
			this.retryTimer = null;
			this.open();
		}, delay);
	}

	/**
	 * The browser reports that it has no network. Whatever the socket still claims, stop treating the
	 * board as live: drop it and reconnect (the back-off retries fail until the network is back).
	 */
	offline(): void {
		if (this.disposed || this.connection !== 'live') return;
		this.drop();
	}

	/**
	 * The tab came back to the foreground or the network returned: reconnect at once instead of
	 * waiting out a back-off, or check that a connection that looks fine still answers.
	 */
	nudge(): void {
		if (this.disposed || this.connection === 'closed') return;
		if (this.retryTimer) {
			clearTimeout(this.retryTimer);
			this.retryTimer = null;
			this.open();
			return;
		}
		const socket = this.socket;
		if (!socket || this.probeTimer) return;
		if (this.connection !== 'live') {
			if (!this.persistent) return;
			this.probeTimer = setTimeout(() => {
				this.probeTimer = null;
				if (socket === this.socket && this.connection !== 'live') this.drop();
			}, PROBE_MS);
			return;
		}
		const before = this.lastSeen;
		this.ping();
		this.probeTimer = setTimeout(() => {
			this.probeTimer = null;
			if (socket === this.socket && this.lastSeen === before) this.drop();
		}, PROBE_MS);
	}

	// ---- incoming ----

	private receive(data: unknown): void {
		if (typeof data !== 'string') return;
		let frame: ServerFrame;
		try {
			frame = JSON.parse(data) as ServerFrame;
		} catch {
			return;
		}
		switch (frame.type) {
			case 'welcome':
				this.role = frame.role;
				this.viewer = frame.role === 'spectator' ? null : frame.role;
				this.room = frame.room;
				this.adopt(frame.room.games);
				this.view = frame.view;
				this.history = frame.history ?? [];
				this.hasView = true;
				this.record = frame.record ?? null;
				this.localRef = frame.local_ref ?? null;
				this.setClocks(frame.deadline, frame.room.abandon);
				this.prune();
				this.connection = 'live';
				this.attempts = 0;
				this.signInFailures = 0;
				this.accountSeen = this.signIn !== null;
				this.closed = null;
				this.notice = null;
				this.unpause();
				break;
			case 'view':
				if (frame.game < this.game) break;
				this.unpause();
				this.adopt(frame.game);
				this.view = frame.view;
				this.track(frame.view);
				this.setClocks(frame.deadline, this.room?.abandon ?? null);
				this.prune();
				break;
			case 'game_over':
				if (frame.game < this.game) break;
				this.adopt(frame.game);
				this.view = frame.view;
				this.track(frame.view);
				this.record = frame.record;
				this.localRef = frame.local_ref ?? null;
				this.clock = null;
				this.prune();
				break;
			case 'room':
				this.room = frame.room;
				if (!this.paused) this.setClocks(undefined, frame.room.abandon);
				break;
			case 'paused':
				this.paused = true;
				this.notice = ONLINE_REASONS.paused;
				this.clock = null;
				this.abandon = null;
				if (frame.action) this.held.push(frame.action);
				this.scheduleResend(frame.retry_after_ms);
				break;
			case 'error':
				if (frame.code === 'accounts_unavailable') {
					// The server could not check the sign-in. It closes the socket, and this tries again.
					this.accountSeen = true;
					break;
				}
				if (frame.code === 'bad_token') this.seatRefused = true;
				this.notice = REASONS[frame.code] ?? ONLINE_REASONS[frame.code] ?? frame.message;
				break;
			case 'pong':
				break;
		}
	}

	/** Sends the held actions again once the server should be accepting them. */
	private scheduleResend(ms: number): void {
		if (this.resendTimer) clearTimeout(this.resendTimer);
		this.resendTimer = setTimeout(
			() => {
				this.resendTimer = null;
				this.resend();
			},
			Math.max(0, ms)
		);
	}

	private resend(): void {
		const socket = this.socket;
		if (!socket || socket.readyState !== OPEN) return;
		const frames = this.held;
		this.held = [];
		// Still paused? Each comes back in another `paused` frame and is held again.
		for (const frame of frames) socket.send(JSON.stringify(frame));
	}

	/** Fresh state means the pause is over: send whatever was held, in order. */
	private unpause(): void {
		if (!this.paused) return;
		this.paused = false;
		if (this.notice === ONLINE_REASONS.paused) this.notice = null;
		if (this.resendTimer) clearTimeout(this.resendTimer);
		this.resendTimer = null;
		this.resend();
	}

	/** A new game in the same room starts afresh: stamps and the old record no longer apply. */
	private adopt(game: number): void {
		if (game === this.game) return;
		this.game = game;
		this.marks = {};
		this.notes = [];
		this.history = [];
		this.record = null;
		this.localRef = null;
	}

	private setClocks(
		deadline: { player: Player; remaining_ms: number } | null | undefined,
		abandon: { player: Player; remaining_ms: number } | null
	): void {
		const at = this.now();
		if (deadline !== undefined) this.clock = deadline ? { player: deadline.player, endsAt: at + deadline.remaining_ms } : null;
		this.abandon = abandon ? { player: abandon.player, endsAt: at + abandon.remaining_ms } : null;
	}

	/** A stamp belongs to a piece that is still on the board and still hidden. */
	private prune(): void {
		const seat = this.viewer;
		if (!seat || !this.view) return;
		const live = new Set(this.view.pieces.filter((piece) => piece.owner !== seat && piece.kind === null).map((piece) => piece.id));
		for (const id of Object.keys(this.marks)) {
			if (!live.has(Number(id))) delete this.marks[Number(id)];
		}
	}

	// ---- outgoing: an action is sent now or refused now; only a server pause holds it ----

	private refusal(): string | null {
		if (this.viewer === null) return ONLINE_REASONS.not_a_player;
		const socket = this.socket;
		if (this.connection === 'closed') return 'This game is no longer connected.';
		if (this.connection !== 'live' || !socket || socket.readyState !== OPEN) {
			return 'You are offline, so that was not sent. Try again once the game reconnects.';
		}
		return null;
	}

	private act(frame: ClientFrame): boolean {
		const refusal = this.refusal();
		this.notice = refusal;
		if (refusal) return false;
		if (this.paused) {
			this.held.push(frame);
			this.notice = ONLINE_REASONS.paused;
			return true;
		}
		this.socket!.send(JSON.stringify(frame));
		return true;
	}

	private cell(pos: Pos) {
		return { row: pos.row, col: pos.col };
	}

	place(kind: PieceKind, pos: Pos): boolean {
		return this.act({ type: 'setup', action: 'place', kind, ...this.cell(pos) });
	}

	remove(pos: Pos): boolean {
		return this.act({ type: 'setup', action: 'remove', ...this.cell(pos) });
	}

	moveSetup(from: Pos, to: Pos): boolean {
		const refusal = this.refusal();
		if (refusal) {
			this.notice = refusal;
			return false;
		}
		const seat = this.viewer!;
		const mine = this.view?.setup?.yours;
		if (!mine) {
			this.notice = REASONS.wrong_phase;
			return false;
		}
		const plan = planRearrange(seat, mine.placements, mine.no_immovables, from, to);
		if (!plan.ok) {
			this.notice = plan.reason;
			return false;
		}
		for (const step of plan.steps) {
			const sent =
				step.op === 'remove'
					? this.act({ type: 'setup', action: 'remove', ...this.cell(step.pos) })
					: this.act({ type: 'setup', action: 'place', kind: step.kind, ...this.cell(step.pos) });
			if (!sent) return false;
		}
		return true;
	}

	clear(): boolean {
		return this.act({ type: 'setup', action: 'clear' });
	}

	randomFill(): boolean {
		return this.act({ type: 'setup', action: 'random_fill' });
	}

	chance(): boolean {
		return this.act({ type: 'setup', action: 'clear' }) && this.act({ type: 'setup', action: 'random_fill' });
	}

	async ready(): Promise<boolean> {
		const pool = this.view?.setup?.yours?.pool ?? [];
		if (pool.some((entry) => entry.remaining > 0) && !this.randomFill()) return false;
		return this.act({ type: 'setup', action: 'ready' });
	}

	unready(): boolean {
		return this.act({ type: 'setup', action: 'unready' });
	}

	async move(move: Move): Promise<boolean> {
		return this.act({ type: 'move', from: this.cell(move.from), to: this.cell(move.to) });
	}

	async resign(): Promise<boolean> {
		return this.act({ type: 'resign' });
	}

	/** Votes for another game against the same opponent, or withdraws the vote. */
	rematch(vote = true): boolean {
		return this.act({ type: 'rematch', vote });
	}

	dismissCurtain(): void {}

	stamps(): Record<number, PieceKind> {
		return this.viewer ? this.marks : {};
	}

	stamp(pieceId: number, kind: PieceKind | null): void {
		const seat = this.viewer;
		if (!seat || !this.view) return;
		const target = this.view.pieces.find((piece) => piece.id === pieceId);
		if (!target || target.owner === seat || target.kind !== null) return;
		if ((this.marks[pieceId] ?? null) === kind) return;
		if (kind) this.marks[pieceId] = kind;
		else delete this.marks[pieceId];
		this.notes.push({ ply: this.view.ply, id: pieceId, kind });
	}

	stampNotes(): StampNotes {
		return this.viewer && this.notes.length ? { [this.viewer]: [...this.notes] } : {};
	}

	get hints(): boolean {
		return this.room?.hints ?? false;
	}

	/** One more report per move. A gap (a frame missed while it was out of order) waits for the next welcome. */
	private track(view: PlayerView): void {
		if (view.phase === 'setup') {
			if (this.history.length) this.history = [];
		} else if (view.last_move && view.ply === this.history.length + 1) {
			this.history = [...this.history, view.last_move];
		}
	}

	dispose(): void {
		this.disposed = true;
		this.clearTimers();
		const socket = this.socket;
		this.socket = null;
		if (socket) {
			socket.onopen = socket.onmessage = socket.onclose = socket.onerror = null;
			try {
				socket.close(1000, 'leaving');
			} catch {
				// already gone
			}
		}
	}
}
