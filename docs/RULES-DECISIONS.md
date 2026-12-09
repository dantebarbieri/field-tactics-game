# Field Tactics - rules decisions

This is the single reference for which rules the engine implements and how sure
we are of each one. The wording is ours; no rulebook text is reproduced and no
game assets are stored here.

## How to read the status column

| Status | Meaning |
|--------|---------|
| **Official** | Stated by the DS game's own in-game rules pages or its strength chart (US release, running in an emulator), as relayed by the project owner. Highest trust. |
| **Observed** | The owner saw it happen while playing the same game. Treated as confirmed. |
| **Confirmed** | Answered directly by the project owner. |
| **Assumption** | The official text does not cover it, so the engine picks the most natural reading. Each one is listed under "Remaining ambiguities". |
| **Extension** | Not part of the DS game. Always off, or equal to the DS behaviour, unless a player turns it on. |
| **UI** | A client feature with no effect on the rules. |

`rules_status` is reported as `confirmed`: everything the official text and the chart cover is implemented as written. The assumption rows are the only places we had to guess.

Sources and how they were used:

- The in-game rules pages and strength chart: primary source. Where an earlier answer or draft disagreed with them, the official pages won.
- The owner's 2019 p5.js draft (archived repo): geometry ideas only; it never had a turn loop or a win check.
- A community wiki page (machine translated): corroboration only; it contradicts itself in two table cells.
- Western Stratego and Gunjin Shogi: lineage only. Board, roster, terrain, win condition and the Spy rule all differ, so none of their rules are borrowed.
- Two video links were only checked for titles and descriptions; no footage or sprites are reused.

Coordinates are `(row, col)`, row 0 at the top. South sits at the bottom (rows 4-7) and moves toward row 0; North sits at the top (rows 0-3). The in-game pages count columns from 1, so "columns 2 and 5" there are columns 1 and 4 here.

## Board, pieces and setup

| Id | Rule | Status |
|----|------|--------|
| R1 | Each side has 23 pieces: General, Lieutenant General, Major General, Colonel, Lieutenant Colonel, Major (one each); Captain, First Lieutenant, Second Lieutenant (two each); Airplane x2, Tank x2, Cavalry x1, Engineer x2, Spy x1, Mine x2, and one **Regiment**. | Official |
| R1a | The piece is called **Regiment** everywhere a player can see it (labels, rules page, strength chart, seals, banks, inventory, previews), matching the DS. It is drawn with a small flag icon, but the word "Flag" is not used in the UI. In code the internal identifier stays `flag` (`PieceKind::Flag`, wire id `flag`, `your_flag`) so saved data and the wire format do not change. | Confirmed (owner: rename Flag to Regiment) |
| R1b | The roster is verified at **two Engineers** per side (23 pieces). A sample mid-game preview once showed three Engineers on the board because its fixture was wrong; the preview now checks that on-board plus captured always equals the starting roster. | Official (owner's recollection checked against the rules pages) |
| R2 | 8 rows by 6 columns, a river between rows 3 and 4, and two bridges on columns 1 and 4. Each side's back row has one double-width **headquarters** (HQ) in the middle (columns 2 and 3), so each side owns 23 cells and 23 pieces fill them exactly. Nothing is placed on the river or a bridge. | Official |
| R2a | Adjacency of the HQ: it touches the cell beside it on each side and the cells in front of it in both of its columns. | Assumption |
| R3 | Setup: pieces are dealt to random cells of your four rows, you may rearrange them freely or press **Chance** to deal again, then confirm. The build also lets you pick pieces from a pool and fill the rest at random. Placing nothing gives a fully random setup. | Official + Confirmed |
| R3a | Mines and the Regiment cannot start on your two front-row cells beside the bridges (columns 1 and 4). | Official (`immovables_may_start_on_bridge_fronts` turns the limit off) |
| R9 | The first player is chosen at random. Online games between two people may have an optional per-turn timer; it is never applied against a bot or in pass-and-play. | Confirmed |
| R9a | Players alternate, one piece per move; passing is not allowed. | Official |

## Movement

| Id | Rule | Status |
|----|------|--------|
| R4a | General, Lieutenant General, Major General, Colonel, Lieutenant Colonel, Major, Captain, First Lieutenant, Second Lieutenant and Spy step one cell orthogonally. | Official |
| R4b | **Airplane**: any distance forward or backward along its column, over pieces and across the river, landing on an empty cell or an enemy. It is the only piece that crosses the river away from a bridge. | Official |
| R4c | **Airplane sideways**: one cell by default. The DS settings screen has exactly one rule option, "Lateral Movement: 1 Space or Unlimited", and it only affects the Airplane. The engine exposes it as `RuleSet.lateral_movement` (`one_space`, the default, or `unlimited`). | Confirmed |
| R4c1 | With Unlimited, the Airplane flies any distance left or right along its row, over pieces, the way it flies along a column. | Assumption |
| R4d | **Tank and Cavalry**: up to two cells forward along a column; one cell sideways or back. They cannot jump: if the first cell holds a piece they may only attack that piece and cannot reach the second cell. Crossing a bridge counts as one step, so a piece on the bridge-entrance cell moves forward across the bridge into the enemy half in two steps. | Official + Observed (Tank) |
| R4e | **Engineer**: any distance in all four directions without jumping. It crosses the river only along a bridge column and may carry on past the far end of the bridge. Elsewhere the river blocks it. It attacks the first enemy it meets. | Official (`engineer_long_move`, on by default; off limits it to one step) |
| R4f | **Mine** and **Regiment** never move. | Official |
| R4g | A bridge is a link between the two entrance cells. Nobody can stop on it. | Official |
| R4h | The Spy and the Cavalry have no special moves. An earlier unconfirmed hint to the contrary is dropped. | Official (silent) |

## Combat

| Id | Rule | Status |
|----|------|--------|
| R5 | The stronger piece wins; equal pieces both leave the board. The result does not depend on which side attacked. The 15 by 15 table of every piece kind other than the Regiment is in `field-tactics-core/src/combat.rs`, and a test spells out every cell. | Official (chart) |
| R5a | Officers beat lower officers, Cavalry and Engineers. They beat a Spy too, except the General, which a Spy beats from either side. | Official |
| R5b | Airplane and Tank beat Colonel and every officer below, Cavalry, Engineer and Spy; the Airplane also beats a Tank. Only the three generals beat an Airplane or a Tank. A Tank does not beat a Mine or an Airplane. | Official |
| R5c | Cavalry beats only Engineer and Spy. Engineer beats only Spy and Mine. Spy beats only the General. | Official |
| R5d | A Mine disappears in every fight. Most pieces that attack it vanish with it; the Airplane and the Engineer beat it and survive. | Official |
| R5e | **Regiment in a fight**: it fights as the piece standing directly behind it, meaning the adjacent cell toward its owner's back row, at the moment of the fight. If that cell holds no piece of its owner, the Regiment loses to anything. A tie removes both pieces. A Mine behind the Regiment makes it act like a Mine. The chart's Regiment column therefore changes with the layout and is never a constant. | Official + Observed (a Captain behind it gave the Captain column) |
| R5f | An enemy piece on the cell behind a Regiment does not count as "behind": the Regiment then loses to anything. | Confirmed (owner: defined in the rules and correct) |
| R5g | A Regiment in the back row, including one in the HQ, has no cell behind it, so it loses to anything. | Confirmed |
| R5h | The Regiment has no attack row because it never moves. | Official |

## Winning

| Id | Rule | Status |
|----|------|--------|
| R7 | **Taking the HQ wins.** Only a General, Lieutenant General, Major General, Colonel, Lieutenant Colonel or Major that ends a move on the enemy HQ wins. Any other piece may enter it without ending the game. Because the board starts full, the officer must first win the fight on that cell. | Official (`victory.hq_entry`: default officers; the `Off` and `AnyMovablePiece` variants are Extensions) |
| R7a | Capturing every piece a side has wins. If both sides lose their last piece together, the game is a draw in which both sides count as having lost: neither is credited a win (`GameResult::is_loss_for`). | Official / Confirmed (owner: count both as a loss during a draw) |
| R7b | **Capturing the Regiment does not win.** The Regiment is only an immovable blocker. The option that made it a win is removed. | Official |
| R7c | A side that has no legal move on its turn loses, which includes a side left with only Mines and a Regiment; if neither side can move it is a draw. The same check runs when play starts. | Confirmed (owner: "seems reasonable") |
| R7d | A long run of turns without any fight is a draw (200 plies by default, can be switched off). It is an anti-abuse rule that should only ever trigger with collusion. It does not count as a loss for either side. | Extension (the owner accepts it) |
| R7e | Resigning, or running out of the optional online turn timer, loses. The timer exists only for online games between people, never against a bot. | Assumption (timer scope: Confirmed) |

## Information and views

| Id | Rule | Status |
|----|------|--------|
| R8 | Pieces still on the board keep their identity hidden until the game ends. A fight shows only its outcome (who left the board); the surviving winner stays hidden. You always see your own pieces; the opponent's stay face-down. | Official |
| R8a | The rules' own hints follow from this: a General that loses must have met a Spy or a Mine, and a Mine that goes off while an enemy piece survives was beaten by an Airplane or an Engineer. The bot uses the same reasoning. | Official (tips) |
| R8b | When the game is over, every piece is shown to everyone. Spectators only ever see public information. | Official / Assumption (spectators) |
| R8c | **Captured pieces are shown face-up** in the bank under each player's name, to both players and to spectators: a fight's loser and both pieces of a tie. This is how a player learns what beat them. `RuleSet.captured_enemy_visible` (default on) can keep the enemy's losses face-down instead. | Observed (DS screenshots of both banks) / Extension (the option) |
| R8d | Your own Regiment's current strength is visible to you (the piece behind it), so the strength chart can show your Regiment column. The opponent's Regiment column is never shown. | Official |
| R8e | The engine keeps the last two moves so a client can show how a fight ended for the side that did not see it coming (the previous move is the one the player made last turn). | Engine support for R10b |

## Client features from the DS (no rule effect)

| Id | Feature | Status |
|----|---------|--------|
| R10 | **Strength** button: the live chart, with the Regiment column taken from your own Regiment's current position. | UI |
| R10a | **Stamp** (the DS calls it a Seal): a private sticker you put on an opponent's hidden piece as a reminder of what you think it is. It belongs to one viewer, is never sent to the engine, the server or the opponent, follows the piece when it moves and disappears when the piece is captured. Drag to place, with click and keyboard alternatives. | UI |
| R10b | **Replay**: shows the previous move and its outcome again. It never shows more than the first showing did. With reduced motion the replay is a static highlight of both cells plus the outcome. | UI |
| R10c | Captured pieces are listed at the top, one bank per player, face-up. | UI |
| R10d | Settings: Lateral Movement (1 Space, the default, or Unlimited). The DS also has Design Settings (Normal, Paper, Stone, Digital); ours are the minimal, 2D, 8-bit and 3D themes instead, and no DS art is copied. | UI |
| R10e | The DS CPU Difficulty has three levels: Easy, Normal and Hard. Our bots map to them (see P7). | UI |

## Remaining ambiguities

Everything the official text and the owner's answers cover is settled. What is left is small and each item is one switch in the engine.

1. **R4c1**: whether an Unlimited-lateral Airplane may fly sideways over pieces. The engine lets it, as it does along a column.
2. **R7d**: whether the idle-limit draw should count as a loss for either side. It does not; a plain draw.
3. **R2a**: how the double-width HQ touches the cells around it.

## Product decisions (not game rules)

| Id | Decision |
|----|----------|
| P1 | Version 1 modes: play against a bot (several tiers), online two-player rooms with spectators, local pass-and-play with a hand-over screen, a bot-versus-bot simulator, a replay control and a rules page. Out of scope: the DS missions, collectible rewards and Wi-Fi features. |
| P2 | The board is SVG with original vector art. |
| P3 | Visual themes, chosen like a chess site's board styles. **Minimal**: clean flat SVG shapes. **2D**: colourful, clip-art style illustration. **8-bit**: pixel art for the pieces, the board, the ground, the river and the bridges. **3D**: simple, freely licensed or original models tinted per player, fixed camera. Each theme draws its own river and bridges; bridges are wide with rails, and each HQ is one continuous double-width cell with no seam. The river is the main ambient animation (layered waves, sparkle and foam; stepped pixel flow in 8-bit); a very gentle grass sway is optional and used only in 2D and 8-bit. The Regiment's own banner ripples. There are no decorative headquarters flags. Every animation stops under `prefers-reduced-motion` (and under the preview's `?motion=reduce`). Several candidate designs per theme are built side by side (`/themes/variants`, `/themes/models`) and the owner picks. Every third-party asset's licence is recorded before use. |
| P3a | The Engineer is drawn as a **wrench** in every theme (never a gear), so it cannot be mistaken for a Mine. |
| P3b | Piece variants under test: Minimal tile, disc, outline; 2D sticker, badge; 8-bit plate, bare sprite; 3D toy, blocky voxel, chess figurine. Board grounds: Minimal night, paper; 2D meadow, autumn; 8-bit grass, desert; 3D meadow. |
| P3c | **Confirmed by the user** (design comparison form): the defaults are Minimal = tile on paper, 2D = sticker on meadow, 8-bit = bare sprite on grass, 3D = toy soldiers. Every other variant stays selectable in the style picker; choosing a favourite never removes an alternative. |
| P3d | **Confirmed by the user** (colour form): army colours follow the DS. In the default mode **your own army is red and the opponent's is blue, decided by who is looking, never by whose turn it is**. A player at either seat sees red pieces at the bottom and blue at the top. An alternative, **Fixed armies** (South blue, North red, the same for everyone), is a saved per-device setting. A spectator or a review of a finished game has no "own" army, so it uses the fixed colours. Only the paint changes: seats, records, the wire format and the rules never see it. The paint is applied consistently to the pieces in all four styles (including the 3D materials and each camp's trim), to the captured banks and to the player chips; the stamp stickers are a neutral gold and stay the same in both modes. Colour is never the only signal: labels use "you" / "opponent" or the colour name as text. Classic Stratego always uses fixed armies (red moves first), whatever this setting says. |
| P3e | Player-facing wording says **Stamp** for what the DS calls a Seal (the user's own word); internal identifiers keep `seal`. |
| P4 | No accounts or stats; rooms live in memory like Sorry. |
| P5 | The subdomain is chosen later by the homeserver work. |
| P6 | MIT licence, with a "not affiliated with Nintendo" notice. |
| P7 | Bot tiers, internal names `recruit`, `sergeant`, `commander`, `general`. The UI shows Easy = Sergeant, Normal = Commander, Hard = General, matching the DS CPU levels; Recruit is an extra, even gentler tier below Easy. Measured over simulated games: Sergeant beat Recruit 46-14 of 60, Commander beat Sergeant 38-22 of 60, and General (14 samples per move) beat Commander 27-21 of 48. |
| P8 | No turn timer against a bot or in pass-and-play. |
| P9 | **Confirmed by the user**: classic 40-piece Stratego is added as a separate playable variant next to the DS rules, never mixed into them. The normative rulebook is Hasbro's 1999 instructions; Wikipedia is context only, and the optional tournament rules (aggressor advantage, silent defence, rescue) are not implemented. The variant is an explicit field carried through records, rooms, the WASM API and views; records saved without one are DS games. Stratego has fixed red and blue armies with red moving first. Details are in the Stratego section below. |

## Classic Stratego (Hasbro 1999 edition)

A second, separate mode. Nothing here changes the DS rules above: the two modes share only the mode-neutral types (player seats, phases, results, errors), and piece kinds carry an `st_` prefix on the wire (`st_marshal`, `st_scout`, ...) so a kind string never means two things. The wording is ours; the normative text is Hasbro's 1999 instruction sheet, read in full for this edition. Wikipedia and other editions were used for context only; no tournament rules (aggressor advantage, silent defence, rescue) and no multi-square chase rules are implemented.

Coordinates are still `(row, col)`, row 0 at the top. **Red** is `south` (rows 6-9, moves toward row 0) and moves first; **Blue** is `north` (rows 0-3). Army colours are fixed in this mode: the DS "own army is red" viewer setting does not apply.

| Id | Rule | Status |
|----|------|--------|
| S1 | A 10 by 10 board with two 2 by 2 lakes (rows 4-5, columns 2-3 and 6-7). 92 cells are playable. | Official (Hasbro 1999) |
| S2 | Each army has 40 pieces: Marshal 1, General 1, Colonel 2, Major 3, Captain 4, Lieutenant 4, Sergeant 4, Miner 5, Scout 8, Spy 1, Bomb 6, Flag 1. Marshal is highest (10) down to Scout (2); the Spy is 1. Bombs and the Flag never move (33 movable pieces). | Official |
| S3 | Setup: each player places all 40 pieces anywhere on their own first four rows (no rule limits Bombs or the Flag), in secret, then confirms. Red always moves first. Random fill is an extra: it keeps the Flag on the back row and Bombs near it. | Official + Extension (random fill) |
| S4 | A player must move or attack on their turn; passing is not allowed. A player with no legal move loses, including when play starts. | Official |
| S5 | Pieces step one square orthogonally onto an empty square or an enemy. Nothing moves diagonally, onto a lake, or onto a friendly piece. | Official |
| S6 | **Scout**: any number of empty squares in a straight line (never over a piece or a lake), and it may move and attack in the same turn: the attacked piece is the first enemy in its path. | Official |
| S7 | Fights: the higher rank wins and takes the defender's square; equal ranks remove both. Both pieces are shown to both players, then a surviving piece is hidden again (the UI offers the Stamp and Replay aids; nothing is stamped automatically). | Official |
| S8 | **Miner** defuses Bombs: it removes the Bomb and takes its square. Any other attacker on a Bomb is removed and the Bomb stays. | Official |
| S9 | **Spy** defeats the Marshal only when the Spy attacks. If the Marshal attacks the Spy, or the Spy is attacked by any piece, the Spy loses. | Official |
| S10 | A Scout that moves more than one square is revealed to both players by that move; a one-square Scout step stays hidden. | Official |
| S11 | Capturing the Flag wins the game. A player left with no movable piece loses. | Official |
| S12 | **Repetition**: a piece may not move back and forth between the same two squares in three consecutive turns. | Official (text); interpretation below |
| S13 | Captured pieces are shown face-up to both players in each side's bank. | Assumption (the sheet only says a fight shows both ranks; a face-up bank is the DS behaviour and loses no information the fight did not already give) |
| S14 | There is no automatic draw. The sheet has no rule that ends a game for lack of fights, and no user decision approved one for this mode, so a Classic game ends only by a captured Flag, no movable pieces, resignation or a timeout. The repetition rule (S12) is the edition's own protection against shuffling. The rules object keeps an `idle_plies_draw` field that is `null` (off) by default and can be set explicitly by a caller, for example to bound a bot-versus-bot test; the DS mode's own 200-ply limit (R7d) is unchanged. | Official (no cutoff); explicit opt-in only |

How S12 is read: only plain moves count. A player's last two plain (non-attacking) moves are remembered, and a third A to B, B to A, A to B by the same piece is refused (it also shows in the view as `repeat_banned`). Any fight by that player, including an attack that matches the pattern, clears the memory, and moving another piece between the repeats also breaks the sequence. A Scout's long move is the same move as the matching long move back. The sheet gives no further detail, so this is the narrowest reading that stops endless shuffling without banning attacks.

Online and bot play: the same room, timer (online human games only), stamp, replay and theme features as the DS mode. The Stratego bot reuses the four tier names (Recruit, Sergeant, Commander, General) but is its own heuristic player that remembers revealed pieces and estimates unknown ones from what is left; it never shares the DS evaluator. Measured over 40 simulated games per pairing: General beat Recruit 40-0, Commander beat Recruit 40-0, Sergeant beat Recruit 38-2, General beat Sergeant 36-4 and General beat Commander 24-16.
