# Stratego (field-tactics-game)

A web game of hidden armies with two clearly separate modes, one codebase and
one site (to be served at `stratego.danteb.com`):

| Mode               | Rules                                                          | Board                                       |
| ------------------ | -------------------------------------------------------------- | ------------------------------------------- |
| **Field Tactics**  | A remake of the Nintendo DS Clubhouse Games game: DS ranks and combat chart, Airplane, Tank, Cavalry, Engineer, Spy, Mine and Regiment | 8 × 6, a river with two bridges, 23 pieces a side |
| **Classic Stratego** | Hasbro's 1999 instructions, nothing mixed in from other editions or the Tournament rules | 10 × 10, two lakes, 40 pieces a side        |

Both modes can be played against the computer, pass-and-play on one device, or
online with a friend through a private room (invite link or room code). The app
is an installable, offline-capable PWA; offline, games against the computer and
pass-and-play still work. All art is original. Accounts, ratings and public
matchmaking are not built yet; private rooms are accountless and unrated.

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

Run the whole site locally with Docker (serves on http://localhost:8090):

```sh
docker compose up -d --build
```

Rust checks: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`
and `cargo test --workspace`. Frontend checks (Node 22.17 or newer), from `frontend/`: `pnpm build:wasm`,
then `pnpm check`, `pnpm test` and `pnpm build`.
