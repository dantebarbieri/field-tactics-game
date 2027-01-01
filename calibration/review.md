# Single-game move review

The browser rebuilds a completed record in order. Each side has its own bot
memory, updated at every turn (including forced moves). The evaluator receives
only the live player view. It scores the legal moves before applying the action.
Resignations, timeouts, setup, forced moves and turns with less than one point
between the highest and lowest score do not count. The strongest other move
is displayed even when the played move is best. Old rules with stored frames
only cannot be analyzed.

* Classic Stratego uses the General evaluator without jitter. It considers
  expected material, discoveries, advancing, pursuit and adjacent threats.
* Field Tactics uses the bot's roster sampler and material/progress evaluator.
  All moves share 32 guesses seeded independently of the real layout. The
  opponent can decline or make a sensible capture. Score changes are capped at
  ±200 per guess, including terminal results. The review skips turns with
  fewer than 16 usable guesses.

The model forecasts attacker wins, exchanges and losses. We attach actual
combat results afterward and count surprising results (forecast under 25%)
among reviewed attacks whose outcome the model did not predict with certainty.
These are model estimates about a fixed hidden army. A zero can mean no sample
matched. The game has deterministic combat. Forecast errors never adjust the
grade of the move that produced them.

## Reproduction

Run `cargo run -j2 --release -p field-tactics-core --example review_calibration`.
For every ordered pair of calibrated levels (including mirrors), play 24 games
in Classic and 10 in Field Tactics. Seeds start at 81001 per variant. Stop at
1500 plies by resigning if necessary. A seat needs at least 15 meaningful turns.
Average `10 / (10 + points behind best)` over those turns for each eligible
seat, then compute the mean and sample standard deviation across games by bot.
Rating anchors come from [Classic](stratego-1v1.md) and [Field Tactics](fieldtactics-1v1.md).
Classic Recruit lacks an anchor and is excluded.

| Variant | Level | Eligible seats | Mean | SD | Elo |
|---|---|---:|---:|---:|---:|
| Classic | Sergeant | 144 | .80818 | .04170 | 1244 |
| Classic | Commander | 144 | .94379 | .01277 | 1500 |
| Classic | General | 144 | .99542 | .00173 | 1635 |
| Field Tactics | Recruit | 59 | .46632 | .11688 | 1240 |
| Field Tactics | Sergeant | 66 | .67676 | .08420 | 1395 |
| Field Tactics | Commander | 61 | .76168 | .09457 | 1500 |
| Field Tactics | General | 59 | .80215 | .08039 | 1518 |

Interpolate between adjacent means. Clamp at the end ratings and abstain more
than two endpoint standard deviations outside the measured range. For the
rough range, take the larger neighboring SD or the observed standard error
of the mean, whichever is greatest. Convert twice this spread through the
local slope, use at least 100 Elo, then add `300 / sqrt(decisions)` for short
games. These conservative allowances are heuristics. The range has no claimed
coverage. The evaluator favors its own style, turns are correlated and the
calibration uses bots on default rules. Human strategy and custom rules can
produce different results. Recalibrate after bot or scoring changes.

## Private history

An authenticated private replay response carries the player's own `X-Review-Seat`
header. It is absent on shared and accountless copies. A signed-in full account
with a history reference and an estimate can save the seat number, analyzer
version, decision count, estimate and bounds via the accounts review endpoint.
Switching the displayed side never changes the submitted seat. Imported files,
device-only games, spectators and public links have no submission target.
Delivery is best effort; reopening private history can repeat the same PUT.
