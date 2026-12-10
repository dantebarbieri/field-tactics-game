# Bot calibration

The fixed ratings of the server's engine bots in the rated pools
`stratego:1v1` and `fieldtactics:1v1` (design §7.6). Each `<pool>.json` is a
calibration file for `accounts-admin calibration import`; each `<pool>.md`
is its report (ratings, win rates, the score matrix and the acceptance
checks).

## Results

| Pool | Bot | Rating | SE |
|---|---|---:|---:|
| `stratego:1v1` | `stratego-sergeant` | 1244 | 4.6 |
| `stratego:1v1` | `stratego-commander` (anchor) | 1500 | — |
| `stratego:1v1` | `stratego-general` | 1635 | 4.1 |
| `fieldtactics:1v1` | `fieldtactics-recruit` | 1240 | 3.6 |
| `fieldtactics:1v1` | `fieldtactics-sergeant` | 1395 | 3.2 |
| `fieldtactics:1v1` | `fieldtactics-commander` (anchor) | 1500 | — |
| `fieldtactics:1v1` | `fieldtactics-general` | 1518 | 3.2 |

`stratego:1v1` was accepted after 2 passes (20,000 fitting games) and
`fieldtactics:1v1` after 3 passes (40,000 fitting games; widest seed spread
13.1). Field Tactics Recruit fits the model and is calibrated; Stratego
Recruit is not (see below).

## How the files were made

```sh
cargo run --release -p field-tactics-server --bin stratego-calibrate -- \
  --engine-build "$(git rev-parse HEAD:field-tactics-core)" \
  --pool stratego:1v1 --omit stratego-recruit
cargo run --release -p field-tactics-server --bin stratego-calibrate -- \
  --engine-build "$(git rev-parse HEAD:field-tactics-core)" \
  --pool fieldtactics:1v1
```

- **Games.** Bots play each other exactly as in an online bot room: random
  setups, `AnyBot` with the per-decision seed `bot_seed(game_seed, seat)`, the
  default rule set of the variant, a draw after 4,000 plies. Pairings are a
  round-robin with alternating seats. Every game is a pure function of its
  seed, so a run is reproducible.
- **Budget.** Five schedule seeds (101–105) of 2,000 games each, about
  10,000 fitting games per pool, plus 2,000 held-out games (seed 909). While
  any bot's five per-seed estimates spread over 25 points, every seed's
  schedule doubles (at most 6 passes; the brief's "3 passes × 5 seeds" is
  read as the expected number of passes, not a cap). The fit is the
  calibration-only Glicko-2 maximum-likelihood fit from `game-ratings`.
- **Anchor.** Commander, the lobby's default difficulty, is fixed at 1500.
- **Acceptance.** The harness runs the same `validate_import` the import
  does (held-out cells and log-loss, a 400-game live-path probe through
  `update_glicko`, synthetic recovery, seed spread, a golden replay) and
  writes `<pool>.rejected.json` instead when it fails.
- **`engine_build`** is the git tree hash of `field-tactics-core`
  (`git rev-parse HEAD:field-tactics-core`), which changes exactly when the
  engine or its bots do. **`rules_version`** is `RULES_REV`. The accounts
  service must be configured with the same values
  (`ACCOUNTS_ENGINE_BUILD_STRATEGO`, `ACCOUNTS_RULES_VERSION_STRATEGO`).

## Bots left out

`stratego-recruit` (Stratego-Recruit) is not calibrated. It scores about 4 %
against *every* opponent — Sergeant, Commander and General alike — so no
single rating predicts its games: with it in the fit, its held-out cells
miss by 2–4 points (for example 3.9 % observed against Sergeant where the
fit predicts 8.2 %) and the import's held-out test fails at any number of
games. Its account still exists and still plays; it just shows no rating
until a future Recruit fits the model. (Games against bots are never rated
anyway: bot ratings are only for comparison.)

## When to recalibrate

Rerun both pools and import the new files whenever `field-tactics-core`
changes (its tree hash is the `engine_build`), `RULES_REV` changes, or a
bot's `STRATEGY_VERSION` or `bot_seed` changes. Update the accounts
service's `ACCOUNTS_ENGINE_BUILD_STRATEGO` before importing.
