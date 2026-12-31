// Sign-in through the shared accounts service, used only when the server's meta names one.
// Without it, online play stays anonymous exactly as before.

import { AccountsClient, AccountsError } from '@danteb/accounts-client';
import type { ServerMeta } from './protocol';

let shared: AccountsClient | null = null;
let started: { client: AccountsClient; ready: Promise<void> } | null = null;

/**
 * Starts the shared client once (the header and /online both use it) and resolves when it has
 * tried to restore a session. Null when this server does not sign players in.
 */
export function startAccounts(meta: ServerMeta | null): { client: AccountsClient; ready: Promise<void> } | null {
	const client = accountsFor(meta);
	if (!client) return null;
	if (started?.client !== client) {
		started = { client, ready: client.start().catch(() => undefined) };
	}
	return started;
}

/** Nobody is signed in: the accounts service answered, and there is no account to act for. */
export function isSignedOut(error: unknown): boolean {
	return error instanceof AccountsError && error.code === 'signed_out';
}

/**
 * The token to take a seat with, or null to take it by name: without a known account nothing
 * is lost by that. A known account that cannot be confirmed throws instead of losing its seat.
 */
export async function seatToken(client: Pick<AccountsClient, 'getState' | 'getToken'>): Promise<string | null> {
	const { account, status } = client.getState();
	if (!account && status === 'unavailable') return null;
	try {
		return await client.getToken('game');
	} catch (error) {
		if (!account && !client.getState().account) return null;
		throw error;
	}
}

/**
 * The page's accounts client, or null when the server does not sign players in. Accounts share
 * this page's address, so the one the server names is not needed.
 */
export function accountsFor(
	meta: ServerMeta | null,
	make: () => AccountsClient = () => new AccountsClient({ game: 'stratego' })
): AccountsClient | null {
	if (!meta?.accounts) return null;
	return (shared ??= make());
}
