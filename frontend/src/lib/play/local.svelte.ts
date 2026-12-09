// A game that runs on this page: against a computer opponent in a worker, or pass-and-play.
// The rules core owns the truth; this class only decides whose view to show and when.

import { EngineError, loadEngine } from '$lib/engine/wasm';
import { LocalGame } from '$lib/engine/game';
import { EngineWorker } from '$lib/engine/worker-client';
import { opponent } from '$lib/engine/types';
import type { Difficulty, GameRecord, Move, PieceKind, Player, PlayerView, Pos, RuleSet } from '$lib/engine/types';
import { planRearrange, undoSteps, type SetupStep } from './setup';
import type { PlaySession, SessionKind, SessionNames } from './types';

/** The computer waits at least this long, so its reply is readable rather than instant. */
const MIN_THINK_MS = 700;

const REASONS: Record<string, string> = {
	wrong_phase: 'That is not possible right now.',
	not_your_turn: 'It is not your turn.',
	already_ready: 'You are already ready.',
	outside_your_half: 'Pieces start on your own half of the board.',
	cell_occupied: 'That cell is already taken.',
	pool_empty: 'You have no more of that piece to place.',
	immovable_on_bridge_front: 'Mines and the Regiment cannot start on the cells in front of a bridge.',
	needs_mobile_piece: 'Keep enough room for the pieces that can move.',
	setup_incomplete: 'Place every piece first.',
	no_piece_there: 'There is no piece there.',
	not_your_piece: 'That is not your piece.',
	illegal_move: 'That move is not allowed.'
};

export function reasonFor(error: unknown): string {
	if (error instanceof EngineError) return REASONS[error.code] ?? error.message;
	return error instanceof Error ? error.message : String(error);
}

const sleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));
const randomSeed = () => crypto.getRandomValues(new Uint32Array(1))[0];

export interface LocalOptions {
	kind: Extract<SessionKind, 'bot' | 'hotseat'>;
	rules?: Partial<RuleSet>;
	/** The computer's strength; ignored for pass-and-play. */
	difficulty?: Difficulty;
	/** Which seat the person at the screen takes against the computer. */
	humanSeat?: Player;
	names?: Partial<SessionNames>;
	seed?: number;
}

export class LocalSession implements PlaySession {
	readonly kind: Extract<SessionKind, 'bot' | 'hotseat'>;
	readonly names: SessionNames;
	readonly difficulty: Difficulty | null;

	viewer = $state<Player | null>(null);
	view = $state.raw<PlayerView>(undefined as unknown as PlayerView);
	notice = $state<string | null>(null);
	thinking = $state(false);
	curtain = $state<Player | null>(null);
	record = $state.raw<GameRecord | null>(null);

	private readonly game: LocalGame;
	private readonly worker: EngineWorker | null;
	private readonly botSeat: Player | null;
	private readonly marks = $state<Record<Player, Record<number, PieceKind>>>({ south: {}, north: {} });
	private disposed = false;
	private botRunning = false;

	private constructor(
		options: LocalOptions,
		game: LocalGame,
		worker: EngineWorker | null,
		botSeat: Player | null
	) {
		this.kind = options.kind;
		this.game = game;
		this.worker = worker;
		this.botSeat = botSeat;
		this.difficulty = botSeat ? (options.difficulty ?? 'commander') : null;
		const human = options.humanSeat ?? 'south';
		this.viewer = botSeat ? human : 'south';
		this.names = {
			south: options.names?.south ?? (botSeat ? (botSeat === 'south' ? 'Computer' : 'You') : 'Player 1'),
			north: options.names?.north ?? (botSeat ? (botSeat === 'north' ? 'Computer' : 'You') : 'Player 2')
		};
	}

	static async create(options: LocalOptions): Promise<LocalSession> {
		await loadEngine();
		const seed = options.seed ?? randomSeed();
		const game = LocalGame.create(options.rules ?? {}, seed);
		let worker: EngineWorker | null = null;
		let botSeat: Player | null = null;
		try {
			if (options.kind === 'bot') {
				botSeat = opponent(options.humanSeat ?? 'south');
				worker = new EngineWorker();
				await worker.addBot(options.difficulty ?? 'commander', botSeat, randomSeed());
				game.randomFill(botSeat);
				game.ready(botSeat);
			}
		} catch (error) {
			worker?.terminate();
			game.free();
			throw error;
		}
		const session = new LocalSession(options, game, worker, botSeat);
		session.refresh();
		return session;
	}

	private refresh(): void {
		const seat = this.curtain ? null : this.viewer;
		const view = this.game.view(seat ?? 'spectator');
		this.view = view;
		if (view.phase === 'over' && !this.record) this.record = this.game.record();
		if (view.viewer) this.prune(view.viewer, view);
	}

	/** A stamp belongs to a piece that is still on the board and still hidden. */
	private prune(seat: Player, view: PlayerView): void {
		const stamps = this.marks[seat];
		const live = new Set(view.pieces.filter((piece) => piece.owner !== seat && piece.kind === null).map((piece) => piece.id));
		for (const id of Object.keys(stamps)) {
			if (!live.has(Number(id))) delete stamps[Number(id)];
		}
	}

	private seat(): Player | null {
		if (this.curtain || this.viewer === null) return null;
		return this.viewer;
	}

	private attempt(action: (me: Player) => void): boolean {
		const me = this.seat();
		if (!me) return false;
		try {
			action(me);
			this.notice = null;
			return true;
		} catch (error) {
			this.notice = reasonFor(error);
			return false;
		} finally {
			this.refresh();
		}
	}

	place(kind: PieceKind, pos: Pos): boolean {
		return this.attempt((me) => this.game.place(me, kind, pos));
	}

	remove(pos: Pos): boolean {
		return this.attempt((me) => this.game.remove(me, pos));
	}

	moveSetup(from: Pos, to: Pos): boolean {
		return this.attempt((me) => {
			const mine = this.game.view(me).setup?.yours;
			if (!mine) throw new EngineError('wrong_phase', REASONS.wrong_phase);
			const plan = planRearrange(me, mine.placements, mine.no_immovables, from, to);
			if (!plan.ok) throw new Error(plan.reason);
			const applied: SetupStep[] = [];
			try {
				for (const step of plan.steps) {
					if (step.op === 'remove') this.game.remove(me, step.pos);
					else this.game.place(me, step.kind, step.pos);
					applied.push(step);
				}
			} catch (error) {
				for (const step of undoSteps(mine.placements, applied)) {
					if (step.op === 'remove') this.game.remove(me, step.pos);
					else this.game.place(me, step.kind, step.pos);
				}
				throw error;
			}
		});
	}

	clear(): boolean {
		return this.attempt((me) => this.game.clear(me));
	}

	randomFill(): boolean {
		return this.attempt((me) => {
			const pool = this.game.view(me).setup?.yours?.pool ?? [];
			if (pool.some((entry) => entry.remaining > 0)) this.game.randomFill(me);
		});
	}

	chance(): boolean {
		return this.attempt((me) => {
			this.game.clear(me);
			this.game.randomFill(me);
		});
	}

	async ready(): Promise<boolean> {
		const ok = this.attempt((me) => {
			const pool = this.game.view(me).setup?.yours?.pool ?? [];
			if (pool.some((entry) => entry.remaining > 0)) this.game.randomFill(me);
			this.game.ready(me);
		});
		if (ok) this.afterAction();
		return ok;
	}

	unready(): boolean {
		return this.attempt((me) => this.game.unready(me));
	}

	async move(move: Move): Promise<boolean> {
		const ok = this.attempt((me) => void this.game.play(me, move));
		if (ok) this.afterAction();
		return ok;
	}

	async resign(): Promise<boolean> {
		const ok = this.attempt((me) => this.game.resign(me));
		if (ok) this.afterAction();
		return ok;
	}

	dismissCurtain(): void {
		if (!this.curtain) return;
		this.viewer = this.curtain;
		this.curtain = null;
		this.notice = null;
		this.refresh();
	}

	stamps(): Record<number, PieceKind> {
		const seat = this.seat();
		return seat ? this.marks[seat] : {};
	}

	stamp(pieceId: number, kind: PieceKind | null): void {
		const seat = this.seat();
		if (!seat) return;
		const target = this.view.pieces.find((piece) => piece.id === pieceId);
		if (!target || target.owner === seat || target.kind !== null) return;
		if (kind) this.marks[seat][pieceId] = kind;
		else delete this.marks[seat][pieceId];
	}

	/** After a setup step or a move: hand the device over, or let the computer reply. */
	private afterAction(): void {
		const pub = this.game.view('spectator');
		if (this.kind === 'hotseat') {
			const me = this.viewer;
			if (me && pub.phase === 'setup' && pub.setup) {
				const other = opponent(me);
				if (pub.setup.ready[me] && !pub.setup.ready[other]) this.curtain = other;
			} else if (me && pub.phase === 'play' && pub.turn && pub.turn !== me) {
				this.curtain = pub.turn;
			}
		} else if (pub.phase === 'play' && pub.turn === this.botSeat) {
			void this.botTurn();
		}
		this.refresh();
	}

	private async botTurn(): Promise<void> {
		const bot = this.botSeat;
		if (!bot || !this.worker || this.botRunning) return;
		this.botRunning = true;
		this.thinking = true;
		try {
			const started = performance.now();
			const move = await this.worker.chooseMove(bot, this.game.view(bot));
			const remaining = MIN_THINK_MS - (performance.now() - started);
			if (remaining > 0) await sleep(remaining);
			if (this.disposed) return;
			const pub = this.game.view('spectator');
			if (move && pub.phase === 'play' && pub.turn === bot) {
				this.game.play(bot, move);
				this.refresh();
			}
		} catch (error) {
			if (!this.disposed) this.notice = reasonFor(error);
		} finally {
			this.thinking = false;
			this.botRunning = false;
		}
	}

	dispose(): void {
		this.disposed = true;
		this.worker?.terminate();
		this.game.free();
	}
}
