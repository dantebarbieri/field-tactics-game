import { resolve } from '$app/paths';

/** Where this game lives on the shared host, without a trailing slash (`paths.base` in vite.config.ts). */
export const BASE = resolve('/').slice(0, -1);

/** The game server. The proxy removes `BASE`, so its own routes still start at `/api`. */
export const API = `${BASE}/api`;
