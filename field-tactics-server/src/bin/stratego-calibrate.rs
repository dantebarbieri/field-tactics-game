//! `stratego-calibrate`: fits the fixed ratings of the engine bots for the
//! `stratego:1v1` and `fieldtactics:1v1` pools (design §7.6) and writes a
//! `calibration/<pool>.json` for `accounts-admin calibration import`, plus a
//! Markdown report. See docs/DEPLOYMENT.md, "Bot calibration".

use std::path::PathBuf;
use std::time::Instant;

use clap::Parser;
use field_tactics_core::{Difficulty, Variant};
use field_tactics_server::bots::strategy_id;
use field_tactics_server::calibrate::{self, Plan};

#[derive(Parser)]
#[command(about = "Calibrate the bot ratings of the Stratego pools")]
struct Args {
    /// Pools to calibrate: `stratego:1v1`, `fieldtactics:1v1`, or both.
    #[arg(long = "pool", default_values = ["stratego:1v1", "fieldtactics:1v1"])]
    pools: Vec<String>,
    /// The engine build the deployed accounts service is configured with
    /// (`ACCOUNTS_ENGINE_BUILD_STRATEGO`); the import refuses any other.
    #[arg(long)]
    engine_build: String,
    #[arg(long, default_value = "calibration")]
    out_dir: PathBuf,
    /// Worker threads (default: every core).
    #[arg(long)]
    threads: Option<usize>,
    /// Fitting games per seed in the first pass (production: 2000).
    #[arg(long, default_value_t = 2000)]
    games_per_seed: usize,
    /// Most doubling passes before giving up on the seed-spread test.
    #[arg(long, default_value_t = 6)]
    max_passes: u32,
    /// Bots to leave out, by strategy id (e.g. `stratego-recruit`), when
    /// their results do not fit the rating model; they stay uncalibrated.
    #[arg(long)]
    omit: Vec<String>,
    /// Only time `N` games of every pairing and exit.
    #[arg(long)]
    time: Option<usize>,
}

fn main() {
    let args = Args::parse();
    let threads = args.threads.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    });
    for pool in &args.pools {
        let variant = match pool.as_str() {
            "stratego:1v1" => Variant::Stratego,
            "fieldtactics:1v1" => Variant::FieldTactics,
            other => {
                eprintln!("unknown pool {other}");
                std::process::exit(2);
            }
        };
        if let Some(n) = args.time {
            time(variant, n, threads);
            continue;
        }
        let (strategies, omitted): (Vec<usize>, Vec<usize>) =
            (0..Difficulty::ALL.len()).partition(|i| {
                !args
                    .omit
                    .contains(&strategy_id(variant, Difficulty::ALL[*i]))
            });
        let plan = Plan {
            strategies,
            omitted: omitted
                .into_iter()
                .map(|i| {
                    (
                        strategy_id(variant, Difficulty::ALL[i]),
                        "Its results do not fit the rating model; see calibration/README.md."
                            .to_string(),
                    )
                })
                .collect(),
            games_per_seed: args.games_per_seed,
            max_passes: args.max_passes,
            ..Plan::production(variant, args.engine_build.clone(), threads)
        };
        let started = Instant::now();
        let outcome = match calibrate::run(&plan, |line| {
            eprintln!("[{pool} {:>6.0}s] {line}", started.elapsed().as_secs_f64())
        }) {
            Ok(outcome) => outcome,
            Err(error) => {
                eprintln!("{pool}: {error}");
                std::process::exit(1);
            }
        };
        std::fs::create_dir_all(&args.out_dir).expect("create the output directory");
        let mut stem = pool.replace(':', "-");
        if let Err(error) = &outcome.accepted {
            eprintln!("{pool}: {error}");
            stem.push_str(".rejected");
        }
        let json = serde_json::to_string_pretty(&outcome.file).expect("serialize");
        std::fs::write(args.out_dir.join(format!("{stem}.json")), json + "\n")
            .expect("write the calibration file");
        std::fs::write(
            args.out_dir.join(format!("{stem}.md")),
            calibrate::report(&outcome),
        )
        .expect("write the report");
        eprintln!("[{pool}] done in {:.0}s", started.elapsed().as_secs_f64());
        if outcome.accepted.is_err() {
            std::process::exit(1);
        }
    }
}

fn time(variant: Variant, n: usize, threads: usize) {
    let k = Difficulty::ALL.len();
    for a in 0..k {
        for b in 0..k {
            let games: Vec<_> = (0..n as u64).map(|s| (a, b, s + 1)).collect();
            let started = Instant::now();
            let played = calibrate::play_all(variant, &games, threads);
            let secs = started.elapsed().as_secs_f64();
            let score: f64 = played.iter().map(|g| g.south_score).sum::<f64>() / n as f64;
            let plies: f64 = played.iter().map(|g| f64::from(g.plies)).sum::<f64>() / n as f64;
            println!(
                "{} vs {}: {n} games in {secs:.1}s ({:.2} core-s/game), south score {score:.2}, {plies:.0} plies",
                strategy_id(variant, Difficulty::ALL[a]),
                strategy_id(variant, Difficulty::ALL[b]),
                secs * threads.min(n) as f64 / n as f64,
            );
        }
    }
}
