//! The bot calibration harness behind `stratego-calibrate` (design §7.6).
//!
//! Each pool (`stratego:1v1`, `fieldtactics:1v1`) plays its engine bots
//! against each other through the same path an online room uses (random
//! setup, then every move from [`AnyBot`] on the bot's own redacted view
//! with its [`bot_seed`]), fits one Glicko-2 latent per bot with the shared
//! calibration-only fit of `game-ratings`, and assembles the acceptance
//! evidence `accounts-admin calibration import` checks.
//!
//! Everything is counted, not timed: a run is a pure function of its seeds.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

use field_tactics_core::{AnyBot, AnyGame, AnyRules, Difficulty, Phase, Player, Variant};
use game_ratings::calibrate::{
    Acceptance, CalibrationFile, Fit, FitSpec, HeldOutCell, Model, Observation, Parameter,
    ParameterKind, Probe, Recovery, SeedSpread, SeededLineups, StrategyWinRate, duel, fit,
    held_out_log_loss, round_robin, validate_import,
};
use game_ratings::{ALGORITHM_VERSION, GlickoRating, Score, glicko_expectation, update_glicko};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::bots::{bot_seed, strategy_id};
use crate::room::rated_pool;

/// The default bot (what the play page preselects) is each pool's anchor,
/// fixed at the human prior mean of 1500.
pub const ANCHOR: Difficulty = Difficulty::Commander;

/// Plies after which a game is scored a draw. Both rule sets already draw
/// long fightless stretches; this only guards the harness against a loop.
pub const MAX_PLIES: u32 = 4000;

/// How a run is sized and seeded.
#[derive(Debug, Clone)]
pub struct Plan {
    pub variant: Variant,
    /// The bots that play, as indices into [`Difficulty::ALL`]; a bot left
    /// out is not calibrated at all, so rated games against it are unrated.
    pub strategies: Vec<usize>,
    /// Why each bot of [`Difficulty::ALL`] outside `strategies` was left
    /// out, for the report.
    pub omitted: Vec<(String, String)>,
    /// Fitting games per seed in the first pass; doubled on each further
    /// pass while a bot's five per-seed estimates spread over 25 points.
    pub games_per_seed: usize,
    pub max_passes: u32,
    pub seeds: [u64; 5],
    pub held_out_seed: u64,
    pub held_out_games: usize,
    pub probe_seed: u64,
    pub probe_games: usize,
    pub golden_games: usize,
    pub engine_build: String,
    pub rules_version: String,
    pub threads: usize,
}

impl Plan {
    /// The production budget: about 10,000 fitting games (5 seeds × 2,000)
    /// plus 2,000 held-out games, doubled while the seed spread is too wide.
    pub fn production(variant: Variant, engine_build: String, threads: usize) -> Plan {
        Plan {
            variant,
            strategies: (0..Difficulty::ALL.len()).collect(),
            omitted: Vec::new(),
            games_per_seed: 2000,
            max_passes: 6,
            seeds: [101, 102, 103, 104, 105],
            held_out_seed: 909,
            held_out_games: 2000,
            probe_seed: 707,
            probe_games: 400,
            golden_games: 500,
            engine_build,
            rules_version: field_tactics_core::RULES_REV.to_string(),
            threads,
        }
    }

    /// The `games`-game schedule of `seed` over this plan's bots.
    pub fn schedule(&self, seed: u64, games: usize) -> Vec<(usize, usize, u64)> {
        schedule(self.strategies.len(), seed, games)
            .into_iter()
            .map(|(a, b, s)| (self.strategies[a], self.strategies[b], s))
            .collect()
    }
}

/// One simulated game: strategy indices into [`Difficulty::ALL`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Played {
    pub south: usize,
    pub north: usize,
    pub seed: u64,
    /// South's score: 1, ½ or 0.
    pub south_score: f64,
    pub plies: u32,
    pub state_hash: u64,
}

fn rules(variant: Variant) -> AnyRules {
    match variant {
        Variant::FieldTactics => AnyRules::Ds(field_tactics_core::RuleSet::default()),
        Variant::Stratego => AnyRules::Stratego(field_tactics_core::stratego::RuleSet::default()),
    }
}

fn new_game(rules: AnyRules, seed: u64) -> AnyGame {
    match rules {
        AnyRules::Ds(rules) => AnyGame::new_ds(rules, seed),
        AnyRules::Stratego(rules) => AnyGame::new_stratego(rules, seed),
    }
}

/// Plays one bot-vs-bot game the way an online bot room does.
pub fn play(variant: Variant, south: usize, north: usize, seed: u64) -> Played {
    let difficulty = |i: usize| Difficulty::ALL[i];
    let mut game = new_game(rules(variant), seed);
    for seat in Player::BOTH {
        game.setup_random_fill(seat).expect("random setup");
        game.setup_ready(seat).expect("ready");
    }
    let mut bots = [
        AnyBot::new(
            variant,
            difficulty(south),
            Player::South,
            bot_seed(seed, Player::South),
        ),
        AnyBot::new(
            variant,
            difficulty(north),
            Player::North,
            bot_seed(seed, Player::North),
        ),
    ];
    while game.phase() == Phase::Play && game.ply() < MAX_PLIES {
        let seat = game.turn();
        let bot = &mut bots[usize::from(seat == Player::North)];
        let (from, to) = bot
            .choose_cells(&game.view(Some(seat)))
            .expect("a bot on turn always has a move");
        game.play_cells(seat, from, to)
            .expect("bot moves are legal");
    }
    let south_score = match game.result().and_then(|r| r.winner) {
        Some(Player::South) => 1.0,
        Some(Player::North) => 0.0,
        None => 0.5,
    };
    Played {
        south,
        north,
        seed,
        south_score,
        plies: game.ply(),
        state_hash: game.state_hash(),
    }
}

/// The `index`-th game of a seed's schedule: round-robin pairings of the
/// strategies, the first seat alternating by round, and a game seed drawn
/// from the schedule seed. Any prefix of a schedule is the shorter schedule.
pub fn schedule(strategies: usize, seed: u64, games: usize) -> Vec<(usize, usize, u64)> {
    let mut rng = SeededLineups::new(seed);
    let mut out = Vec::with_capacity(games);
    let mut round = 0;
    while out.len() < games {
        for [a, b] in round_robin(strategies, round).expect("at least two strategies") {
            if out.len() == games {
                break;
            }
            out.push((a, b, rng.next_u64()));
        }
        round += 1;
    }
    out
}

/// Plays a list of games on `threads` threads; results keep the input order.
pub fn play_all(variant: Variant, games: &[(usize, usize, u64)], threads: usize) -> Vec<Played> {
    let next = AtomicUsize::new(0);
    let mut slots: Vec<Option<Played>> = vec![None; games.len()];
    let chunks: Vec<Vec<(usize, Played)>> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..threads.max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(&(south, north, seed)) = games.get(i) else {
                            break;
                        };
                        done.push((i, play(variant, south, north, seed)));
                    }
                    done
                })
            })
            .collect();
        workers
            .into_iter()
            .map(|w| w.join().expect("worker"))
            .collect()
    });
    for (i, played) in chunks.into_iter().flatten() {
        slots[i] = Some(played);
    }
    slots.into_iter().map(|s| s.expect("every game")).collect()
}

/// Fitting spec over the included strategies (indices into
/// [`Difficulty::ALL`]), anchored on [`ANCHOR`].
fn spec_for(variant: Variant, included: &[usize]) -> FitSpec {
    let anchor = Difficulty::ALL
        .iter()
        .position(|d| *d == ANCHOR)
        .expect("anchor difficulty");
    FitSpec {
        model: Model::Glicko2,
        anchor: included
            .iter()
            .position(|i| *i == anchor)
            .expect("the anchor is never excluded"),
        parameters: included
            .iter()
            .map(|i| Parameter {
                id: strategy_id(variant, Difficulty::ALL[*i]),
                kind: ParameterKind::Bot,
            })
            .collect(),
    }
}

/// Observations for the games between included strategies.
fn observations(games: &[Played], included: &[usize]) -> Vec<Observation> {
    let index = |s: usize| included.iter().position(|i| *i == s);
    games
        .iter()
        .filter_map(|g| Some(duel(index(g.south)?, index(g.north)?, g.south_score)))
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn uniform(rng: &mut SeededLineups) -> f64 {
    (rng.next_u64() >> 11) as f64 / (1_u64 << 53) as f64
}

/// Per-strategy totals and the pairwise score matrix, for the report.
#[derive(Debug, Clone, Serialize)]
pub struct WinMatrix {
    pub strategies: Vec<String>,
    /// `score[a][b]`: a's mean score against b, over both seats.
    pub score: Vec<Vec<Option<f64>>>,
    pub games: Vec<Vec<u64>>,
}

fn win_matrix(
    variant: Variant,
    set: &[usize],
    games: &[Played],
) -> (Vec<StrategyWinRate>, WinMatrix) {
    let n = set.len();
    let at = |s: usize| set.iter().position(|i| *i == s).expect("a planned bot");
    let mut wins = vec![0.0; n];
    let mut played = vec![0u64; n];
    let mut pair_score = vec![vec![0.0; n]; n];
    let mut pair_games = vec![vec![0u64; n]; n];
    for g in games {
        let (s, n) = (at(g.south), at(g.north));
        wins[s] += g.south_score;
        wins[n] += 1.0 - g.south_score;
        played[s] += 1;
        played[n] += 1;
        pair_score[s][n] += g.south_score;
        pair_score[n][s] += 1.0 - g.south_score;
        pair_games[s][n] += 1;
        pair_games[n][s] += 1;
    }
    let ids: Vec<String> = set.iter().map(|i| spec_id(variant, *i)).collect();
    let rates = (0..n)
        .map(|i| StrategyWinRate {
            parameter_id: ids[i].clone(),
            games: played[i],
            wins: wins[i],
        })
        .collect();
    let score = (0..n)
        .map(|a| {
            (0..n)
                .map(|b| (pair_games[a][b] > 0).then(|| pair_score[a][b] / pair_games[a][b] as f64))
                .collect()
        })
        .collect();
    (
        rates,
        WinMatrix {
            strategies: ids,
            score,
            games: pair_games,
        },
    )
}

/// A finished calibration: the importable file plus what the report shows.
#[derive(Debug, Clone)]
pub struct Outcome {
    /// What ccounts-admin calibration import will say about ile.
    pub accepted: Result<(), String>,
    pub file: CalibrationFile,
    pub matrix: WinMatrix,
    pub passes: u32,
    pub mean_plies: f64,
    pub draws: usize,
    /// Bots left out of the pool's calibration, with why.
    pub omitted: Vec<(String, String)>,
}

/// Runs a whole calibration for one pool. `log` receives progress lines.
pub fn run(plan: &Plan, mut log: impl FnMut(&str)) -> Result<Outcome, String> {
    let variant = plan.variant;
    let set = &plan.strategies;
    let mut per_seed: Vec<Vec<Played>> = vec![Vec::new(); 5];
    let mut pass = 0;
    let (included, excluded, fitted, spec, all_games, rates, matrix, spreads) = loop {
        pass += 1;
        let target = plan.games_per_seed << (pass - 1);
        for (k, seed) in plan.seeds.iter().enumerate() {
            let todo = plan.schedule(*seed, target);
            let have = per_seed[k].len();
            log(&format!(
                "pass {pass}: seed {seed}: playing games {have}..{target}"
            ));
            let more = play_all(variant, &todo[have..], plan.threads);
            per_seed[k].extend(more);
        }
        let all_games: Vec<Played> = per_seed.iter().flatten().copied().collect();
        let (rates, matrix) = win_matrix(variant, set, &all_games);
        let included: Vec<usize> = set
            .iter()
            .zip(&rates)
            .filter(|(_, r)| r.wins / r.games as f64 >= 0.01)
            .map(|(i, _)| *i)
            .collect();
        let excluded: Vec<String> = set
            .iter()
            .zip(&rates)
            .filter(|(i, _)| !included.contains(i))
            .map(|(_, r)| r.parameter_id.clone())
            .collect();
        let spec = spec_for(variant, &included);
        let fitted = fit(&spec, &observations(&all_games, &included)).map_err(|e| e.to_string())?;
        let mut spreads: Vec<SeedSpread> = spec
            .parameters
            .iter()
            .map(|p| SeedSpread {
                parameter_id: p.id.clone(),
                estimates: Vec::new(),
            })
            .collect();
        for games in &per_seed {
            let f = fit(&spec, &observations(games, &included)).map_err(|e| e.to_string())?;
            for (s, e) in spreads.iter_mut().zip(&f.estimates) {
                s.estimates.push(e.latent);
            }
        }
        let (worst, widest) = spreads
            .iter()
            .map(|s| {
                let spread = s
                    .estimates
                    .iter()
                    .copied()
                    .fold(f64::NEG_INFINITY, f64::max)
                    - s.estimates.iter().copied().fold(f64::INFINITY, f64::min);
                (spread, s.parameter_id.as_str())
            })
            .fold((0.0, ""), |a, b| if b.0 > a.0 { b } else { a });
        log(&format!(
            "pass {pass}: {} fitting games, widest seed spread {worst:.1} ({widest}), excluded {excluded:?}",
            all_games.len()
        ));
        for s in &spreads {
            let est: Vec<String> = s.estimates.iter().map(|e| format!("{e:.0}")).collect();
            log(&format!("  {}: {}", s.parameter_id, est.join(" ")));
        }
        if worst <= 25.0 || pass >= plan.max_passes {
            break (
                included, excluded, fitted, spec, all_games, rates, matrix, spreads,
            );
        }
    };

    log("held-out games");
    let held_games = play_all(
        variant,
        &plan.schedule(plan.held_out_seed, plan.held_out_games),
        plan.threads,
    );
    let held = observations(&held_games, &included);
    let (held_loss, baseline) =
        held_out_log_loss(&spec, &fitted, &held).map_err(|e| e.to_string())?;
    let latent = |s: usize| {
        let i = included.iter().position(|i| *i == s)?;
        Some(fitted.estimates[i].latent)
    };
    let mut cells = Vec::new();
    for (k, &a) in set.iter().enumerate() {
        for &b in &set[k + 1..] {
            let (Some(la), Some(lb)) = (latent(a), latent(b)) else {
                continue;
            };
            let mut score = 0.0;
            let mut games = 0u64;
            for g in &held_games {
                if (g.south, g.north) == (a, b) {
                    score += g.south_score;
                    games += 1;
                } else if (g.south, g.north) == (b, a) {
                    score += 1.0 - g.south_score;
                    games += 1;
                }
            }
            if games == 0 {
                continue;
            }
            cells.push(HeldOutCell {
                id: format!("{}:{}", spec_id(variant, a), spec_id(variant, b)),
                games,
                observed: score / games as f64,
                predicted: glicko_expectation(la - lb),
            });
        }
    }

    log("probe games");
    let probe = probe(plan, &spec, &fitted, &included)?;

    log("synthetic recovery");
    let truth: Vec<f64> = fitted.estimates.iter().map(|e| e.latent).collect();
    let mut rng = SeededLineups::new(plan.held_out_seed ^ 0x5EC0_7E57);
    let synthetic: Vec<Observation> = all_games
        .iter()
        .filter_map(|g| {
            let a = included.iter().position(|i| *i == g.south)?;
            let b = included.iter().position(|i| *i == g.north)?;
            let p = glicko_expectation(truth[a] - truth[b]);
            Some(duel(a, b, if uniform(&mut rng) < p { 1.0 } else { 0.0 }))
        })
        .collect();
    let refit = fit(&spec, &synthetic).map_err(|e| e.to_string())?;
    let synthetic_recovery = refit
        .estimates
        .iter()
        .zip(&truth)
        .map(|(e, t)| Recovery {
            parameter_id: e.id.clone(),
            truth: *t,
            fitted: e.latent,
            standard_error: e.standard_error,
        })
        .collect();

    log("golden replay");
    let golden_len = plan.golden_games.min(per_seed[0].len());
    let golden_first = golden(&spec, &per_seed[0][..golden_len], &included)?;
    let replayed = play_all(
        variant,
        &plan.schedule(plan.seeds[0], golden_len),
        plan.threads,
    );
    let golden_again = golden(&spec, &replayed, &included)?;

    let draws = all_games.iter().filter(|g| g.south_score == 0.5).count();
    let mean_plies =
        all_games.iter().map(|g| f64::from(g.plies)).sum::<f64>() / all_games.len() as f64;
    let file = CalibrationFile {
        format_version: 1,
        algo_version: ALGORITHM_VERSION.into(),
        pool: rated_pool(variant),
        engine_build: plan.engine_build.clone(),
        rules_version: plan.rules_version.clone(),
        fitting_games: all_games.len() as u64,
        held_out_games: held_games.len() as u64,
        seeds: plan.seeds.to_vec(),
        held_out_seed: plan.held_out_seed,
        spec,
        fit: fitted,
        excluded_strategies: excluded,
        win_rates: rates,
        acceptance: Acceptance {
            held_out_cells: cells,
            held_out_log_loss: held_loss,
            equal_strength_log_loss: baseline,
            probe,
            synthetic_recovery,
            golden_games: golden_len as u64,
            golden_sha256: golden_first,
            repeated_golden_sha256: golden_again,
            seed_spreads: spreads,
        },
    };
    let accepted = validate_import(&file, &plan.engine_build, &plan.rules_version)
        .map_err(|e| format!("acceptance failed: {e}"));
    Ok(Outcome {
        accepted,
        file,
        matrix,
        passes: pass,
        mean_plies,
        draws,
        omitted: plan.omitted.clone(),
    })
}

fn spec_id(variant: Variant, strategy: usize) -> String {
    strategy_id(variant, Difficulty::ALL[strategy])
}

/// The bytes a golden run is judged on: every game and the fit over them.
fn golden(spec: &FitSpec, games: &[Played], included: &[usize]) -> Result<String, String> {
    let fitted = fit(spec, &observations(games, included)).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec(&(games, &fitted)).map_err(|e| e.to_string())?;
    Ok(sha256_hex(&bytes))
}

/// The live-path probe: the non-anchor bot fitted closest to the anchor
/// plays real games against every other included bot as if it were a new
/// human, rated by the live `update_glicko` against their fixed values.
fn probe(plan: &Plan, spec: &FitSpec, fitted: &Fit, included: &[usize]) -> Result<Probe, String> {
    let probe_at = (0..included.len())
        .filter(|i| *i != spec.anchor)
        .min_by(|a, b| {
            let d = |i: usize| (fitted.estimates[i].latent - 1500.0).abs();
            d(*a).total_cmp(&d(*b))
        })
        .ok_or("no bot to probe")?;
    let opponents: Vec<usize> = (0..included.len()).filter(|i| *i != probe_at).collect();
    let mut rng = SeededLineups::new(plan.probe_seed);
    let games: Vec<(usize, usize, u64)> = (0..plan.probe_games)
        .map(|i| {
            let opponent = included[opponents[i % opponents.len()]];
            let me = included[probe_at];
            let seed = rng.next_u64();
            if (i / opponents.len()).is_multiple_of(2) {
                (me, opponent, seed)
            } else {
                (opponent, me, seed)
            }
        })
        .collect();
    let played = play_all(plan.variant, &games, plan.threads);
    let me = included[probe_at];
    let mut human = GlickoRating::default();
    for (ended, g) in played.iter().enumerate() {
        let (opponent, my_score) = if g.south == me {
            (g.north, g.south_score)
        } else {
            (g.south, 1.0 - g.south_score)
        };
        let estimate = &fitted.estimates[included
            .iter()
            .position(|i| *i == opponent)
            .expect("included")];
        let anchor = GlickoRating {
            r: estimate.latent,
            rd: estimate.fixed_uncertainty,
            ..Default::default()
        };
        let score = if my_score == 1.0 {
            Score::Win
        } else if my_score == 0.0 {
            Score::Loss
        } else {
            Score::Draw
        };
        human = update_glicko(human, anchor, score, ended as i64, false, true)
            .map_err(|e| e.to_string())?
            .0;
    }
    Ok(Probe {
        parameter_id: fitted.estimates[probe_at].id.clone(),
        games: played.len() as u64,
        final_display: human.r,
        fitted_display: fitted.estimates[probe_at].latent,
        final_rd: human.rd,
    })
}

/// A Markdown summary of one pool's calibration.
pub fn report(outcome: &Outcome) -> String {
    let f = &outcome.file;
    let mut out = String::new();
    out.push_str(&format!("## `{}`\n\n", f.pool));
    out.push_str(&format!(
        "{} fitting games over seeds {:?} ({} pass{}), {} held-out games (seed {}); \
         {} draws; {:.0} plies per game on average.\n\n",
        f.fitting_games,
        f.seeds,
        outcome.passes,
        if outcome.passes == 1 { "" } else { "es" },
        f.held_out_games,
        f.held_out_seed,
        outcome.draws,
        outcome.mean_plies,
    ));
    out.push_str("| Bot | Rating | SE | 95 % interval | Fixed RD | Seed estimates |\n");
    out.push_str("|---|---:|---:|---|---:|---|\n");
    let spreads: BTreeMap<_, _> = f
        .acceptance
        .seed_spreads
        .iter()
        .map(|s| (s.parameter_id.as_str(), &s.estimates))
        .collect();
    for e in &f.fit.estimates {
        let seeds = spreads
            .get(e.id.as_str())
            .map(|v| {
                v.iter()
                    .map(|x| format!("{x:.0}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default();
        out.push_str(&format!(
            "| `{}`{} | {:.0} | {:.1} | {:.0}–{:.0} | {:.1} | {} |\n",
            e.id,
            if f.spec.parameters[f.spec.anchor].id == e.id {
                " (anchor)"
            } else {
                ""
            },
            e.latent,
            e.standard_error,
            e.interval_95[0],
            e.interval_95[1],
            e.fixed_uncertainty,
            seeds,
        ));
    }
    if !f.excluded_strategies.is_empty() {
        out.push_str(&format!(
            "\nExcluded (below a 1 % win rate): {}.\n",
            f.excluded_strategies.join(", ")
        ));
    }
    for (id, why) in &outcome.omitted {
        out.push_str(&format!(
            "\nNot calibrated: `{id}`. {why} Rated games against it are unrated \
             (`missing_calibration`).\n"
        ));
    }
    out.push_str("\nWin rates (draws count ½):\n\n| Bot | Games | Score |\n|---|---:|---:|\n");
    for r in &f.win_rates {
        out.push_str(&format!(
            "| `{}` | {} | {:.1} % |\n",
            r.parameter_id,
            r.games,
            100.0 * r.wins / r.games as f64
        ));
    }
    let m = &outcome.matrix;
    out.push_str("\nRow's mean score against column (fitting games):\n\n| |");
    for s in &m.strategies {
        out.push_str(&format!(" `{s}` |"));
    }
    out.push_str("\n|---|");
    out.push_str(&"---:|".repeat(m.strategies.len()));
    out.push('\n');
    for (a, s) in m.strategies.iter().enumerate() {
        out.push_str(&format!("| `{s}` |"));
        for score in &m.score[a] {
            match score {
                Some(x) => out.push_str(&format!(" {:.3} |", x)),
                None => out.push_str(" — |"),
            }
        }
        out.push('\n');
    }
    let a = &f.acceptance;
    out.push_str(&format!(
        "\nAcceptance: held-out log-loss {:.4} vs {:.4} with equal bots; \
         probe `{}` ended at {:.0} (RD {:.0}) against its fitted {:.0} after {} games; \
         golden {}-game replay sha256 `{}`.\n\n",
        a.held_out_log_loss,
        a.equal_strength_log_loss,
        a.probe.parameter_id,
        a.probe.final_display,
        a.probe.final_rd,
        a.probe.fitted_display,
        a.probe.games,
        a.golden_games,
        a.golden_sha256,
    ));
    out.push_str("| Held-out pair | Games | Observed | Predicted |\n|---|---:|---:|---:|\n");
    for c in &a.held_out_cells {
        out.push_str(&format!(
            "| `{}` | {} | {:.3} | {:.3} |\n",
            c.id, c.games, c.observed, c.predicted
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedules_extend_as_prefixes_and_alternate_seats() {
        let short = schedule(4, 7, 30);
        let long = schedule(4, 7, 60);
        assert_eq!(short[..], long[..30]);
        let first_round: Vec<_> = long[..6].iter().map(|g| (g.0, g.1)).collect();
        let second_round: Vec<_> = long[6..12].iter().map(|g| (g.1, g.0)).collect();
        assert_eq!(first_round, second_round);
    }

    #[test]
    fn games_are_deterministic_from_their_seed() {
        for variant in Variant::ALL {
            let a = play(variant, 0, 1, 42);
            assert_eq!(a, play(variant, 0, 1, 42));
            assert!(a.plies > 0);
        }
    }
}
