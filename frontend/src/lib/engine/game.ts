import * as wasm from '#lib/pkg/field_tactics_wasm.js';
import { guard } from './wasm';
import type {
	AnyRuleSet,
	BuildInfo,
	CombatChart,
	GameRecord,
	MatchStats,
	Move,
	MoveReport,
	PieceHint,
	PieceKind,
	Player,
	PlayerView,
	Pos,
	RuleSet,
	Variant,
	Viewer
} from './types';

/** Build metadata, including how settled the rules are. */
export function buildInfo(): BuildInfo {
	return guard(() => JSON.parse(wasm.build_info()) as BuildInfo);
}

export function defaultRules(variant: Variant = 'field_tactics'): AnyRuleSet {
	return guard(() => JSON.parse(wasm.default_rules(variant)) as AnyRuleSet);
}

export function combatChart(variant: Variant = 'field_tactics'): CombatChart {
	return guard(() => JSON.parse(wasm.combat_chart(variant)) as CombatChart);
}

/** The state of a recorded game after `actions` actions, with every piece shown. */
export function replayView(record: GameRecord, actions: number): PlayerView {
	return guard(() => JSON.parse(wasm.replay_view(JSON.stringify(record), actions)) as PlayerView);
}

/** A recorded game after `actions` actions, as `viewer` would have seen it at the time. */
export function replayViewAs(record: GameRecord, actions: number, viewer: Viewer): PlayerView {
	return guard(() => JSON.parse(wasm.replay_view_as(JSON.stringify(record), actions, viewer)) as PlayerView);
}

/** One label per recorded action, in words. */
export function replayLabels(record: GameRecord): string[] {
	return guard(() => JSON.parse(wasm.replay_labels(JSON.stringify(record))) as string[]);
}

/** The public report of every move in a recorded game, oldest first: what each player saw as it was played. */
export function replayHistory(record: GameRecord): MoveReport[] {
	return guard(() => JSON.parse(wasm.replay_history(JSON.stringify(record))) as MoveReport[]);
}

/**
 * What each hidden piece in `view` could still be, worked out from that view and the public
 * reports of every move up to it. Uses nothing the view's viewer cannot already see.
 */
export function pieceHints(view: PlayerView, history: readonly MoveReport[]): PieceHint[] {
	return guard(() => JSON.parse(wasm.piece_hints(JSON.stringify(view), JSON.stringify(history))) as PieceHint[]);
}

export function simulateMatch(rules: Partial<RuleSet>, a: string, b: string, games: number, seed: number): MatchStats {
	return guard(() => JSON.parse(wasm.simulate(JSON.stringify(rules), a, b, games, seed)) as MatchStats);
}

/** A typed, throw-on-error handle on one game owned by this page. */
export class LocalGame {
	private constructor(private readonly inner: wasm.WasmGame) {}

	static create(variant: Variant, rules: Partial<AnyRuleSet>, seed: number): LocalGame {
		return guard(() => new LocalGame(new wasm.WasmGame(variant, JSON.stringify(rules), seed)));
	}

	static fromRecord(record: GameRecord): LocalGame {
		return guard(() => new LocalGame(wasm.WasmGame.fromRecord(JSON.stringify(record))));
	}

	view(viewer: Viewer): PlayerView {
		return guard(() => JSON.parse(this.inner.view(viewer)) as PlayerView);
	}

	place(player: Player, kind: PieceKind, at: Pos): void {
		guard(() => this.inner.setupPlace(player, kind, at.row, at.col));
	}

	remove(player: Player, at: Pos): void {
		guard(() => this.inner.setupRemove(player, at.row, at.col));
	}

	clear(player: Player): void {
		guard(() => this.inner.setupClear(player));
	}

	randomFill(player: Player): void {
		guard(() => this.inner.setupRandomFill(player));
	}

	ready(player: Player): void {
		guard(() => this.inner.setupReady(player));
	}

	unready(player: Player): void {
		guard(() => this.inner.setupUnready(player));
	}

	play(player: Player, move: Move): MoveReport {
		return guard(() => JSON.parse(this.inner.play(player, JSON.stringify(move))) as MoveReport);
	}

	resign(player: Player): void {
		guard(() => this.inner.resign(player));
	}

	timeout(player: Player): void {
		guard(() => this.inner.timeout(player));
	}

	/** `null` until both players are ready and play has started. */
	record(): GameRecord | null {
		return guard(() => {
			const text = this.inner.record();
			return text === undefined ? null : (JSON.parse(text) as GameRecord);
		});
	}

	free(): void {
		this.inner.free();
	}
}
