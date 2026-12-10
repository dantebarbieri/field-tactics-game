// The page-wide accounts state behind the top header. It stays empty (and the header hidden)
// unless the game server's meta names an accounts service.

import type { Account, AccountsClient } from '@danteb/accounts-client';
import { fetchMeta } from './api';
import { startAccounts } from './accounts';
import type { ServerMeta } from './protocol';

class AccountStore {
	client = $state.raw<AccountsClient | null>(null);
	account = $state.raw<Account | null>(null);
	/** Resolves once the client has tried to restore a session. */
	ready: Promise<void> = Promise.resolve();
	private loading: Promise<void> | null = null;
	private unsubscribe: (() => void) | null = null;

	/** The account's name when it is a saved account; guests still pick their own name. */
	get name(): string | null {
		const account = this.account;
		return account && (account.kind === 'full' || account.kind === 'legacy_unclaimed') ? account.name : null;
	}

	/** Connects to the accounts service the server names; quietly does nothing without one. */
	load(meta?: ServerMeta | null): Promise<void> {
		if (meta !== undefined) {
			this.use(meta);
			return this.ready;
		}
		this.loading ??= fetchMeta().then(
			(fetched) => this.use(fetched),
			() => {
				// No game server (offline or local play): no header, and a later page may retry.
				this.loading = null;
			}
		);
		return this.loading.then(() => this.ready);
	}

	private use(meta: ServerMeta | null) {
		const started = startAccounts(meta);
		if (!started || started.client === this.client) return;
		this.unsubscribe?.();
		const client = started.client;
		this.client = client;
		this.ready = started.ready;
		const sync = () => (this.account = client.getState().account);
		this.unsubscribe = client.subscribe(sync);
		sync();
	}
}

export const accountStore = new AccountStore();
