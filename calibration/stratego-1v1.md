## `stratego:1v1`

20000 fitting games over seeds [101, 102, 103, 104, 105] (2 passes), 2000 held-out games (seed 909); 0 draws; 326 plies per game on average.

| Bot | Rating | SE | 95 % interval | Fixed RD | Seed estimates |
|---|---:|---:|---|---:|---|
| `stratego-sergeant` | 1244 | 4.6 | 1235–1253 | 30.0 | 1246, 1237, 1244, 1255, 1238 |
| `stratego-commander` (anchor) | 1500 | 0.0 | 1500–1500 | 30.0 | 1500, 1500, 1500, 1500, 1500 |
| `stratego-general` | 1635 | 4.1 | 1627–1643 | 30.0 | 1620, 1634, 1638, 1641, 1641 |

Not calibrated: `stratego-recruit`. Its results do not fit the rating model; see calibration/README.md. Rated games against it are unrated (`missing_calibration`).

Win rates (draws count ½):

| Bot | Games | Score |
|---|---:|---:|
| `stratego-sergeant` | 13335 | 14.1 % |
| `stratego-commander` | 13335 | 56.5 % |
| `stratego-general` | 13330 | 79.5 % |

Row's mean score against column (fitting games):

| | `stratego-sergeant` | `stratego-commander` | `stratego-general` |
|---|---:|---:|---:|
| `stratego-sergeant` | — | 0.188 | 0.094 |
| `stratego-commander` | 0.812 | — | 0.317 |
| `stratego-general` | 0.906 | 0.683 | — |

Acceptance: held-out log-loss 0.4625 vs 0.6931 with equal bots; probe `stratego-general` ended at 1644 (RD 68) against its fitted 1635 after 400 games; golden 500-game replay sha256 `84d37f47f8e75ca3046c8e081f633e254af20e6b0f15b6fb55765d493b7de832`.

| Held-out pair | Games | Observed | Predicted |
|---|---:|---:|---:|
| `stratego-sergeant:stratego-commander` | 667 | 0.168 | 0.186 |
| `stratego-sergeant:stratego-general` | 667 | 0.088 | 0.095 |
| `stratego-commander:stratego-general` | 666 | 0.330 | 0.315 |
