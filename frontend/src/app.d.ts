// See https://svelte.dev/docs/kit/types#app.d.ts
declare global {
	namespace App {
		interface PageState {
			/** Why the online page sent a player back to the party page. */
			back?: { name: string; how: 'join' | 'ask'; account: boolean };
		}
	}
}

export {};
