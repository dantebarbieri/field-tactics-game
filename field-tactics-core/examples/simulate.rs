//! Bot tournament: `cargo run --release -p field-tactics-core --example simulate -- <a> <b> [games] [seed]`
//! where `<a>` and `<b>` are recruit, sergeant, commander or general.

use std::time::Instant;

use field_tactics_core::Difficulty;
use field_tactics_core::game::RuleSet;
use field_tactics_core::sim::run_match;

fn parse(name: &str) -> Difficulty {
    serde_json::from_value(serde_json::Value::String(name.to_lowercase()))
        .unwrap_or_else(|_| panic!("unknown difficulty {name:?}"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("usage: simulate <a> <b> [games] [seed]");
        std::process::exit(2);
    }
    let games = args.get(2).map_or(20, |s| s.parse().expect("games"));
    let seed = args.get(3).map_or(1, |s| s.parse().expect("seed"));
    let started = Instant::now();
    let stats = run_match(
        RuleSet::default(),
        parse(&args[0]),
        parse(&args[1]),
        games,
        seed,
    );
    println!("{}", serde_json::to_string_pretty(&stats).unwrap());
    println!(
        "{:.2?} total, {:.0?} per game",
        started.elapsed(),
        started.elapsed() / games.max(1)
    );
}
