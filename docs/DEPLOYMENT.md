# Deployment contract

This file is what the app needs from whoever hosts it. It lists requirements
only: nothing in this repository touches a home server, and nothing here is a
record of what the server already does.

The app is published as **Stratego** and offers two clearly separate modes from
one codebase: **Field Tactics** (the DS rules) and **Classic Stratego**
(Hasbro's 1999 rules). Both run on the same two containers: no database, no
volumes. The repository, crate names, `FIELD_TACTICS_*` variables and wire ids
keep their original names.

## Public address

| Address                              | Role                                                          |
| ------------------------------------ | ------------------------------------------------------------- |
| `https://games.danteb.com/stratego/` | **Canonical address.** Serves the app; the PWA installs from here. |
| `stratego.danteb.com`, `field-tactics.danteb.com` | Old hosts. Permanent redirect (`301`) to the same path under the canonical address, keeping the query. |

- The host is shared with the accounts portal (`/`), accounts (`/accounts/`) and
  the other games. The build has the base path `/stratego` baked in
  (`frontend/vite.config.ts` and `frontend/static/manifest.webmanifest`) and
  does not work under any other path.
- The outer proxy sends `/stratego/...` to `frontend` with **`/stratego`
  removed**, for pages, files, REST and WebSockets alike, and redirects
  `/stratego` to `/stratego/`. The game server keeps its root routes.
- Invite links are built from the origin the page was loaded from plus
  `/stratego`, so they always point at the canonical address.
- An old host must answer `/service-worker.js` with a worker that deletes its
  caches and unregisters itself, not with a redirect: installed copies would
  otherwise keep opening their cached version.

| Service    | Image built from              | Listens | Role                                                    |
| ---------- | ----------------------------- | ------- | ------------------------------------------------------- |
| `frontend` | `docker/frontend.Dockerfile`  | 80      | nginx: static site, SPA fallback, proxies `/api/`       |
| `backend`  | `docker/backend.Dockerfile`   | 8080    | the game server (REST + WebSocket, rooms held in memory) |

## Build

- Build from an **immutable full commit SHA** of
  `https://github.com/dantebarbieri/field-tactics-game` (public). Do not build
  from a branch name: the release-ready handoff names the exact SHA that CI
  tested. No registry image is published; the host builds both images from
  source.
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

- The public reverse proxy forwards `/stratego/` on the shared hostname to
  `frontend` port 80, without the prefix. That is the only way in.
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
  `/service-worker.js`, `/manifest.webmanifest` (as
  `application/manifest+json`), `/precache-extra.json` and the HTML. A host proxy or CDN in front must not override these with long
  lifetimes, or installed copies will not notice a new deploy. Hashed files under
  `/_app/immutable/` stay `immutable`.
- The worker is served at `/stratego/service-worker.js` and controls the scope
  `/stratego/`, never the portal or another game. Cache storage is shared by
  the whole host: the worker only touches caches named `stratego-*`, and
  everything the app keeps in the browser is named `stratego.*`.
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

The backend image (`gcr.io/distroless/cc-debian12:nonroot`) has no shell, no
`curl` and no `wget`, and the server binary has no health subcommand. The image
bundles one static executable for this: `/busybox`. Its `HEALTHCHECK` is, in
exec form:

```
CMD ["/busybox", "wget", "--quiet", "--output-document=/dev/null", "http://127.0.0.1:8080/api/health"]
```

A compose override can reuse the same command as
`healthcheck.test: ["CMD", "/busybox", "wget", "--quiet", "--output-document=/dev/null", "http://127.0.0.1:8080/api/health"]`
(interval 30 s, timeout 3 s, start period 5 s, retries 3 match the image). It
assumes port 8080, so keep `FIELD_TACTICS_PORT=8080`. The frontend check is
`wget --quiet --spider http://127.0.0.1/healthz` (nginx image, shell form).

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
| `FIELD_TACTICS_ADMIN_PORT`         | `9090`  | Admin listener on `127.0.0.1` inside the container (quiesce). `0` disables it. |
| `STATE_DIR`                        | unset   | Directory for `game.db` (game log and replays). Unset = memory only, as before. In the image use `/var/lib/field-tactics` with a volume. |
| `ACCOUNTS_INTERNAL_URL`            | unset   | Shared accounts service's internal API, e.g. `http://accounts:8081`. **Unset = no sign-in: the site behaves exactly as without accounts.** When set, the four below are needed too. |
| `ACCOUNTS_PUBLIC_URL`              | -       | Required with accounts: the HTTPS origin browsers sign in at, `https://games.danteb.com`. Sent to browsers in `/api/meta`. |
| `ACCOUNTS_CREDENTIAL_FILE`         | -       | Required with accounts: path of the game's internal-API credential, a mounted secret such as `/run/secrets/stratego_accounts_credential`. |
| `ACCOUNTS_GAME_ID`                 | `stratego` | This game's id in the accounts service's games file.      |

Build argument `ENGINE_BUILD` (default `dev`; e.g. the short commit SHA) is
recorded in every replay bundle.

Without accounts no secret is needed anywhere. With accounts the one secret is
the game credential (see *Shared accounts* below). The protocol is documented
in [PROTOCOL.md](PROTOCOL.md).

## Resources and limits

Suggested container limits for a small public site. A room is a few tens of
kilobytes, so memory is dominated by the process baseline and open sockets.

| Item                 | Backend                | Frontend                       |
| -------------------- | ---------------------- | ------------------------------ |
| Memory               | 128 MiB limit          | 64 MiB limit                   |
| CPU                  | 0.5 core is plenty     | 0.25 core                      |
| Image size           | about 45 MB (distroless) | nginx alpine plus the static build |
| User                 | non-root (`nonroot`)   | nginx default (master as root, workers unprivileged) |
| Disk                 | one small volume for `STATE_DIR` (optional, see below) | none, no volumes |
| Restart policy       | `unless-stopped`       | `unless-stopped`               |
| Stop grace period    | default (10 s) is enough; the server closes sockets with code 1001 (1012 with `STATE_DIR`) within about 3 s | default |

Built-in ceilings (see the environment table): 200 rooms, 1000 sockets, 20
spectators per room, 4 KiB per message, 30-message bursts at 10 per second,
rooms expiring when idle. In front of those, `frontend` nginx limits each
client address to 20 `/api/` requests per second (burst 40), 40 concurrent
`/api/` connections, and 64 KiB request bodies.

## Operations

- **Logs.** Both containers log to stdout/stderr: `docker logs <container>`.
  The backend writes structured `tracing` lines (room created/expired,
  socket closed, shutdown); it never logs participant tokens. The frontend
  access log omits query strings because the WebSocket URL carries a token,
  Referers, and what follows `/shared/`. nginx always quotes full addresses in
  errors about a request, so those are not logged; the access log shows the
  status sent and then the backend's (`-` when it was not asked).
  A reverse proxy in front may log full request lines; a leaked token only
  gives the holder one seat in one short-lived game.
- **Health.** `GET /api/health` through the public hostname also works and
  shows live counts (`rooms`, `connections`). `GET /api/meta` shows the active
  limits.
- **Scaling.** Run exactly **one** backend instance. Rooms and games live in
  that process's memory (and its own `game.db`); there is no shared state, so a second instance would
  not know about the first one's rooms.
- **Restarts and deploys.** Without `STATE_DIR`, restarting or recreating the
  backend drops every room: on a graceful stop the server closes sockets with
  WebSocket code 1001 and clients see their room as gone (`room_not_found`).
  With `STATE_DIR` on a volume, every action is logged to SQLite
  (`game.db`, WAL, synchronous writes) before it is broadcast; a stop closes
  sockets with `server_updating` / 1012, and on start each unfinished game is
  replayed from its log, checked against the logged state hashes, and resumed
  (players reconnect with their saved tokens and get a full turn clock). A game
  that fails to replay is marked unrecoverable and its players see "This game
  couldn't be restored" (logged at error level with the reason). Updating only
  the frontend does not interrupt games.
- **Quiesce before a deploy.** The backend serves a small admin API on
  `127.0.0.1:9090` inside the container only (never published). The image
  ships a `game-admin` CLI for it:
  `docker exec <backend> game-admin quiesce --ttl 60` pauses the server. It
  returns once every in-flight write has committed; from then on room creation
  answers 503 `updating`, every action is refused unplayed with a `paused`
  frame (clients show "Updating…" and resend), and all turn, abandon and
  expiry clocks stop. `game-admin release` resumes and credits the paused time
  back to every clock; `game-admin status` shows the state. A quiesce always
  releases itself after its TTL (default 60 s, at most 120 s), so a failed
  deploy cannot leave the site paused. The pause is in memory only: a restart
  clears it. Exit codes: 0 success, 1 the server refused, 2 not reachable.
- **Persistence setup.** Mount a named volume at `/var/lib/field-tactics` and
  set `STATE_DIR=/var/lib/field-tactics` on the backend. The image's directory
  is owned by `nonroot` (uid 65532), so a new named volume is writable; a bind
  mount must be `chown 65532:65532`. Finished games keep their replay bundle
  (zstd-compressed) in the same database, served at `/api/replays/{id}`.
- **Shared replays.** On whenever accounts are. The links are in the table
  `replay_shares` in `game.db`, which the `game-accounts` crate creates at
  startup: there is no migration and no setting. Older versions ignore the table,
  so rolling back is safe, and the links open again after rolling forward. A proxy
  in front must not log what follows `/stratego/shared/` or
  `/stratego/api/shared/`: that is the whole secret of a link.
- **Shared accounts.** Optional; off unless `ACCOUNTS_INTERNAL_URL` is set.
  When on, players may take seats with their shared account (the lobby shows the
  accounts chip and sign-in) or by name without one, games are reported to the accounts service, and
  the realtime ranked queue (pools `stratego:1v1` and `fieldtactics:1v1`,
  Glicko-2, time controls limited to the server's turn-timer options) can open
  rooms here. Spectating needs no account. Private rooms are casual
  (`stratego:casual`, `fieldtactics:casual`) and unrated. Setup:
  1. Register the game in the accounts service's `ACCOUNTS_GAMES_FILE` with
     `"id": "stratego"`, `"url": "https://games.danteb.com/stratego"` and a
     `credential_file`; the credential is a random value of at least 256 bits
     (`openssl rand -base64 48`), shared by both services.
  2. Mount the same value into the backend as a secret, readable by uid 65532
     (`nonroot`), and point `ACCOUNTS_CREDENTIAL_FILE` at it.
  3. Join the backend to the accounts service's internal network (for example
     `accounts_internal`) and set `ACCOUNTS_INTERNAL_URL` to its internal
     address. Never publish the internal port.
  4. Set `ACCOUNTS_PUBLIC_URL=https://games.danteb.com` (a bare origin) and keep
     `STATE_DIR` on its volume: accounts require it (the match ledger, the
     outbox of results and the JWKS cache live in `game.db`). The backend
     refuses to start if accounts are configured without it or the credential
     cannot be read.
  5. Accounts must be on the same origin as the game: the frontend's
     Content-Security-Policy (`docker/nginx.conf`) allows requests to `'self'`
     only, and no frames.
  6. Register the server bots once, and again whenever `bots.json` changes:
     `accounts-admin bots sync --manifest bots.json` (run in the accounts
     service; the manifest is at the root of this repo). It creates one bot
     account per strategy, `Tactics-*` for Field Tactics and `Stratego-*` for
     Classic Stratego. The backend fetches the bot list from accounts, so
     bots seated in rooms play and are reported under those accounts. Bots
     missing from accounts still play, unreported, under a plain name.
     Strategy ids are `<variant>-<difficulty>` (`stratego-general`, ...) with
     a `version` (`STRATEGY_VERSION`); bump it in
     `field-tactics-server/src/bots.rs` and in `bots.json` whenever a bot's
     play changes, so its rating restarts.
     A game with a bot seat is always casual: bots have ratings to compare
     against (shown on their profiles and seat badges), but a human never
     wins or loses points to one. The server refuses `rated: true` on
     private rooms and declines rated queue rooms with a bot seat. The
     accounts queue does not assign bots yet; a casual queue room with a bot
     seat would seat the engine bot.
  7. Import the bots' fixed ratings after the bot sync:
     `accounts-admin calibration import calibration/stratego-1v1.json` and
     `accounts-admin calibration import calibration/fieldtactics-1v1.json`.
     The accounts service must be configured with
     `ACCOUNTS_ENGINE_BUILD_STRATEGO` and `ACCOUNTS_RULES_VERSION_STRATEGO`
     equal to the files' `engine_build` and `rules_version`, or it refuses
     the import. A bot without a calibration shows no rating. See `calibration/README.md` for what the files hold and when
     to recalibrate.
  If the accounts service is down, games already running continue, results
  wait in the outbox and are delivered later, and timeout forfeits are
  withheld until it is back; creating or joining rooms with an account needs
  a fresh token and fails while sign-in is unavailable. A player with an
  account who loses their connection then keeps the seat, and the page keeps
  trying until the server can check tokens again. Playing by name still works.
- **Backups.** Without `STATE_DIR`, nothing. With it, `game.db` (copy it with
  `sqlite3 game.db ".backup out.db"` or while the backend is stopped).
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
     `FIELD_TACTICS_CORS_ORIGIN=""` and `RUST_LOG`. To keep games across
     updates also set `STATE_DIR=/var/lib/field-tactics` with a named volume
     mounted there, and pass `ENGINE_BUILD` as a build argument. For shared
     accounts add the `ACCOUNTS_*` variables, the credential secret and the
     accounts internal network (see *Shared accounts* under Operations).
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

Something on the host has to check out the tested commit before
`docker compose build` (the build context is this repository at that SHA).

The addresses are decided: see *Public address* above.

## Smoke test after a deploy

Replace `$H` with the canonical address without its last slash,
`https://games.danteb.com/stratego` (for local checks,
`http://localhost:8090/stratego`).

1. `GET $H/healthz` returns `200 ok`; `GET $H/api/health` returns
   `{"status":"ok",...}`.
2. `GET $H/api/meta` lists `"variants":["field_tactics","stratego"]`.
3. Headers, under `$H`: `/`, `/service-worker.js`, `/manifest.webmanifest` and
   `/precache-extra.json` are `Cache-Control: no-cache`; a file under
   `/_app/immutable/` is `public, max-age=31536000, immutable`.
4. Old hosts: `GET https://stratego.danteb.com/online?x=1` returns
   `301` with `Location: https://games.danteb.com/stratego/online?x=1`.
5. Open the site in two browsers (or one normal and one private window). In
   *Play with a friend*, create a room for **Field Tactics**, copy the invite
   link into the second window, join, and place pieces for both seats; make a
   few moves, then resign and check both sides see the result. Repeat with
   **Classic Stratego**. The WebSocket upgrade must succeed through the public
   proxy (a failure shows as "Reconnecting…" forever).
6. PWA: in Chrome, DevTools > Application shows the manifest named *Stratego*
   and an activated service worker; with the network switched to *Offline*,
   a game against the computer still starts and the online lobby says it needs
   a connection.

Rules for operators:

- Never run `docker compose -f compose.<category>.yml up` standalone on the
  server. Bring the host's stacks up the way the host repository documents, so
  shared networks and variables are applied.
- Local use is different: `docker compose up -d --build` with the
  `docker-compose.yml` in this repository serves the site on
  `http://localhost:8090` (override with `FIELD_TACTICS_FRONTEND_PORT`).
