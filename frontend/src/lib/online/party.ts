// What a party link (`/party/{id}`) needs besides the ordinary online calls, kept apart from the
// markup so it can be tested.

import { ApiError, lookUpRoom, openParty } from './api';
import { forgetRoom, loadSaved, type SavedRoom } from './saved';

/** The `#name=Mom` a party link may carry. It comes from whoever sent the link: plain text only. */
export function nameFromHash(hash: string): string {
	return (new URLSearchParams(hash.replace(/^#/, '')).get('name') ?? '').trim();
}

/** The first name on offer, cut to `max` characters, or null when the player has to be asked. */
export function pickName(offers: readonly (string | null)[], max: number): string | null {
	for (const offer of offers) {
		const name = [...(offer ?? '').trim()].slice(0, max).join('').trim();
		if (name) return name;
	}
	return null;
}

/** The value of `promise` if it arrives within `ms`; null when it is late or fails. */
export function within<T>(promise: Promise<T>, ms: number): Promise<T | null> {
	return new Promise((resolve) => {
		const timer = setTimeout(() => resolve(null), ms);
		promise.then(resolve, () => resolve(null)).finally(() => clearTimeout(timer));
	});
}

/** Opens the party. No account is needed, so a sign-in the server turns down is dropped, once. */
export async function takeSeat(party: string, options: Parameters<typeof openParty>[1], fetcher?: typeof fetch) {
	try {
		return await openParty(party, options, fetcher);
	} catch (error) {
		if (!options.bearer || !(error instanceof ApiError) || error.code !== 'sign_in_required') throw error;
		return openParty(party, { ...options, bearer: null }, fetcher);
	}
}

/**
 * What to do when the server no longer has a seat: `join` the party again, `ask` the player on the
 * party page, or null to leave things be (an ordinary room, or a game that had begun). It joins only
 * once until a seat connects again. An account's seat may still be there, held for an account this
 * page cannot reach, so joining without asking could take the friend's.
 */
export function comeback(seat: SavedRoom | null, reason: 'gone' | 'invalid'): 'join' | 'ask' | null {
	if (!seat?.party || seat.role === 'spectator' || !seat.waiting) return null;
	return seat.rejoined || (reason === 'invalid' && seat.account) ? 'ask' : 'join';
}

/** The code of the party's room when this device already has a seat in it and the room still stands. */
export async function heldSeat(party: string, saved = loadSaved(), lookUp = lookUpRoom, forget = forgetRoom): Promise<string | null> {
	if (saved?.party !== party || saved.role === 'spectator') return null;
	try {
		await lookUp(saved.code);
		return saved.code;
	} catch (error) {
		if (!(error instanceof ApiError) || (error.status !== 404 && error.status !== 410)) throw error;
		forget();
		return null;
	}
}
