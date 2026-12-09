# Deployment contract

This file is what Field Tactics needs from whoever hosts it. It lists
requirements only: nothing in this repository touches a home server, and
nothing here is a record of what the server already does.

The site is two containers built from this repository, no database, no
volumes.

| Service    | Image built from              | Listens | Role                                                    |
| ---------- | ----------------------------- | ------- | ------------------------------------------------------- |
| `frontend` | `docker/frontend.Dockerfile`  | 80      | nginx: static site, SPA fallback, proxies `/api/`       |
| `backend`  | `docker/backend.Dockerfile`   | 8080    | the game server (REST + WebSocket, rooms held in memory) |

## Build

- Build context is the **repository root** for both images.
- Dockerfiles are `docker/frontend.Dockerfile` and `docker/backend.Dockerfile`.
- Both need BuildKit (`# syntax=docker/dockerfile:1.7`, cache mounts).
- The frontend build compiles the Rust rules core to WebAssembly
  (`wasm-pack`), then builds the SvelteKit static site with pnpm. The pnpm
  version comes from `frontend/package.json` (`packageManager`). It needs
  network access to crates.io, npm and GitHub releases while building (the
  first build takes several minutes; later ones reuse caches).
- The backend build only compiles the rules core and the server.
- Nothing is baked into the images except the build output: no secrets, no
  hostnames. Same-origin deployment needs no build arguments.

## Runtime topology

```
browser ──TLS──> public reverse proxy ──> frontend:80 (nginx) ──/api/──> backend:8080
                                              │
                                              └── static files
```

- The public reverse proxy forwards the site's hostname to `frontend` port 80.
  That is the only way in.
- nginx in `frontend` serves the static build and proxies everything under
  `/api/` (REST **and** WebSocket upgrades) to `backend:8080`. The proxy
  already handles the WebSocket `Upgrade` header and uses a 24 hour read
  timeout, so long games are fine.
- `backend` joins **only** an internal network, with the network alias
  `backend`. It must not join the shared proxy network and must not publish
  a port.
- `frontend` joins that internal network **and** the shared proxy network.
- Both services run with `init: true`.
- Everything is same-origin, so CORS is not used: `FIELD_TACTICS_CORS_ORIGIN`
  stays empty.
- `frontend` resolves `backend` through Docker's embedded DNS at request time
  (`127.0.0.11`), so it starts even when the backend is down and recovers when
  the backend is recreated. This needs a user-defined Docker network.
- The reverse proxy in front must pass WebSocket upgrades through. It must
  send `X-Forwarded-For`: nginx in `frontend` trusts that header from private
  address ranges to rate-limit per client address.

### Installable app (PWA)

The site is an installable, offline-capable web app. Browsers only allow the
service worker and the install prompt on a **secure origin**, so the public
hostname must be served over HTTPS (localhost is exempt for local testing).

- `frontend`'s nginx already sends `Cache-Control: no-cache` for
  `/service-worker.js`, `/manifest.webmanifest`, `/precache-extra.json` and the
  HTML. A host proxy or CDN in front must not override these with long
  lifetimes, or installed copies will not notice a new deploy. Hashed files under
  `/_app/immutable/` stay `immutable`.
- The worker is served at the site root (`/service-worker.js`) and controls
  scope `/`, so the app must be hosted at the root of its own hostname, not
  under a sub-path.
- Offline, only games against the computer and pass-and-play work. `/api/`
  (rooms and WebSockets) is never cached and no online action is ever queued.
- `precache-extra.json` is written by `pnpm build`
  (`frontend/scripts/list-worker-assets.mjs`); it lists the bot-worker files the
  worker precaches so computer games start offline.

### Health checks

Both images define a `HEALTHCHECK`; a host that overrides health checks must
keep them pointed at `127.0.0.1`. (The Alpine/busybox `wget` resolves
`localhost` to `::1` first and then fails against IPv4-only listeners.)

| Service    | Check                                  | Notes                                      |
| ---------- | -------------------------------------- | ------------------------------------------ |
| `frontend` | `GET http://127.0.0.1/healthz`         | answered by nginx itself                   |
| `backend`  | `GET http://127.0.0.1:8080/api/health` | `{"status":"ok","rooms":n,"connections":n}` |

The backend image has no shell. Its health check runs the bundled static
busybox (`/busybox wget ...`) and assumes port 8080, so keep
`FIELD_TACTICS_PORT=8080`.

## Environment

All configuration is environment variables with the `FIELD_TACTICS_` prefix
(the same options exist as command-line flags). Only the first three are
expected to be set; the limits have working defaults.

| Variable                           | Default | Meaning                                                      |
| ---------------------------------- | ------- | ------------------------------------------------------------ |
| `FIELD_TACTICS_PORT`               | `8080`  | Port the backend binds on `0.0.0.0`. Keep `8080`.            |
| `FIELD_TACTICS_CORS_ORIGIN`        | empty   | Empty = same-origin only (no CORS headers). Set `""` in prod. |
| `RUST_LOG`                         | `field_tactics_server=info,tower_http=info` | Log filter.            |
| `FIELD_TACTICS_MAX_ROOMS`          | `200`   | Rooms alive at once; more are refused with 503.              |
| `FIELD_TACTICS_MAX_SPECTATORS`     | `20`    | Spectators per room.                                         |
| `FIELD_TACTICS_MAX_CONNECTIONS`    | `1000`  | Open WebSockets across all rooms.                            |
| `FIELD_TACTICS_MAX_MESSAGE_BYTES`  | `4096`  | Largest WebSocket message from a client.                     |
| `FIELD_TACTICS_MAX_NAME_CHARS`     | `24`    | Display-name length (control characters are stripped).       |
| `FIELD_TACTICS_RATE_BURST`         | `30`    | Messages a socket may send in a burst.                       |
| `FIELD_TACTICS_RATE_PER_SEC`       | `10`    | Sustained messages per second per socket.                    |
| `FIELD_TACTICS_ROOM_IDLE_SECS`     | `1800`  | Room closed after this long without game activity.           |
| `FIELD_TACTICS_ROOM_EMPTY_SECS`    | `600`   | Room closed after this long with nobody connected.           |
| `FIELD_TACTICS_ROOM_UNCLAIMED_SECS`| `120`   | Room closed if nobody ever connected to it.                  |
| `FIELD_TACTICS_ABANDON_SECS`       | `300`   | A seat left empty this long during play forfeits the game.   |
| `FIELD_TACTICS_PING_INTERVAL_SECS` | `20`    | How often the server pings each socket.                      |
| `FIELD_TACTICS_IDLE_TIMEOUT_SECS`  | `60`    | A socket silent for this long is dropped.                    |

No secret is needed anywhere. The protocol is documented in
[PROTOCOL.md](PROTOCOL.md).

## Resources and limits

Suggested container limits for a small public site. A room is a few tens of
kilobytes, so memory is dominated by the process baseline and open sockets.

| Item                 | Backend                | Frontend                       |
| -------------------- | ---------------------- | ------------------------------ |
| Memory               | 128 MiB limit          | 64 MiB limit                   |
| CPU                  | 0.5 core is plenty     | 0.25 core                      |
| Image size           | about 45 MB (distroless) | nginx alpine plus the static build |
| User                 | non-root (`nonroot`)   | nginx default (master as root, workers unprivileged) |
| Disk                 | none, no volumes       | none, no volumes               |
| Restart policy       | `unless-stopped`       | `unless-stopped`               |
| Stop grace period    | default (10 s) is enough; the server closes sockets with code 1001 within about 3 s | default |

Built-in ceilings (see the environment table): 200 rooms, 1000 sockets, 20
spectators per room, 4 KiB per message, 30-message bursts at 10 per second,
rooms expiring when idle. In front of those, `frontend` nginx limits each
client address to 20 `/api/` requests per second (burst 40), 40 concurrent
`/api/` connections, and 64 KiB request bodies.

## Operations

- **Logs.** Both containers log to stdout/stderr: `docker logs <container>`.
  The backend writes structured `tracing` lines (room created/expired,
  socket closed, shutdown); it never logs participant tokens. The frontend
  access log omits query strings because the WebSocket URL carries a token.
  A reverse proxy in front may log full request lines; a leaked token only
  gives the holder one seat in one short-lived game.
- **Health.** `GET /api/health` through the public hostname also works and
  shows live counts (`rooms`, `connections`). `GET /api/meta` shows the active
  limits.
- **Scaling.** Run exactly **one** backend instance. Rooms and games live in
  that process's memory; there is no shared state, so a second instance would
  not know about the first one's rooms.
- **Restarts and deploys.** Restarting or recreating the backend drops every
  room. On a graceful stop the server closes sockets with WebSocket code 1001
  and clients see their room as gone (`room_not_found`). Deploy when few games
  are running (check `rooms` in `/api/health`). Updating only the frontend
  does not interrupt games.
- **Backups.** Nothing to back up.
- **Hidden information.** The server is authoritative and never sends a
  player the other player's pieces before the game ends; a flaw there is a
  security bug, not a gameplay bug. Run the server tests (`cargo test -p
  field-tactics-server`) before deploying changes to it.

## What a home server needs to add later

This is the to-do list for the person wiring Field Tactics into a home
server's own repository. None of it is done here.

1. **Two services** in the host's websites compose file (`docker/compose.websites.yml`),
   copied from the existing `sorry` / `sorry_server` pattern:
   - `field_tactics` (frontend): image built from `docker/frontend.Dockerfile`,
     context = the Field Tactics checkout, container port 80, `init: true`,
     joined to the shared proxy network and to the project's internal network.
   - `field_tactics_server` (backend): image built from
     `docker/backend.Dockerfile`, `init: true`, joined **only** to the internal
     network with alias `backend`, with `FIELD_TACTICS_PORT=8080`,
     `FIELD_TACTICS_CORS_ORIGIN=""` and `RUST_LOG`.
2. **`${FIELD_TACTICS_PATH}`** in `.env` and `docker/sample.env`: the path of
   the Field Tactics checkout used as the build context.
3. **Network declaration** for the internal network in that compose file.
4. **CLAUDE.md tables** in the host repository (services, ports, networks,
   whatever tables it keeps) updated for the two new containers.
5. **Reverse proxy host** in Nginx Proxy Manager: forward to the frontend
   container on port 80; **WebSockets support ON**; **Block Common Exploits
   ON**; publicly reachable; **no Authelia** (the site must be playable by
   anyone with a link).
6. **Homepage** `services.yaml` entry for the site, with `siteMonitor`
   pointing at the frontend container.

Open question for the host: how external repository checkouts are cloned and
updated on the machine (the build context is a Field Tactics checkout, so
something has to `git clone`/`git pull` it before `docker compose build`).

The subdomain is decided later; the convention is to use the container name.

Rules for operators:

- Never run `docker compose -f compose.<category>.yml up` standalone on the
  server. Bring the host's stacks up the way the host repository documents, so
  shared networks and variables are applied.
- Local use is different: `docker compose up -d --build` with the
  `docker-compose.yml` in this repository serves the site on
  `http://localhost:8090` (override with `FIELD_TACTICS_FRONTEND_PORT`).
