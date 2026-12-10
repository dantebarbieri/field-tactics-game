//! The engine bots as online players: their strategy ids (one per mode and
//! difficulty, as `bots.json` lists them for `accounts-admin bots sync`) and
//! how a seat's bot is seeded.
//!
//! A bot only ever sees its own seat's redacted view, and every decision
//! draws from the core's per-decision RNG, so a bot rebuilt after a restart
//! plays exactly as the one before it.

use field_tactics_core::{Difficulty, Player, Variant};

use crate::room::variant_name;

/// The version of every bot strategy. Bump it (and `bots.json`) whenever a
/// bot's play changes, so its account's rating is recalibrated.
pub const STRATEGY_VERSION: &str = "1";

pub fn difficulty_name(difficulty: Difficulty) -> &'static str {
    match difficulty {
        Difficulty::Recruit => "recruit",
        Difficulty::Sergeant => "sergeant",
        Difficulty::Commander => "commander",
        Difficulty::General => "general",
    }
}

pub fn parse_difficulty(name: &str) -> Option<Difficulty> {
    Difficulty::ALL
        .into_iter()
        .find(|d| difficulty_name(*d) == name)
}

/// The strategy id of a bot: `fieldtactics-general`, `stratego-recruit`, ...
pub fn strategy_id(variant: Variant, difficulty: Difficulty) -> String {
    format!("{}-{}", variant_name(variant), difficulty_name(difficulty))
}

/// The mode and difficulty of a strategy id.
pub fn parse_strategy(strategy: &str) -> Option<(Variant, Difficulty)> {
    let (variant, difficulty) = strategy.split_once('-')?;
    let variant = Variant::ALL
        .into_iter()
        .find(|v| variant_name(*v) == variant)?;
    Some((variant, parse_difficulty(difficulty)?))
}

/// The name a bot seat shows when accounts has no account for it.
pub fn default_name(difficulty: Difficulty) -> String {
    let name = difficulty_name(difficulty);
    let mut chars = name.chars();
    let first = chars.next().map(|c| c.to_ascii_uppercase());
    format!("{}{} (bot)", first.unwrap_or_default(), chars.as_str())
}

/// The seed a seat's bot decides with: derived from the game's secret seed,
/// so it is fixed for the game but cannot be guessed from outside.
pub fn bot_seed(game_seed: u64, seat: Player) -> u64 {
    let salt = match seat {
        Player::South => 0x5EED_B07A_0000_0001,
        Player::North => 0x5EED_B07A_0000_0002,
    };
    splitmix(game_seed ^ salt)
}

fn splitmix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::collections::BTreeSet;

    #[test]
    fn strategy_ids_round_trip() {
        for variant in Variant::ALL {
            for difficulty in Difficulty::ALL {
                let id = strategy_id(variant, difficulty);
                assert_eq!(parse_strategy(&id), Some((variant, difficulty)), "{id}");
            }
        }
        assert_eq!(parse_strategy("chess-general"), None);
        assert_eq!(parse_strategy("stratego-grandmaster"), None);
        assert_eq!(parse_strategy("stratego"), None);
    }

    #[test]
    fn seats_get_different_seeds() {
        assert_ne!(bot_seed(7, Player::South), bot_seed(7, Player::North));
        assert_ne!(bot_seed(7, Player::South), bot_seed(8, Player::South));
    }

    /// `bots.json` (the accounts bot manifest) lists exactly the bots this
    /// server can seat, at the current strategy version, with names
    /// accounts-admin accepts.
    #[test]
    fn the_bot_manifest_matches_the_engine() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../bots.json"))
            .expect("bots.json at the repository root");
        let manifest: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(manifest["game"], "stratego");
        let mut strategies = BTreeSet::new();
        let mut names = BTreeSet::new();
        for bot in manifest["bots"].as_array().unwrap() {
            let strategy = bot["strategy"].as_str().unwrap();
            assert!(parse_strategy(strategy).is_some(), "{strategy}");
            assert_eq!(bot["version"], STRATEGY_VERSION, "{strategy}");
            assert!(strategies.insert(strategy.to_string()), "{strategy} twice");
            let name = bot["name"].as_str().unwrap();
            assert!((3..=20).contains(&name.len()), "{name}");
            assert!(
                name.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-'),
                "{name}"
            );
            assert!(names.insert(name.to_string()), "{name} twice");
            assert!(!bot["description"].as_str().unwrap().is_empty());
        }
        let expected: BTreeSet<String> = Variant::ALL
            .into_iter()
            .flat_map(|v| Difficulty::ALL.map(|d| strategy_id(v, d)))
            .collect();
        assert_eq!(strategies, expected);
    }
}
