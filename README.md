# field-tactics-game
Field Tactics (Clubhouse Games DS) remake: Rust engine + WASM + web frontend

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
and `cargo test --workspace`.
