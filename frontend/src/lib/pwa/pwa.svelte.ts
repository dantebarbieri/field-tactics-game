// Client side of the PWA: registers the service worker, tracks connectivity, surfaces updates and
// the install prompt. Nothing here queues or replays game actions; when the network is gone the
// online screens say so and stop accepting moves.

import { resolve } from '$app/paths';

interface InstallPromptEvent extends Event {
	prompt(): Promise<void>;
	userChoice: Promise<{ outcome: 'accepted' | 'dismissed' }>;
}

const UPDATE_CHECK_MS = 60 * 60 * 1000;

class Pwa {
	/** The browser reports no network. Only a hint: a captive portal or dead server still looks online. */
	offline = $state(false);
	/** A newer version is installed and waiting for the page to switch to it. */
	updateReady = $state(false);
	/** The browser offered to install the app and the offer has not been used. */
	installable = $state(false);
	/** Running as an installed app rather than in a browser tab. */
	standalone = $state(false);
	/** The service worker is controlling this page, so the app works offline. */
	offlineReady = $state(false);

	#started = false;
	#waiting: ServiceWorker | null = null;
	#reloading = false;
	#prompt: InstallPromptEvent | null = null;

	init(): void {
		if (this.#started || typeof window === 'undefined') return;
		this.#started = true;

		this.offline = !navigator.onLine;
		window.addEventListener('online', () => (this.offline = false));
		window.addEventListener('offline', () => (this.offline = true));

		this.standalone =
			window.matchMedia('(display-mode: standalone)').matches ||
			(navigator as Navigator & { standalone?: boolean }).standalone === true;
		window.addEventListener('beforeinstallprompt', (event) => {
			event.preventDefault();
			this.#prompt = event as InstallPromptEvent;
			this.installable = true;
		});
		window.addEventListener('appinstalled', () => {
			this.#prompt = null;
			this.installable = false;
			this.standalone = true;
		});

		// Only built apps register a worker; in `vite dev` it would cache stale modules.
		if (import.meta.env.PROD && 'serviceWorker' in navigator) void this.#register();
	}

	async #register(): Promise<void> {
		const container = navigator.serviceWorker;
		try {
			const registration = await container.register(`${resolve('/')}service-worker.js`, { scope: resolve('/') });
			this.offlineReady = container.controller !== null;
			void container.ready.then(() => (this.offlineReady = true));

			container.addEventListener('controllerchange', () => {
				// The user accepted an update: the new worker took over, so load the matching assets.
				if (this.#reloading) location.reload();
				else this.offlineReady = true;
			});

			if (registration.waiting && container.controller) this.#offerUpdate(registration.waiting);
			registration.addEventListener('updatefound', () => {
				const installing = registration.installing;
				installing?.addEventListener('statechange', () => {
					if (installing.state === 'installed' && container.controller) this.#offerUpdate(installing);
				});
			});

			const check = () => void registration.update().catch(() => undefined);
			document.addEventListener('visibilitychange', () => document.visibilityState === 'visible' && check());
			setInterval(check, UPDATE_CHECK_MS);
		} catch {
			// Registration can fail in private windows or on insecure origins. The app still works online.
		}
	}

	#offerUpdate(worker: ServiceWorker): void {
		this.#waiting = worker;
		this.updateReady = true;
	}

	/** Switch to the waiting version. The page reloads, which ends any local game in progress. */
	applyUpdate(): void {
		if (!this.#waiting) return;
		this.#reloading = true;
		this.#waiting.postMessage({ type: 'SKIP_WAITING' });
	}

	dismissUpdate(): void {
		this.updateReady = false;
	}

	async install(): Promise<void> {
		const prompt = this.#prompt;
		if (!prompt) return;
		this.#prompt = null;
		this.installable = false;
		await prompt.prompt();
		await prompt.userChoice;
	}
}

export const pwa = new Pwa();
