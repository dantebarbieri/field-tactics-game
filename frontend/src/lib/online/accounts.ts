// Sign-in through the shared accounts service, used only when the server's meta names one.
// Without it, online play stays anonymous exactly as before.

import { AccountsClient } from '@danteb/accounts-client';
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

/** The page's accounts client for this server, or null when the server does not sign players in. */
export function accountsFor(
	meta: ServerMeta | null,
	make: (origin: string) => AccountsClient = (origin) => new AccountsClient({ origin })
): AccountsClient | null {
	const url = meta?.accounts?.public_url;
	if (!url) return null;
	let origin: string;
	try {
		origin = new URL(url).origin;
	} catch {
		return null;
	}
	if (shared?.origin === origin) return shared;
	shared?.destroy();
	try {
		shared = make(origin);
	} catch {
		// Not HTTPS (and not localhost): the client refuses it, and play stays anonymous.
		shared = null;
	}
	return shared;
}
