# Field Tactics - rules decisions

This is the single reference for which rules the engine implements and how sure
we are of each one. Engine tests refer to these ids. The wording is ours; no
rulebook or wiki text is reproduced.

## How to read the status column

| Status | Meaning |
|--------|---------|
| **Chart** | Taken from the in-game combat chart the project owner supplied (the DS game's own chart, shown on its "Easy" setting). Highest-trust source. The screenshot itself is not stored in this repository. |
| **Confirmed** | Stated by the project owner. |
| **Default** | We chose it because nothing better is known. Exposed as a `RuleSet` option where it matters, so it is a one-line change. |
| **UNRESOLVED** | The owner has not settled it. The engine supports the plausible alternatives behind `RuleSet` options and the build reports `rules_status: "unconfirmed"` until these are closed. |

Sources considered and how they were used:

- The owner's 2019 p5.js draft (archived repo): geometry and movement ideas only. It never had a turn loop or win check.
- A community wiki page (machine translated): used to corroborate; it contradicts itself in two table cells, so it is not a table source.
- Western Stratego and Gunjin Shogi: lineage only. They differ in board, roster, terrain, win condition, piece set and the Spy rule, so none of their rules are borrowed.
- Two video links were only checked for titles and descriptions (the footage was not watched); they match the DS game as the target. No footage or sprites are reused.

Coordinates are `(row, col)`, row 0 at the top. South sits at the bottom (rows 4-7) and moves toward row 0; North sits at the top (rows 0-3).

## Board, pieces and setup

| Id | Rule | Status |
|----|------|--------|
| R1 | Each side has 23 pieces: General, Lieutenant General, Major General, Colonel, Lieutenant Colonel, Major (one each); Captain, First Lieutenant, Second Lieutenant (two each); Airplane x2, Tank x2, Cavalry x1, Engineer x2, Spy x1, Mine x2, Flag x1. | Default (owner accepted the roster in bulk) |
| R1a | The last piece is called **Flag**. | Confirmed |
| R2 | 8 rows by 6 columns. The top and bottom rows have 5 cells because each headquarters (HQ) occupies two columns (2 and 3). 46 cells in total. A river between rows 3 and 4 is crossable only on columns 1 and 4 (the two bridges). The HQ touches the cell beside it on each side and the cells in front of it in both of its columns. | Default (from the 2019 draft and wiki, no owner objection) |
| R3 | Setup is by the player: pick pieces from a pool and place them in your own half; a **random fill** button places whatever is left; placing nothing gives a fully random setup. The board starts completely full (46 pieces on 46 cells). | Confirmed |
| R3a | Mines and the Flag may not start on the four cells next to the bridges, `(3,1) (3,4) (4,1) (4,4)`. With a full board, an immovable piece there would leave the first player with no move. Setup refuses a placement that would make this impossible. | Default (`immovables_may_start_on_bridge_fronts`) |

## Movement

| Id | Rule | Status |
|----|------|--------|
| R4a | Officers, Engineer (without the long move) and Spy step one cell orthogonally. Mines and the Flag never move. | Default |
| R4b | **Airplane**: any distance in a straight line along its column, over pieces and across the river, landing on an empty cell or an enemy; it may also take one step sideways. | Confirmed |
| R4c | **Tank and Cavalry**: one step sideways or backward; up to two steps forward along a column (the first cell must be empty to continue). They may capture on either step and may cross a bridge in a two-step move. | Default |
| R4d | **Engineer long move**: slides any distance along its row; along its column only inside its own half, except on the bridge columns where it can use the whole column. It cannot pass pieces and captures the first enemy it meets. | Default, unconfirmed (`engineer_long_move`, on by default) |
| R4e | Spy and Cavalry may have special moves. | **UNRESOLVED**: the owner is unsure and gave no details, so none are modelled. |

## Combat

| Id | Rule | Status |
|----|------|--------|
| R5 | Combat is the same whichever piece attacks. The full 15 by 15 result table is in `field-tactics-core/src/combat.rs` and is pinned by a test that spells out every cell. | Chart |
| R5a | Officers beat lower officers, Cavalry, Engineers and Spies. The General is the exception: a Spy beats it from either side. Officers of equal rank remove each other. | Chart |
| R5b | Airplane and Tank beat Colonel and every officer below, Cavalry, Engineer and Spy. Only the top three generals beat them. Airplane also beats Tank. | Chart |
| R5c | Cavalry beats only Engineer and Spy. Engineer beats only Spy and Mine. Spy beats only the General. | Chart |
| R5d | Mines are never the attacker. Only Airplane and Engineer defeat a Mine; any other piece that attacks one is removed together with it. | Chart |
| R5e | When two pieces of the same type meet, both are removed. | Chart |
| R6 | The **Flag fights as a fixed General** when attacked: it beats everything except a Spy, ties with a General and with a Mine. The chart's Flag column is identical to its General column and there is no Flag row. | Chart + Confirmed |
| R6a | Alternative (off by default): the Flag copies the piece standing behind it. Nothing behind it means any attacker wins. | Default off (`flag_copies_piece_behind`) |

## Winning

| Id | Rule | Status |
|----|------|--------|
| R6b | **Capturing the Flag wins**: if a Flag is removed in a fight (including a tie), the capturer's side wins. | **UNRESOLVED**: the owner thinks this is one way to win but is "not 100% sure". On by default as a `RuleSet` option (`victory.flag_capture_wins`). Note: an earlier relayed answer described the Flag as a blocker that is not a win object; the later answer replaced it. |
| R7 | **Headquarters**: a General, Lieutenant General, Major General, Colonel, Lieutenant Colonel or Major that ends a move on the enemy HQ wins at once. Variants: off, or any movable piece. | **UNRESOLVED**: owner is checking the DS game. Default is the six top officers (`victory.hq_entry`). |
| R7a | If all of a side's pieces are gone it loses; if both sides lose their last piece together the game is a draw. | Default |
| R7b | A side with no legal move on its turn loses (a draw if neither side can move). The same check runs at the start, so a first player who cannot move loses immediately. | Default, unconfirmed |
| R7c | A long run of turns without any fight is a draw (200 plies by default, can be switched off). | Default, our addition |
| R7d | Resigning or running out of the optional turn timer loses the game. | Default |

## Information and turn flow

| Id | Rule | Status |
|----|------|--------|
| R8 | A player sees their own pieces and any enemy piece already revealed in a fight. In every fight both pieces are shown, the loser goes to a visible captured bank and the winner slides into the contested cell. | Confirmed |
| R8a | Whether the winner stays face-up afterwards. | Default: stays face-up (`winner_stays_revealed`). Unconfirmed. |
| R8b | When the game ends, everything is revealed to everyone. Spectators only ever see public information. | Default |
| R9 | The first player is chosen at random. Online games may have an optional per-turn timer. No passing. | Confirmed |

## Open questions for the project owner

1. **R6b / R7**: how the DS game decides a win (Flag capture, HQ entry with which pieces, or both). These are the only questions that gate `rules_status`.
2. **R4e**: whether the Spy or the Cavalry have a special move, and what it is.
3. **R4d**: whether Engineers really slide any distance.
4. Whether the winner of a fight stays face-up (R8a), and whether the chart is the same on every difficulty.
5. **R7b**: what happens when a side cannot move.

## Product decisions (not game rules)

| Id | Decision |
|----|----------|
| P1 | Version 1 modes: play against a bot (three or more tiers), online two-player rooms with spectators, local pass-and-play with a hand-over screen, a bot-versus-bot simulator, replay and a rules page. Out of scope: the DS missions, stamps and Wi-Fi features. |
| P2 | 2D SVG board with original vector piece art. |
| P3 | No accounts or stats; rooms live in memory like Sorry. |
| P4 | The subdomain is chosen later by the homeserver work. |
| P5 | MIT licence, with a "not affiliated with Nintendo" notice. |
