import init, { initSync } from '#lib/pkg/field_tactics_wasm.js';
import type { EngineErrorCode } from './types';

let loading: Promise<void> | null = null;

/**
 * Loads the WASM module once. Browsers fetch the `.wasm` file next to the glue
 * code; tests (no `fetch` for file URLs) hand over the bytes instead.
 */
export function loadEngine(bytes?: BufferSource): Promise<void> {
	loading ??= bytes
		? Promise.resolve().then(() => void initSync({ module: bytes }))
		: init().then(() => undefined);
	return loading;
}

/** A failure reported by the rules core: `code` is stable, `message` is for people. */
export class EngineError extends Error {
	readonly code: EngineErrorCode;

	constructor(code: EngineErrorCode, message: string) {
		super(message);
		this.name = 'EngineError';
		this.code = code;
	}
}

/** The core throws `Error`s whose message is `{"code", "message"}` JSON. */
export function toEngineError(error: unknown): EngineError {
	if (error instanceof EngineError) return error;
	const text = error instanceof Error ? error.message : String(error);
	try {
		const parsed = JSON.parse(text) as { code?: EngineErrorCode; message?: string };
		if (parsed && typeof parsed.code === 'string') {
			return new EngineError(parsed.code, parsed.message ?? parsed.code);
		}
	} catch {
		// Not from the core; fall through.
	}
	return new EngineError('bad_input', text);
}

/** Runs `call`, converting anything it throws into an `EngineError`. */
export function guard<T>(call: () => T): T {
	try {
		return call();
	} catch (error) {
		throw toEngineError(error);
	}
}
