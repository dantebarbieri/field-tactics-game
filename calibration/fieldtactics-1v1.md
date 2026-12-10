## `fieldtactics:1v1`

40000 fitting games over seeds [101, 102, 103, 104, 105] (3 passes), 2000 held-out games (seed 909); 94 draws; 84 plies per game on average.

| Bot | Rating | SE | 95 % interval | Fixed RD | Seed estimates |
|---|---:|---:|---|---:|---|
| `fieldtactics-recruit` | 1240 | 3.6 | 1233–1247 | 30.0 | 1242, 1233, 1241, 1243, 1239 |
| `fieldtactics-sergeant` | 1395 | 3.2 | 1389–1402 | 30.0 | 1400, 1389, 1390, 1394, 1402 |
| `fieldtactics-commander` (anchor) | 1500 | 0.0 | 1500–1500 | 30.0 | 1500, 1500, 1500, 1500, 1500 |
| `fieldtactics-general` | 1518 | 3.2 | 1512–1524 | 30.0 | 1523, 1513, 1514, 1521, 1519 |

Win rates (draws count ½):

| Bot | Games | Score |
|---|---:|---:|
| `fieldtactics-recruit` | 20005 | 21.3 % |
| `fieldtactics-sergeant` | 20000 | 46.5 % |
| `fieldtactics-commander` | 20000 | 64.6 % |
| `fieldtactics-general` | 19995 | 67.6 % |

Row's mean score against column (fitting games):

| | `fieldtactics-recruit` | `fieldtactics-sergeant` | `fieldtactics-commander` | `fieldtactics-general` |
|---|---:|---:|---:|---:|
| `fieldtactics-recruit` | — | 0.262 | 0.197 | 0.182 |
| `fieldtactics-sergeant` | 0.738 | — | 0.339 | 0.316 |
| `fieldtactics-commander` | 0.803 | 0.661 | — | 0.474 |
| `fieldtactics-general` | 0.818 | 0.684 | 0.526 | — |

Acceptance: held-out log-loss 0.5754 vs 0.6931 with equal bots; probe `fieldtactics-general` ended at 1510 (RD 63) against its fitted 1518 after 400 games; golden 500-game replay sha256 `3f821fd9ee95a894d2a9c791830535f15311ea350bef298288d52b52ab05e0aa`.

| Held-out pair | Games | Observed | Predicted |
|---|---:|---:|---:|
| `fieldtactics-recruit:fieldtactics-sergeant` | 334 | 0.250 | 0.290 |
| `fieldtactics-recruit:fieldtactics-commander` | 334 | 0.178 | 0.183 |
| `fieldtactics-recruit:fieldtactics-general` | 333 | 0.162 | 0.168 |
| `fieldtactics-sergeant:fieldtactics-commander` | 333 | 0.390 | 0.354 |
| `fieldtactics-sergeant:fieldtactics-general` | 333 | 0.300 | 0.330 |
| `fieldtactics-commander:fieldtactics-general` | 333 | 0.450 | 0.474 |
