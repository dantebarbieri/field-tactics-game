# Stratego (field-tactics-game)

A web game of hidden armies with two clearly separate modes, one codebase and
one site (to be served at `games.danteb.com/stratego/`):

| Mode               | Rules                                                          | Board                                       |
| ------------------ | -------------------------------------------------------------- | ------------------------------------------- |
| **Field Tactics**  | A remake of the Nintendo DS Clubhouse Games game: DS ranks and combat chart, Airplane, Tank, Cavalry, Engineer, Spy, Mine and Regiment | 8 × 6, a river with two bridges, 23 pieces a side |
| **Classic Stratego** | Hasbro's 1999 instructions, nothing mixed in from other editions or the Tournament rules | 10 × 10, two lakes, 40 pieces a side        |

Both modes can be played against the computer, pass-and-play on one device, or
online with a friend through a private room (invite link or room code). The app
is an installable, offline-capable PWA; offline, games against the computer and
pass-and-play still work. All art is original. Private rooms are unrated.
Shared `danteb` accounts, Glicko-2 ratings and the realtime ranked queue are
supported through [game-accounts](https://github.com/dantebarbieri/game-accounts)
when the server is configured for them. Casual rooms never need an account;
without that configuration all online play is accountless.

After a game, open **Move review** in the result dialog or replay. Choose a side
to compare its moves with legal alternatives. In replays, jump to the position
before a choice to see what that player knew. Analysis runs in a browser worker,
including offline. It never changes official ratings. See the
[review method and calibration](calibration/review.md).

The rules decisions behind each mode, with their sources and open questions, are
in [docs/RULES-DECISIONS.md](docs/RULES-DECISIONS.md).

## Layout

- `field-tactics-core`: the rules engine, bots and both variants (Rust).
- `field-tactics-wasm`: the engine compiled to WebAssembly for the browser.
- `field-tactics-server`: the axum game server (REST + WebSocket rooms).
- `frontend`: the SvelteKit static site (flat Minimal, 2D and 8-bit themes for
  both modes; a 3D theme for Field Tactics).

The names `field-tactics-*`, `FIELD_TACTICS_*` and the wire ids are kept for
compatibility, even though the site is branded Stratego.

## Online play and deployment

`field-tactics-server` hosts two-player rooms (plus spectators) over REST and
WebSocket; the server owns the game and never sends a player the other side's
hidden pieces. See [docs/PROTOCOL.md](docs/PROTOCOL.md) for the wire protocol
and [docs/DEPLOYMENT.md](docs/DEPLOYMENT.md) for what a host must provide.

Run the whole site locally with Docker (serves on http://localhost:8090/stratego/):

```sh
docker compose up -d --build
```

Rust checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
and `cargo test --workspace`. Frontend checks (Node 22.17 or newer), from `frontend/`: `pnpm build:wasm`,
then `pnpm check`, `pnpm test` and `pnpm build`.

The site is built for the base path `/stratego` (`frontend/vite.config.ts`), in
development too: `pnpm dev` serves http://localhost:5173/stratego/. Write links
with `resolve` from `$app/paths` and requests with `API` from `#lib/paths.ts`;
`src/lib/paths.test.ts` fails on a path that starts at the root of the host.

`pnpm check:browser` plays through the production build in a real browser,
behind a proxy that removes `/stratego` as the public one does: local, online,
party and offline games, replays, shared replays, the service worker, and every accounts state
(signed out, saved, guest, ended, out of reach) against a stand-in for
`/accounts/v1`. CI does not run it. It needs `pnpm build`,
`cargo build -p field-tactics-server --bins --example share-server` and, once,
`pnpm exec playwright install chromium`.

### Shared accounts packages

The server uses the `game-accounts` and `game-ratings` crates as Cargo git
dependencies pinned to a commit in the workspace `Cargo.toml`. The browser
packages `@danteb/accounts-client` and `@danteb/accounts-svelte` are not on
npm, so they are vendored as tarballs in `frontend/vendor/` and referenced with
`file:` specifiers (plus a `pnpm-workspace.yaml` override so the Svelte
package's own dependency on the client resolves to the vendored tarball). CI
and the Docker build install them offline from those files. To upgrade, change
`rev` in `Cargo.toml` and run `pnpm vendor:accounts` from `frontend/` (it
clones that commit, builds it and runs `pnpm pack`). If a package's version
changed, update its file name in `package.json` and `pnpm-workspace.yaml`. Then
run `pnpm install` and commit the tarballs with both lockfiles.
