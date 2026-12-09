# Field Tactics online protocol

This is the contract between the browser client and `field-tactics-server`.
The server is authoritative: it owns the `Game`, validates every action with
the rules core and tells each connection only what that connection may know.
Clients never compute game state; they render the `view` they are given.

Everything is JSON. REST lives under `/api` on the same origin as the site
(nginx proxies `/api/` to the backend, WebSockets included). All game types
(`PlayerView`, `MoveReport`, `GameRecord`, `GameResult`, `RuleSet`, `Pos`, ...)
are exactly the JSON the WASM session already produces; the TypeScript
mirrors live in `frontend/src/lib/engine/types.ts` and are imported below.

Contents: [Types](#types) - [REST](#rest) - [WebSocket](#websocket) -
[Semantics](#semantics) - [Errors and close codes](#errors-and-close-codes) -
[Limits](#limits) - [Hidden information](#hidden-information) -
[Example exchange](#example-exchange) - [Client notes](#client-notes)

## Types

```ts
import type {
	Player, // 'south' | 'north'
	Pos, // { row: 0..7, col: 0..5 }
	Move, // { from: Pos, to: Pos }
	PieceKind, // 'general' | ... | 'mine' | 'flag' (the Regiment)
	RuleSet,
	PlayerView,
	MoveReport,
	GameRecord,
	GameResult
} from '$lib/engine/types';

/** Who a connection is. */
export type Role = Player | 'spectator';

/** `waiting` = a seat is still empty; the other three mirror the game phase. */
export type RoomPhase = 'waiting' | 'setup' | 'play' | 'over';

export type SeatChoice = Player | 'random';

/** Public facts about a room. Safe to show to anyone who has the code. Never holds tokens. */
export interface RoomSummary {
	code: string; // 5 characters, upper case
	phase: RoomPhase;
	/** `null` while the seat is empty. Plain text: never render as HTML. */
	names: { south: string | null; north: string | null };
	/** Whether the seat holder has a live socket right now. */
	connected: { south: boolean; north: boolean };
	/** Spectators with a live socket. */
	spectators: number;
	/** Rules the room was created with. They never change; a rematch reuses them. */
	rules: RuleSet;
	/** Per-turn time limit in seconds, or `null` for no timer. */
	timer_seconds: number | null;
	/** Rematch votes for the finished game. All false outside `over`. */
	rematch: { south: boolean; north: boolean };
	/** 1 for the first game in the room, +1 for every rematch. */
	games: number;
	/**
	 * Set while one seat holder is disconnected during play and the other is
	 * connected: the disconnected player forfeits when it reaches zero.
	 */
	abandon: { player: Player; remaining_ms: number } | null;
}

/** The running turn clock. `player` is the one whose time is running. */
export interface Deadline {
	player: Player;
	/** Milliseconds left when the frame was built; count down locally from receipt. */
	remaining_ms: number;
}

export interface ApiError {
	code: string; // see "Errors and close codes"
	message: string; // short English text for logs; show your own wording in the UI
}
```

## REST

All bodies are JSON. Request bodies are limited to 16 KiB. Responses carry
`Cache-Control: no-store` (they hold tokens). Errors are `ApiError` with the
HTTP status listed below.

### `GET /api/health`

`200 { "status": "ok", "rooms": number, "connections": number }`

### `GET /api/meta`

```ts
export interface Meta {
	name: string; // "field-tactics-core"
	version: string;
	rules_status: 'confirmed' | 'unconfirmed';
	online: true; // lets a static client detect an online-capable backend
	/** Allowed values for `timer_seconds` when creating a room. */
	timer_options: number[]; // [30, 60, 120, 300]
	limits: {
		room_code_len: number; // 5
		max_rooms: number;
		max_spectators: number; // per room
		max_connections: number; // whole server
		max_message_bytes: number; // largest client WebSocket text frame
		max_name_chars: number;
		rate_burst: number; // WebSocket messages allowed in a burst
		rate_per_sec: number; // sustained WebSocket messages per second
		ping_interval_secs: number; // server pings this often
		idle_timeout_secs: number; // peer silent this long = dropped
		abandon_secs: number; // disconnected seat holder forfeits after this
		room_idle_secs: number; // no game activity this long = room closed
		room_empty_secs: number; // nobody connected this long = room closed
		room_unclaimed_secs: number; // nobody ever connected this long = room closed
	};
}
```

### `POST /api/rooms` - create a room (and take a seat)

```ts
export interface CreateRoomRequest {
	name: string;
	seat?: SeatChoice; // default 'random'
	rules?: Partial<RuleSet>; // missing fields take the DS defaults
	timer_seconds?: number | null; // null/absent = no timer; else one of Meta.timer_options
}
export interface CreateRoomResponse {
	code: string;
	token: string; // secret; keep it to reconnect
	seat: Player; // the seat you got (resolves 'random')
	room: RoomSummary;
}
```

`201` on success. Errors: `400 bad_request` (not JSON / wrong field types),
`400 bad_rules` (`rules` is invalid), `400 bad_timer` (not in `timer_options`),
`400 bad_seat`, `503 server_full` (room limit reached).

### `POST /api/rooms/{code}/join` - take the empty seat

```ts
export interface JoinRequest {
	name: string;
}
export interface JoinResponse {
	token: string;
	seat: Player; // always the seat the creator did not take
	room: RoomSummary;
}
```

`200`. Errors: `404 room_not_found`, `409 room_full` (both seats are taken: the
client may offer to spectate instead), `400 bad_request`.

### `POST /api/rooms/{code}/spectate` - watch

```ts
export interface SpectateResponse {
	token: string;
	room: RoomSummary;
}
```

Body is `{ "name": string }`. `200`. Errors: `404 room_not_found`,
`409 spectators_full`, `400 bad_request`. A spectator token may be used again
to reconnect, exactly like a seat token.

### `GET /api/rooms/{code}`

`200 RoomSummary`, or `404 room_not_found`. Codes are matched case-insensitively.
Use it to check whether a saved room still exists before reconnecting.

### `GET /api/rooms/{code}/ws?token=...` - WebSocket

Always completes the upgrade, so browsers can read the close code. A bad or
unknown token, a missing room and a full server are reported as an `error`
frame followed by a 4xxx close (see [close codes](#errors-and-close-codes)),
not as an HTTP status. One connection per token: a newer connection with the
same token replaces the older one.

The token travels in the query string. The bundled nginx config does not log
query strings for `/api/`; keep it that way in front proxies.

## WebSocket

Text frames only, each one a JSON object tagged by `"type"`. A binary frame is
answered with `bad_message` and closes the socket (`1003`). Unknown extra fields
are ignored; unknown `type`s get `bad_message`. WebSocket-level ping/pong frames
are handled by the browser and the server and never reach your code.

### Client to server

```ts
export type SetupAction =
	| { type: 'setup'; action: 'place'; kind: PieceKind; row: number; col: number }
	| { type: 'setup'; action: 'remove'; row: number; col: number }
	| { type: 'setup'; action: 'clear' }
	| { type: 'setup'; action: 'random_fill' } // fills every empty cell of your half
	| { type: 'setup'; action: 'ready' }
	| { type: 'setup'; action: 'unready' };

export type ClientMessage =
	| { type: 'ping' }
	| SetupAction
	| { type: 'move'; from: Pos; to: Pos }
	| { type: 'resign' }
	/** Vote for another game. `vote: false` withdraws it. Only valid once the game is over. */
	| { type: 'rematch'; vote?: boolean };
```

- Only seat holders may send `setup`, `move`, `resign` and `rematch`; a
  spectator gets `not_a_player`. `ping` is allowed for everyone.
- Setup changes need the setup phase. Placing or clearing while ready fails with
  `already_ready`; send `unready` first. When both players are ready the server
  starts the game (random first player) on its own.
- `move` is checked against the rules core; use the `legal_moves` in your last
  `view` to offer only legal ones.
- Every accepted action produces a new `view` for every connection. A rejected
  action produces one `error` to the sender only and changes nothing.

### Server to client

```ts
export type ServerMessage =
	/** First frame on every connection. */
	| {
			type: 'welcome';
			role: Role;
			room: RoomSummary;
			view: PlayerView; // this connection's own redacted view
			deadline: Deadline | null;
			/** Only when the game is already over: the replayable record. */
			record?: GameRecord;
	  }
	/** Room facts changed: seats, names, presence, spectator count, votes, phase. */
	| { type: 'room'; room: RoomSummary }
	/** New game state after an accepted action, a timeout or a forfeit. */
	| {
			type: 'view';
			game: number; // same as RoomSummary.games; changes when a rematch starts
			view: PlayerView; // this connection's own redacted view
			/** The move just played (the same public report as `view.last_move`), if this update was a move. */
			report: MoveReport | null;
			deadline: Deadline | null;
	  }
	/** The game just ended. The view is the post-game one (every piece type shown). */
	| { type: 'game_over'; game: number; view: PlayerView; record: GameRecord; result: GameResult }
	| { type: 'error'; code: string; message: string }
	| { type: 'pong' };
```

Order of frames produced by one server step: `view`, then `game_over` (only if
the game just ended), then `room` (only if the room facts changed). The `view`
that ends a game is already the post-game one (`phase: 'over'`, every piece type
shown), and the `game_over` that follows repeats it together with the `record`
and `result`. A fresh game after a rematch arrives as a `view` with
`phase: 'setup'` and a higher `game` number, then a `room` with the votes
cleared.

Which frames each connection gets:

| Event | South / North | Spectators |
|-------|---------------|------------|
| connect | `welcome` | `welcome` |
| anything changes the room (join, leave, name, vote, phase, spectator count) | `room` | `room` |
| setup action, move, resign, timeout, forfeit, rematch start | own `view` | spectator `view` |
| game ends | own `game_over` | spectator `game_over` |

## Semantics

**Seats and tokens.** The creator picks a seat (or `random`); the joiner gets
the other one. The `token` identifies one participant and is the only
credential: keep it in `sessionStorage`/`localStorage` next to the room code and
never show it. Tokens are 192 random bits (48 hex characters), valid only for
their room, and die with the room.

**Reconnect.** A seat is held for its player when the socket drops
(`room.connected[seat]` turns false). Opening a new socket with the same token
restores the seat and returns a fresh `welcome` with the current view, so
nothing needs replaying. A second tab with the same token replaces the first
(`4409`; the replaced tab must not reconnect).

**Setup before the opponent arrives.** The creator can already place pieces
while `phase` is `waiting`; the game cannot start until both seats are ready.

**Turn timer.** Optional, chosen at room creation from `meta.timer_options`
(default off) and applied only to human games. It starts when play starts, gives
the player to move `timer_seconds`, and restarts for the other player after each
accepted move. The clock keeps running if the player is disconnected. When it
runs out the server ends the game: `result = { winner: <other player>, reason:
"timeout" }`. Each `view` carries `deadline` (`null` outside play or with no
timer); count down locally from the received `remaining_ms`, which avoids clock
skew. A move that arrives after the deadline loses the race and is answered with
`wrong_phase` (the game is already over).

**Abandonment.** If a seat holder stays disconnected for `limits.abandon_secs`
during play while the opponent is connected, the server ends the game as a
timeout loss for the missing player (`reason: "timeout"`). `room.abandon` shows
the countdown. If both players are disconnected nothing is forfeited; the room
is simply removed after `room_empty_secs`.

**Resign.** `resign` during play ends the game (`reason: "resigned"`).

**Rematch.** After `game_over`, each seat holder may send `rematch`. When both
have voted the server starts a fresh game in the same room: same seats, same
rules and timer, new random seed and first player. Spectators cannot vote.
Votes are visible to everyone in `room.rematch`.

**Spectators.** Read only; they get the redacted spectator view (no setup
layouts, no hidden piece types) and `viewer: null`. They may join at any time,
up to `limits.max_spectators` per room.

**Room lifetime.** A room is removed when nobody has been connected for
`room_empty_secs`, when nothing but pings has happened for `room_idle_secs`, or
when nobody ever connected to it within `room_unclaimed_secs` (a room created by
REST whose creator never opened the socket). Connected clients then get `error
room_expired` and close `4404`. Rooms live in
server memory only: a server restart ends every game (clients see `1001` or a
dropped socket, then `4404` on retry).

**Heartbeat.** The server sends WebSocket ping frames every
`ping_interval_secs`; browsers answer them automatically. A peer that sends
nothing (not even a pong) for `idle_timeout_secs` is closed with `4408`. The
JSON `ping`/`pong` is an optional application-level keepalive and round-trip
probe; it does not count as room activity.

**Names.** Control and invisible characters are stripped, whitespace is
collapsed, and the result is cut to `limits.max_name_chars` characters. An empty
name becomes `Player` (seats) or `Spectator`. Treat names as plain text.

## Errors and close codes

An `error` frame never closes the socket by itself; only the cases marked
**fatal** do.

| Code | Where | Meaning |
|------|-------|---------|
| `bad_message` | WS | Not valid JSON, unknown `type`/`action`, or a wrong field type. The fifth one on a connection closes it (`4400`, without another `error`). A binary frame is fatal at once (`1003`). |
| `bad_input` | WS | Well-formed but unusable: off-board cell, missing `kind`/`row`/`col`. |
| `too_large` | WS, fatal | Text frame over `max_message_bytes` (close `1009`). A frame far over the limit (4x, at least 1 KiB) is dropped by the transport with no `error` first. |
| `rate_limited` | WS | Message dropped: over the rate limit. 50 dropped messages in a row are fatal (`1008`); any accepted message resets the count. |
| `not_a_player` | WS | A spectator tried a player action. |
| `bad_token` | WS, fatal | Unknown token for this room (close `4401`). |
| `room_not_found` | WS, fatal | No such room (close `4404`). |
| `room_expired` | WS, fatal | The room was removed while connected (close `4404`). |
| `server_full` | WS, fatal | Connection limit reached (close `4503`). |
| core codes | WS | `wrong_phase`, `not_your_turn`, `already_ready`, `outside_your_half`, `cell_occupied`, `pool_empty`, `immovable_on_bridge_front`, `needs_mobile_piece`, `setup_incomplete`, `no_piece_there`, `not_your_piece`, `illegal_move`, `invalid_layout` (the same `EngineErrorCode`s as the WASM session). |
| `bad_request`, `bad_rules`, `bad_timer`, `bad_seat` | REST 400 | Invalid request body. |
| `room_not_found` | REST 404 | |
| `room_full`, `spectators_full` | REST 409 | |
| `server_full` | REST 503 | Room limit reached. |
| `too_large` | REST 413 | Body over 16 KiB. |

| Close | Reason string | Reconnect? |
|-------|---------------|------------|
| 1000 | normal | - |
| 1001 | going away (server shutting down) | yes, with backoff |
| 1003 | binary frames are not supported | no (bug) |
| 1008 | rate limit abuse | no |
| 1009 | message too big | no (bug) |
| 1013 | the server could not keep up with this connection (its outgoing queue overflowed) | yes, with backoff |
| 4400 | too many malformed messages | no (bug) |
| 4401 | bad token | no: forget the saved room |
| 4404 | room not found / expired | no: forget the saved room |
| 4408 | idle timeout | yes |
| 4409 | replaced by a newer connection with this token | no |
| 4503 | server at capacity | yes, after a pause |

For ordinary drops (network loss, `1001`, `1006`, `4408`) reconnect with
exponential backoff (1 s, 2 s, 4 s ... up to 15 s) using the same token.

## Limits

Defaults; the operator can change them with `FIELD_TACTICS_*` variables (see
`docs/DEPLOYMENT.md`) and `GET /api/meta` reports the live values.

| Limit | Default |
|-------|---------|
| Rooms | 200 |
| Spectators per room | 20 |
| Concurrent WebSocket connections | 1000 |
| Client WebSocket text frame | 4096 bytes |
| Message rate per connection | 10/s sustained, burst 30 |
| Name length | 24 characters |
| Ping interval / idle drop | 20 s / 60 s |
| Disconnected seat forfeits after | 300 s |
| Room closed when idle / when empty / never joined | 1800 s / 600 s / 120 s |
| Turn timer options | 30, 60, 120, 300 s (off by default) |

## Hidden information

Every game-state frame is built only from `Game::view(Some(seat))` for a
player and `Game::view(None)` for a spectator. The server never builds a
frame from the revealed view or the record while a game is running.

- Until `phase` is `over`, an enemy piece's `kind` is `null` in every frame to
  a player and to a spectator. Captured pieces are face-up in the capture banks
  by default (`rules.captured_enemy_visible`); when that rule is off, the
  other side's and every spectator's banks stay `null` as well.
- `view.setup.yours` (a player's placements and remaining pool) appears only for
  that player; the opponent sees `placed` counts and `ready` flags, and a
  spectator never sees `yours`.
- `record` (both layouts and every action) is sent only after the game is over,
  in `game_over`, and in `welcome` for a connection made after the game ended.
- Tokens, seeds and piece-id assignment inputs are never sent. A token is only
  ever returned by the REST call that issued it.
- The integration tests play a full game and assert all of this on every frame
  each seat and a spectator receive.

## Example exchange

Alice creates a room, Bob joins, both set up at random, Alice moves.

```text
POST /api/rooms        {"name":"Alice","seat":"south","timer_seconds":60}
 -> 201 {"code":"K7QXD","token":"9f2c...","seat":"south","room":{"code":"K7QXD","phase":"waiting",
         "names":{"south":"Alice","north":null},"connected":{"south":false,"north":false},
         "spectators":0,"rules":{...},"timer_seconds":60,"rematch":{"south":false,"north":false},
         "games":1,"abandon":null}}

WS  /api/rooms/K7QXD/ws?token=9f2c...        (Alice)
 <- {"type":"welcome","role":"south","room":{...},"view":{"phase":"setup","viewer":"south",...},"deadline":null}

POST /api/rooms/K7QXD/join   {"name":"Bob"}
 -> 200 {"token":"41ab...","seat":"north","room":{...,"phase":"setup"}}
 (Alice receives) <- {"type":"room","room":{... "names":{"south":"Alice","north":"Bob"} ...}}

WS  /api/rooms/K7QXD/ws?token=41ab...        (Bob)
 <- {"type":"welcome","role":"north",...}
 (Alice receives) <- {"type":"room","room":{... "connected":{"south":true,"north":true} ...}}

Alice -> {"type":"setup","action":"random_fill"}
Alice <- {"type":"view","game":1,"view":{...,"setup":{"placed":{"south":23,"north":0},"yours":{...}}},"report":null,"deadline":null}
Bob   <- {"type":"view","game":1,"view":{...,"setup":{"placed":{"south":23,"north":0},"yours":{"placements":[],...}}},...}
Alice -> {"type":"setup","action":"ready"}
Bob -> {"type":"setup","action":"random_fill"}   Bob -> {"type":"setup","action":"ready"}
both  <- {"type":"view","game":1,"view":{"phase":"play","turn":"north",...},"report":null,
          "deadline":{"player":"north","remaining_ms":60000}}
 (both also get a "room" frame: phase "play")

Bob -> {"type":"move","from":{"row":0,"col":0},"to":{"row":7,"col":5}}   (not a legal move)
Bob   <- {"type":"error","code":"<a core code such as illegal_move>","message":"..."}   (rejected: nothing else changes)

Bob -> {"type":"move","from":{"row":2,"col":1},"to":{"row":3,"col":1}}   (one of the view's legal_moves)
both  <- {"type":"view","game":1,"view":{"turn":"south",...},"report":{"mover":"north","piece_id":31,
          "from":{"row":2,"col":1},"to":{"row":3,"col":1},"combat":null},
          "deadline":{"player":"south","remaining_ms":60000}}

Alice -> {"type":"resign"}
both  <- {"type":"view","game":1,"view":{"phase":"over",...every kind shown...},"report":null,"deadline":null}
both  <- {"type":"game_over","game":1,"view":{...},"record":{...},"result":{"winner":"north","reason":"resigned"}}
both  <- {"type":"room","room":{... "phase":"over" ...}}

Alice -> {"type":"rematch"}      both <- {"type":"room","room":{... "rematch":{"south":true,"north":false} ...}}
Bob   -> {"type":"rematch"}      both <- {"type":"view","game":2,"view":{"phase":"setup",...},"report":null,"deadline":null}
                                 both <- {"type":"room","room":{... "games":2,"phase":"setup","rematch":{...false} ...}}
```

## Client notes

- Keep `{ code, token, seat }` in storage; on page load, `GET /api/rooms/{code}`
  (404 means forget it) and open the WebSocket with the saved token.
- Drive the UI from `view` / `game_over`; use `room` for names, presence,
  spectators, votes and the abandon countdown. Do not try to guess state from
  your own actions: wait for the `view`.
- Show the capture banks from `view.captured` as given; the server already
  hides them when the rule says so.
- Seals and any other private notes are client-only and are never sent.
- Pings are optional; if you send them, every 25 s is plenty.
