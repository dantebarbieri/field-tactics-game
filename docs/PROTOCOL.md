# Field Tactics online protocol

This is the contract between the browser client and `field-tactics-server`.
The server is authoritative: it owns the game, validates every action with
the rules core and tells each connection only what that connection may know.
Clients never compute game state; they render the `view` they are given.

A room plays one of two games, fixed when it is created: Field Tactics (the
original, `variant: "field_tactics"`, the default) or classic Stratego
(`variant: "stratego"`). Both use the same messages; only the piece names, the
board and the rules object differ. See [Variants](#variants).

Everything is JSON. REST lives under `/api` below the site's own address
(nginx proxies `/api/` to the backend, WebSockets included). Browsers ask for
`/stratego/api/...`; the public proxy removes `/stratego`, so the routes here
are the ones the server sees. All game types
(`PlayerView`, `MoveReport`, `GameRecord`, `GameResult`, `RuleSet`, `Pos`, ...)
are exactly the JSON the WASM session already produces; the TypeScript
mirrors live in `frontend/src/lib/engine/types.ts` and are imported below.

Contents: [Types](#types) - [REST](#rest) - [WebSocket](#websocket) -
[Semantics](#semantics) - [Variants](#variants) -
[Errors and close codes](#errors-and-close-codes) -
[Limits](#limits) - [Hidden information](#hidden-information) -
[Example exchange](#example-exchange) - [Client notes](#client-notes)

## Types

```ts
import type {
	Variant, // 'field_tactics' | 'stratego'
	Player, // 'south' | 'north'
	Pos, // { row, col }: 8 rows x 6 cols (Field Tactics) or 10 x 10 (Stratego)
	Move, // { from: Pos, to: Pos }
	PieceKind, // DsKind ('general' | ... | 'mine' | 'flag') | StKind ('st_marshal' | ... | 'st_flag')
	RuleSet, // Field Tactics rules
	StrategoRuleSet, // { idle_plies_draw: number | null }
	AnyRuleSet, // RuleSet | StrategoRuleSet
	PlayerView, // carries `variant`
	MoveReport, // Stratego reports also carry `revealed`
	GameRecord, // carries `variant`
	GameResult
} from '#lib/engine/types.ts';

/** Who a connection is. */
export type Role = Player | 'spectator';

/** `waiting` = a seat is still empty; the other three mirror the game phase. */
export type RoomPhase = 'waiting' | 'setup' | 'play' | 'over';

export type SeatChoice = Player | 'random';

/** Public facts about a room. Safe to show to anyone who has the code. Never holds tokens. */
export interface RoomSummary {
	code: string; // 5 characters, upper case
	/** Which game the room plays. Fixed at creation; a rematch keeps it. */
	variant: Variant;
	phase: RoomPhase;
	/** `null` while the seat is empty. Plain text: never render as HTML. */
	names: { south: string | null; north: string | null };
	/** Whether the seat holder has a live socket right now. */
	connected: { south: boolean; north: boolean };
	/**
	 * Seats held by a server bot, with its difficulty. Absent when the room
	 * has no bot. A bot seat is always connected and always votes for a
	 * rematch.
	 */
	bots?: { south: Difficulty | null; north: Difficulty | null };
	/**
	 * Present and 	rue when the room was created with beginner hints:
	 * clients show each hidden piece's possible kinds, worked out from public
	 * information only. Absent otherwise. Hint rooms are never rated.
	 */
	hints?: boolean;
	/** Spectators with a live socket. */
	spectators: number;
	/**
	 * Rules the room was created with, complete (defaults filled in): a
	 * `RuleSet` for 'field_tactics', a `StrategoRuleSet` for 'stratego'. They
	 * never change; a rematch reuses them. Read `variant` to tell which.
	 */
	rules: AnyRuleSet;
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

/** Server bot strength, weakest first. */
export type Difficulty = 'recruit' | 'sergeant' | 'commander' | 'general';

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
	/** The games a room can play: the allowed values of `CreateRoomRequest.variant`. */
	variants: Variant[]; // ['field_tactics', 'stratego']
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
	/** Present only when the server signs players in (see Shared accounts below). */
	accounts?: { public_url: string }; // e.g. "https://games.danteb.com"; browsers use their own address
}
```

### Shared accounts

A server started with `ACCOUNTS_INTERNAL_URL` signs players in with the shared
`danteb` accounts; `GET /api/meta` then carries `accounts.public_url`. Without
it nothing below applies and play is anonymous exactly as described elsewhere.

- Casual seats need no account. `POST /api/rooms`, `POST /api/rooms/{code}/join`
  and `POST /api/party/{party_id}` all follow the same rule:
  - **No `Authorization` header:** an anonymous seat. It takes the name in the
    request (cleaned like any name), and the response has a `token` for the
    WebSocket (`?token=`), good for that seat in that room only.
  - **`Authorization: Bearer <game access token>`** (from the accounts client's
    `getToken("game")`): the seat belongs to the account and takes its name. The
    response has **no** `token`, only that account can come back to the seat,
    and joining a room the account already sits in returns that same seat.
  - **A header that does not check out** (invalid, expired, empty, for another
    game): `401 sign_in_required`, never an anonymous seat.
  - **A header the server cannot check now** (it is reconnecting to accounts, or
    does not have the signing key yet): `503 accounts_unavailable`. That says
    nothing about the player: ask again shortly, and do not send them to sign in.
- Rated games, the accounts queue, `GET /api/me/rooms` and
  `POST /api/history/local` need an account. A room the queue made has both
  seats reserved for the matched players, so joining it any other way is
  `409 room_full`. Spectating needs no account.
- A game with an anonymous seat is not opened as a match with accounts. In
  accounts history, which only covers games with a full-account seat, that seat
  is reported as `anonymous`.
- The WebSocket of an account seat is opened **without** `?token=`, and its
  first frame must be `{ "type": "Hello", "token": "<game access token>" }`
  within five seconds. Anything else, an invalid token, or a token for an
  account without a seat in the room closes the socket with `4401`
  (`sign_in_required`). A token the server cannot check now closes it with
  `1013` (`accounts_unavailable`); players already connected stay connected.
  Send a fresh `Hello` on every reconnect. A connection
  whose accounts session is revoked is closed with `4401` too.
- `GET /api/me/rooms` (Bearer) returns `{ rooms: { seat: Player; room: RoomSummary }[] }`:
  the rooms the account holds a seat in, so a game can be picked up from
  another tab or device. `404` on a server without accounts.
- Private rooms are casual (pools `stratego:casual`, `fieldtactics:casual`).
  Rated games come from the accounts service's realtime queue (pools
  `stratego:1v1`, `fieldtactics:1v1`) and never have a bot seat (the server
  declines a rated queue room with one): the server makes the room, both
  players find it in `/api/me/rooms` (and in the accounts client's game list),
  and until the accounts service confirms the match every action is refused
  with `match_starting`.
- Finished games are reported to the accounts service. While it is
  unreachable, timeout and abandonment forfeits are withheld (the clock waits)
  rather than applied without a record.

### `POST /api/rooms` - create a room (and take a seat)

```ts
export interface CreateRoomRequest {
	name: string;
	seat?: SeatChoice; // default 'random'
	/** Which game to play; absent = 'field_tactics'. Anything else is `400 bad_input`. */
	variant?: Variant;
	/**
	 * Missing fields take the chosen variant's defaults; fields that variant
	 * does not have are ignored. Parsed per `variant`.
	 */
	rules?: Partial<AnyRuleSet>;
	timer_seconds?: number | null; // null/absent = no timer; else one of Meta.timer_options
	/**
	 * Seat a server bot of this difficulty in the other seat. The room is
	 * then full; the bot plays under the same rules and timers as a human.
	 */
	bot?: Difficulty;
	/**
	 * Turn on beginner hints for every game in the room (see
	 * RoomSummary.hints). Fixed for the room's lifetime; hint games are
	 * unrated.
	 */
	hints?: boolean;
	/**
	 * `true` is always refused (`400 bad_rated`): private rooms and games
	 * against bots are never rated. Bots have ratings to compare against,
	 * but a human never wins or loses points to one.
	 */
	rated?: boolean;
}
export interface CreateRoomResponse {
	code: string;
	token?: string; // secret; keep it to reconnect. Absent for an account's seat
	seat: Player; // the seat you got (resolves 'random')
	room: RoomSummary;
}
```

`201` on success. Errors: `400 bad_request` (not JSON / wrong field types, for
example a `variant` that is not a string), `400 bad_input` (`variant` is a
string but not one of `Meta.variants`), `400 bad_rules` (`rules` is invalid for
that variant), `400 bad_timer` (not in `timer_options`),
`400 bad_seat`, `400 bad_bot` (`bot` is not a difficulty), `400 bad_rated`
(`rated: true`; only the accounts queue makes rated games),
`503 server_full` (room limit reached).

A room with a bot is otherwise an ordinary room: spectators may watch, the
bot's moves arrive as `view` frames, and a game in progress survives a
restart (the bot is rebuilt from the game record and plays the same moves it
would have). With accounts on, the bot plays under its bot account from
`bots.json`; without one it is named after its difficulty.

### `POST /api/rooms/{code}/join` - take the empty seat

```ts
export interface JoinRequest {
	name: string;
}
export interface JoinResponse {
	token?: string; // absent for an account's seat
	seat: Player; // always the seat the creator did not take
	room: RoomSummary;
}
```

`200`. Errors: `404 room_not_found`, `409 room_full` (both seats are taken, or
reserved for matched players: the client may offer to spectate instead),
`400 bad_request`.

### `POST /api/party/{party_id}` - open a party link

A party link is `/stratego/party/{party_id}` on the site, with a random UUID as the id.
The first caller gets a new room; everyone after that joins the same one.

```ts
export interface PartyRequest {
	player_name: string;
	/** Which game to play. Used only when this call creates the room; absent = 'field_tactics'. */
	variant?: Variant;
}
export interface PartyResponse extends JoinResponse {
	room_code: string;
	created: boolean; // this call made the room
}
```

`200`. A new room has the defaults of `POST /api/rooms`: random seat, default
rules, no timer, no hints. Party games are never rated. Lookup and
creation are atomic. The link leads to the room for as long as the room lives,
across restarts too; after that the same link makes a new room. A player who
disconnects in the lobby keeps the seat for as long as the room lives, which is
at least `room_empty_secs`: a party room is exempt from `room_unclaimed_secs`.
The site sends a player whose waiting room has closed through the link again.

No account is needed. Seats with and without one work as in any other casual
room (see [Shared accounts](#shared-accounts)); an anonymous seat takes
`player_name`. The same room can also be joined by its code.

Errors: `400 bad_party` (not a hyphenated UUID), and those of creating and
joining. When the party's room exists but refuses the caller (`409 room_full`),
the error also carries its `room_code`, so the client can offer to watch.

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
Use it to check whether a saved room still exists before reconnecting. A room
whose game the server kept but could not restore after a restart answers
`410 game_unrecoverable` ("This game couldn't be restored"); its code is never
handed out again by that server run.

### `GET /api/replays/{local_ref}` - replay of a finished game

Only on a server that keeps games (`STATE_DIR` set). `local_ref` is the
32-character id in `game_over.local_ref` (and `welcome.local_ref` once the game
is over); the same id as a hyphenated UUID, which is how accounts knows the game
and links it, works too. `200` with the replay bundle (JSON, immutable, cacheable) for a
finished game; `404 replay_not_found` for a game still in progress, an abandoned
or unknown one, and on a server without storage, so a replay never shows a game
being played. When any human seat held an account (full or guest), the request
needs `Authorization: Bearer <game token>` of one of those accounts; anyone else
gets the same `404` (or `503 accounts_unavailable` when the token cannot be
checked now), and is not sent the `local_ref`: a client then replays the
`record` it was given. Games with only anonymous seats stay readable by id. The
page `/stratego/replay/{local_ref}` (and the older `/replay?ref=`) shows it; accounts
history links there.

Finished games with a full-account seat are also reported to accounts history
(`PUT /internal/v1/history/{local_ref}`, staged in the same transaction as the
final action; see the game-accounts `docs/history.md`). A mutual annihilation
is reported as `loss` for both seats (sharing place 1); a resignation or
timeout is the loser's `forfeit` and the winner's `opponent_forfeit`; a room
that expires mid-game is `abandoned` with no replay.

The bundle:

```ts
interface ReplayBundle {
	replay_format: 1;
	game: 'stratego';
	variant: Variant;
	rules_rev: number; // the engine's rules revision when the game was played
	engine_build: string;
	seed: string; // u64 as a decimal string
	header: {
		seats: { seat: Player; display_name: string | null; symbol: 'S' | 'N' }[];
		config: { variant: Variant; rules: object; seed: string; timer_seconds: number | null; game_no: number };
		room_code: string;
		outcome: GameResult | null;
	};
	record: GameRecord; // the same record as `game_over.record`
	/** Step 0 is the start position ("Start"); step n is after the n-th action. */
	steps: { idx: number; actor_seat: Player | null; action: object | null; label: string; view_after: PlayerView }[];
}
```

`view_after` is the post-game (fully revealed) view at that point. The site's
`/replay` page plays a bundle or a bare `GameRecord` step by step.

### Shared replays

Any one seated player with an account, saved or guest, can turn a finished game of
either variant into a public link, also one that was played in the browser and then
sent to the history (`POST /api/history/local`). The contract for every game is
`docs/replay-links.md` in game-accounts.

| | Who | Answer |
| --- | --- | --- |
| `GET`, `POST`, `DELETE /api/replays/{local_ref}/share` | a player with an account | reads, turns on or turns off this player's link: `{"url": "/shared/<token>"}` or `{"url": null}` |
| `GET /api/shares` | anyone signed in | their links: `{"shares": {"<local_ref as a UUID>": "/shared/<token>"}}` |
| `GET /api/shared/{token}` | anyone | the public copy, as JSON |

- Everyone who may not share gets `404 replay_not_found`, as for a game that does
  not exist: also for a live or abandoned game and a game nobody had an account in.
  `503 accounts_unavailable` while tokens cannot be checked.
- The public copy answers `404 not_shared` for every token that does not work, and
  `422 replay_unreadable` when this version cannot read the stored game. Whether the
  game is over is checked again every time a link is opened.
- One address may change 120 links and open 300 shared replays in 10 minutes, then
  gets `429 too_many_requests`.

The public copy has the bundle's layout, so the same viewer plays it, but it is
built field by field in `field-tactics-server/src/shared.rs`. No text is taken from
the stored replay, because a browser may have written it: names come from the seats,
labels are made again from the moves, and everything else is one of a fixed set of names.

```ts
interface PublicReplay {
	replay_format: 1;
	game: 'stratego';
	variant: Variant;
	rules_rev: number;
	engine_build: string;
	shared_by: Player; // the seat of whoever made the link
	header: {
		/** The sharer's and the bots' names; anyone else is "Player 1" or "Player 2". */
		seats: { seat: Player; display_name: string; symbol: 'S' | 'N'; bot?: Difficulty }[];
		outcome: GameResult;
	};
	record: GameRecord;
	steps: { idx: number; actor_seat: Player | null; label: string; view_after: PlayerView }[];
}
```

It has no room code, seed, game number, turn timer, party, pool, rating or account.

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
	/** `kind` is the wire name of a piece of the room's own game (see Variants); the server parses it. */
	| { type: 'setup'; action: 'place'; kind: string; row: number; col: number }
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
  starts the game on its own (Field Tactics: random first player; Stratego:
  South, the red army, always moves first).
- `move` is checked against the rules core; use the `legal_moves` in your last
  `view` to offer only legal ones.
- Cells are sent as plain numbers and checked by the room's game: a row or
  column outside its board (including negative or huge numbers) is `bad_input`,
  never a disconnect.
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
			view: PlayerView; // this connection's own redacted view (`view.variant` = the room's variant)
			deadline: Deadline | null;
			/**
			 * Every move of the current game so far, oldest first, as the same
			 * public reports iew frames carry (empty in setup). Lets a client
			 * that reconnects rebuild its move log.
			 */
			history: MoveReport[];
			/** Only when the game is already over: the replayable record. */
			record?: GameRecord; // has `variant`
			/** Only when the game is over and the server would show you its replay: `GET /api/replays/{local_ref}`. */
			local_ref?: string;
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
	| {
			type: 'game_over';
			game: number;
			view: PlayerView;
			record: GameRecord;
			result: GameResult;
			/** When the server would show you its replay: `GET /api/replays/{local_ref}`. */
			local_ref?: string;
	  }
	| { type: 'error'; code: string; message: string }
	/** The server is briefly paused for an update; ction (if any) was refused unplayed. */
	| { type: 'paused'; retry_after_ms: number; action?: ClientMessage }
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
variant, rules and timer, and a new random seed (Field Tactics also draws a new
random first player; Stratego always lets South move first). Spectators cannot
vote. Votes are visible to everyone in `room.rematch`.

**Spectators.** Read only; they get the redacted spectator view (no setup
layouts, no hidden piece types) and `viewer: null`. They may join at any time,
up to `limits.max_spectators` per room.

**Room lifetime.** A room is removed when nobody has been connected for
`room_empty_secs`, when nothing but pings has happened for `room_idle_secs`, or
when nobody ever connected to it within `room_unclaimed_secs` (a room created by
REST whose creator never opened the socket). Connected clients then get `error
room_expired` and close `4404`.

**Restarts.** Without `STATE_DIR` rooms live in server memory only: a restart
ends every game (clients see `1001` or a dropped socket, then `4404` on retry).
With it, every accepted setup action, move, resignation and timeout is written
to the server's game log before anyone is told about it (if the write fails the
sender gets `error storage_failed` and nothing changes). On a restart the
server closes sockets with `error server_updating` ("Server updating, back in
about a minute") and close `1012`, then replays each unfinished game from its
log and checks it reaches exactly the logged state. Clients reconnect with the
same token as for any drop and get a `welcome` with the same view. Seats start
disconnected, the room-empty clock (`room_empty_secs`) starts again, and the
player on turn gets a full turn clock. A game whose log no longer replays is not
guessed at: its room answers `410` / `error game_unrecoverable` (close `4410`).
Rooms whose game had already ended are not brought back (their replay is kept).

**Update pause.** Just before a deploy the operator may pause the server for
up to 120 s (see DEPLOYMENT.md). While paused, POST /api/rooms, join and
spectate answer 503 updating, and every WebSocket action is refused before
anything is written with { type: 'paused', retry_after_ms, action }, where
ction echoes the refused message. Every connection also gets one paused
frame (without ction) when the pause starts. Show "Updating…", hold the
refused action and any new ones, and send them again in order after

etry_after_ms (250 ms to 2 s; a still-paused server refuses them again).
Turn, abandon and room-expiry clocks stop for the pause and resume with the
time they had left: when it ends every connection gets a fresh 
oom and
iew with new deadline/bandon values, and the client sends what it
held at once. Spectating and reconnecting still work during a pause.

**Heartbeat.** The server sends WebSocket ping frames every
`ping_interval_secs`; browsers answer them automatically. A peer that sends
nothing (not even a pong) for `idle_timeout_secs` is closed with `4408`. The
JSON `ping`/`pong` is an optional application-level keepalive and round-trip
probe; it does not count as room activity.

**Names.** Control and invisible characters are stripped, whitespace is
collapsed, and the result is cut to `limits.max_name_chars` characters. An empty
name becomes `Player` (seats) or `Spectator`. Treat names as plain text.

## Variants

A room plays exactly one game, chosen by `CreateRoomRequest.variant` when it is
created and reported as `RoomSummary.variant` (and as `variant` inside every
`view`, `PlayerView` and `GameRecord`, so a view can be rendered without the
room summary). It never changes, and a rematch keeps it. Absent `variant` means
`field_tactics`, so a client that predates the field keeps working. Everything
else in this document (frames, setup flow, timer, reconnect, spectators,
redaction) is the same for both games.

| | `field_tactics` (default) | `stratego` (classic, 1999 rules) |
|-|---------------------------|----------------------------------|
| Board | 8 rows x 6 columns, river with two bridges | 10 x 10 with two 2x2 lakes (rows 4-5, columns 2-3 and 6-7); lake squares are on the grid but nothing may enter them |
| Pieces a side | 23 | 40 (`view.setup.yours.pool` lists what is left to place) |
| Setup half | South rows 4-7, North rows 0-3 | South rows 6-9, North rows 0-3 |
| First mover | random each game | South (the red army) |
| Piece names | `general`, `lt_general`, ..., `mine`, `flag` | `st_marshal`, `st_general`, `st_colonel`, `st_major`, `st_captain`, `st_lieutenant`, `st_sergeant`, `st_miner`, `st_scout`, `st_spy`, `st_bomb`, `st_flag` |
| `rules` | `RuleSet` | `StrategoRuleSet = { idle_plies_draw: number \| null }` |
| `MoveReport` | no piece names | adds `revealed` (below) |
| Extra view fields | `your_flag`, `rules.captured_enemy_visible` | `repeat_banned` (moves barred by the three-in-a-row rule) |
| End reasons | `headquarters_entered`, `no_pieces`, `no_moves`, `idle_limit`, `mutual_annihilation`, `resigned`, `timeout` | `flag_captured`, `no_moves`, `idle_limit`, `resigned`, `timeout` |

**Rules.** `rules` in a create request is read by the room's variant; missing
fields take that variant's defaults and fields it does not have are ignored
(so Field Tactics options sent to a Stratego room are dropped, not an error).
The summary always echoes the complete rules in force. Stratego has one option,
off by default: `idle_plies_draw`, the number of plies without a fight after
which the game is a draw (default `null`, which means no automatic draw as in
the Hasbro 1999 edition; `0` is `400 bad_rules`). Field Tactics keeps its own
default of 200.

**Piece names.** A `setup` `place` carries the piece as a plain string. The room
parses it as one of *its own* game's names, so a Field Tactics name in a
Stratego room (`flag`, `spy`, ...) and a Stratego name in a Field Tactics room
(`st_scout`) are both refused, exactly like a name that exists nowhere
(`dragon`, an empty string, different capitalization): `error` with code
`bad_input` and a short message; nothing changes and the socket stays open. An
unknown name is no longer a malformed message (`bad_message`), because the
protocol layer does not know which names a room allows.

**Board checks.** Rows and columns are accepted as any JSON integer; the room's
game decides whether the cell exists on its board. Off the board (row 8 in Field
Tactics, row 10 in Stratego, a negative number, a number that does not fit a
byte) is `bad_input`. A cell on the board but not in your half is
`outside_your_half`; lake squares are in nobody's half, so placing there is
`outside_your_half` too, and moving into one is `illegal_move`.

**Stratego `MoveReport.revealed`.** In Stratego a fight shows both pieces' types
to everyone, and a Scout that moves more than one square shows its own:

```ts
export interface RevealedPiece {
	id: number;
	owner: Player;
	kind: StKind; // always a name, never null
}
// MoveReport (Stratego): { mover, piece_id, from, to, combat, revealed: RevealedPiece[] }
```

`revealed` is `[]` for a quiet move and holds at most the two pieces that took
part in the move (the attacker and, in a fight, the defender). It is **public**:
both players and every spectator receive the same list, in `report`,
`view.last_move` and `view.prior_move`, and it is the only place a Stratego
piece's type appears before the game ends besides your own pieces and your own
setup. The piece is hidden again afterwards (it is `kind: null` on the board
from the other side's point of view) and `id` stays the same, so a client may
remember what it was told. Field Tactics reports never carry `revealed` or any
`kind`.

Captured pieces: Field Tactics shows them face-up unless
`rules.captured_enemy_visible` is off; Stratego has no such option and the
banks are always face-up.

**Records.** `game_over.record` (and `welcome.record`) is the variant's
`GameRecord`: `{ variant, rules, first, layouts, actions }`. Parse it by
`variant` (a record without one is Field Tactics). Stratego layouts hold 40
entries a side.

## Errors and close codes

An `error` frame never closes the socket by itself; only the cases marked
**fatal** do.

| Code | Where | Meaning |
|------|-------|---------|
| `bad_message` | WS | Not valid JSON, unknown `type`/`action`, or a wrong field type. The fifth one on a connection closes it (`4400`, without another `error`). A binary frame is fatal at once (`1003`). |
| `bad_input` | WS | Well-formed but unusable: a cell off the board (this includes negative or huge numbers), a piece name the room's game does not have (including the other game's names), missing `kind`/`row`/`col`. The `message` says which. |
| `too_large` | WS, fatal | Text frame over `max_message_bytes` (close `1009`). A frame far over the limit (4x, at least 1 KiB) is dropped by the transport with no `error` first. |
| `rate_limited` | WS | Message dropped: over the rate limit. 50 dropped messages in a row are fatal (`1008`); any accepted message resets the count. |
| `not_a_player` | WS | A spectator tried a player action. |
| `match_starting` | WS | A rated room whose match the accounts service has not confirmed yet. Try again shortly. |
| `sign_in_required` | WS, fatal | Accounts on: no valid `Hello` first frame, or that account has no seat here (close `4401`). |
| `bad_token` | WS, fatal | Unknown token for this room (close `4401`). |
| `room_not_found` | WS, fatal | No such room (close `4404`). |
| `room_expired` | WS, fatal | The room was removed while connected (close `4404`). |
| `server_full` | WS, fatal | Connection limit reached (close `4503`). |
| `server_updating` | WS, fatal | The server is restarting and will restore the game (close `1012`). |
| `game_unrecoverable` | WS, fatal | The game was stored but could not be restored after a restart (close `4410`). |
| `storage_failed` | WS | The action could not be written to the game log; it was not played. Try again. |
| `paused` (frame type) | WS | Not an `error`: the server is paused for an update and did not play the echoed `action`. Resend it after `retry_after_ms`. |
| `updating` | REST 503 | Room creation or join during an update pause. Try again shortly. |
| `sign_in_required` | REST 401 | Accounts on: an `Authorization` header that does not check out, or none where an account is needed. |
| `accounts_unavailable` | REST 503; WS, fatal | Accounts on, but the server cannot check tokens now (close `1013`). Try again shortly. |
| core codes | WS | `wrong_phase`, `not_your_turn`, `already_ready`, `outside_your_half`, `cell_occupied`, `pool_empty`, `no_piece_there`, `not_your_piece`, `illegal_move`, `repeated_move`, `setup_incomplete`, `invalid_layout` (both games), plus `immovable_on_bridge_front` and `needs_mobile_piece` (Field Tactics only). `repeated_move` (Stratego only) means the same piece may not move back and forth between the same two squares three turns in a row; `view.repeat_banned` lists those moves in advance. The codes are the same `EngineErrorCode`s as the WASM session; the core's off-board and unknown-piece errors are reported as `bad_input` on the wire. |
| `bad_request`, `bad_rules`, `bad_timer`, `bad_seat` | REST 400 | Invalid request body. |
| `bad_party` | REST 400 | The party id is not a hyphenated UUID. |
| `bad_input` | REST 400 | `variant` is not one of `Meta.variants`. |
| `room_not_found`, `replay_not_found`, `not_shared` | REST 404 | |
| `replay_unreadable` | REST 422 | A shared replay from another version of the game. |
| `too_many_requests` | REST 429 | Too many replay links changed or opened, or too many requests at once. |
| `game_unrecoverable` | REST 410 | The stored game could not be restored. |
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
| 1012 | server updating (games are kept and come back) | yes, with backoff |
| 1013 | the server could not keep up with this connection (its outgoing queue overflowed), or cannot check a sign-in now (`accounts_unavailable`) | yes, with backoff |
| 4400 | too many malformed messages | no (bug) |
| 4401 | bad token, or (accounts) sign-in required / session revoked | no. After `bad_token`, forget the saved room. Otherwise it was an account's seat, and the account still holds it: keep it and ask the player to sign in |
| 4404 | room not found / expired | no: forget the saved room |
| 4408 | idle timeout | yes |
| 4409 | replaced by a newer connection with this token | no |
| 4410 | game unrecoverable | no: forget the saved room |
| 4503 | server at capacity | yes, after a pause |

For ordinary drops (network loss, `1001`, `1006`, `1012`, `4408`) reconnect with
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

Every game-state frame is built only from `AnyGame::view(Some(seat))` for a
player and `AnyGame::view(None)` for a spectator (the same redaction rules for
both variants). The server never builds a frame from the revealed view or the
record while a game is running.

- Until `phase` is `over`, an enemy piece's `kind` is `null` in every frame to
  a player and to a spectator. Captured pieces are face-up in the capture banks
  by default (`rules.captured_enemy_visible`); when that rule is off, the
  other side's and every spectator's banks stay `null` as well. Stratego banks
  are always face-up.
- **Stratego exception, by design:** `MoveReport.revealed` names the pieces a
  fight (or a Scout's long move) made public. It is the same for both players
  and spectators and appears in `report`, `view.last_move` and
  `view.prior_move`. Nothing else names an enemy piece's type.
- `view.setup.yours` (a player's placements and remaining pool) appears only for
  that player; the opponent sees `placed` counts and `ready` flags, and a
  spectator never sees `yours`.
- `record` (both layouts and every action) is sent only after the game is over,
  in `game_over`, and in `welcome` for a connection made after the game ended.
- Tokens, seeds and piece-id assignment inputs are never sent. A token is only
  ever returned by the REST call that issued it.
- The integration tests play full games of both variants and assert all of this
  on every frame each seat and a spectator receive.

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

### The same flow in a Stratego room

```text
POST /api/rooms   {"name":"Alice","seat":"north","variant":"stratego","rules":{"idle_plies_draw":200}}
 -> 201 {"code":"M3PZT","token":"...","seat":"north","room":{"code":"M3PZT","variant":"stratego",
         "rules":{"idle_plies_draw":200},"phase":"waiting",...}}

Alice -> {"type":"setup","action":"place","kind":"st_scout","row":2,"col":0}      accepted: a view with the placement
Alice -> {"type":"setup","action":"place","kind":"flag","row":2,"col":1}
Alice <- {"type":"error","code":"bad_input","message":"there is no such piece type in this game"}
Alice -> {"type":"setup","action":"place","kind":"st_scout","row":10,"col":0}
Alice <- {"type":"error","code":"bad_input","message":"that cell is off the board"}

(both ready) both <- {"type":"view","game":1,"view":{"variant":"stratego","phase":"play","turn":"south",
                      "pieces":[...80 entries; the enemy ones have "kind":null...]},"report":null,"deadline":null}

South -> {"type":"move","from":{"row":6,"col":4},"to":{"row":5,"col":4}}
both  <- {"type":"view","game":1,"view":{...},"report":{"mover":"south","piece_id":17,"from":{...},"to":{...},
          "combat":null,"revealed":[]},"deadline":null}

(later, a fight) both players and spectators <- "report":{"mover":"north","piece_id":61,...,
          "combat":{"attacker":{"id":61,"owner":"north"},"defender":{"id":9,"owner":"south"},"outcome":"defender_wins"},
          "revealed":[{"id":61,"owner":"north","kind":"st_captain"},{"id":9,"owner":"south","kind":"st_major"}]}

(game ends) both <- {"type":"game_over","game":1,"view":{"variant":"stratego","phase":"over",...every kind shown...},
                     "record":{"variant":"stratego","rules":{...},"first":"south","layouts":{...},"actions":[...]},
                     "result":{"winner":"south","reason":"flag_captured"}}
```

## Client notes

- Branch on `room.variant` (or `view.variant`) for the board size, piece names
  and rules; the transport is identical. Offer only the variant's piece names in
  setup: the server rejects any other with `bad_input`.
- Keep `{ code, token, seat }` in storage; on page load, `GET /api/rooms/{code}`
  (404 means forget it) and open the WebSocket with the saved token. An
  account's seat has no token: keep it while the player is signed out, and ask
  them to sign in.
- Drive the UI from `view` / `game_over`; use `room` for names, presence,
  spectators, votes and the abandon countdown. Do not try to guess state from
  your own actions: wait for the `view`.
- Show the capture banks from `view.captured` as given; the server already
  hides them when the rule says so.
- In Stratego, `revealed` entries are public facts: a client may remember "piece
  id N of owner O is kind K" for the rest of the game, since piece ids never
  change. The server only repeats them for the two most recent moves
  (`last_move`, `prior_move`), so keep what you are told.
- Seals and any other private notes are client-only and are never sent.
- Pings are optional; if you send them, every 25 s is plenty.
