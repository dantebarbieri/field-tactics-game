//! Bot-versus-bot games, for tuning the bots and for the simulator page.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::bot::{Bot, Difficulty};
use crate::game::{EndReason, Game, Phase, RuleSet};
use crate::types::Player;

/// Safety net for rule sets that switch the idle-turn draw off.
const MAX_PLIES: u32 = 4_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct GameSummary {
    pub winner: Option<Player>,
    /// `None` only when the ply cap was hit.
    pub reason: Option<EndReason>,
    pub plies: u32,
    pub first: Player,
}

pub fn play_game(rules: RuleSet, seed: u64, south: Difficulty, north: Difficulty) -> GameSummary {
    let mut game = Game::new_random(rules, seed);
    let mut bots = [
        Bot::new(south, Player::South, seed),
        Bot::new(north, Player::North, seed),
    ];
    let first = game.turn();
    while game.phase() == Phase::Play && game.ply() < MAX_PLIES {
        let bot = &mut bots[game.turn().index()];
        bot.take_turn(&mut game)
            .expect("a bot always has a legal move in a game in play");
    }
    let result = game.result();
    GameSummary {
        winner: result.and_then(|r| r.winner),
        reason: result.map(|r| r.reason),
        plies: game.ply(),
        first,
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct MatchStats {
    pub games: u32,
    pub a_wins: u32,
    pub b_wins: u32,
    pub draws: u32,
    pub average_plies: f32,
    pub first_player_wins: u32,
    pub reasons: BTreeMap<String, u32>,
}

/// Matches the snake_case names `EndReason` serializes to.
fn reason_name(reason: EndReason) -> &'static str {
    match reason {
        EndReason::HeadquartersEntered => "headquarters_entered",
        EndReason::NoPieces => "no_pieces",
        EndReason::NoMoves => "no_moves",
        EndReason::Resigned => "resigned",
        EndReason::Timeout => "timeout",
        EndReason::IdleLimit => "idle_limit",
        EndReason::MutualAnnihilation => "mutual_annihilation",
        EndReason::FlagCaptured => "flag_captured",
    }
}

/// `a` and `b` play `games` games, swapping sides every game.
pub fn run_match(
    rules: RuleSet,
    a: Difficulty,
    b: Difficulty,
    games: u32,
    seed: u64,
) -> MatchStats {
    let mut stats = MatchStats::default();
    let mut total_plies = 0u64;
    for game in 0..games {
        let a_is_south = game % 2 == 0;
        let (south, north) = if a_is_south { (a, b) } else { (b, a) };
        let summary = play_game(rules, seed.wrapping_add(game as u64), south, north);
        stats.games += 1;
        total_plies += summary.plies as u64;
        match summary.winner {
            Some(winner) => {
                let a_won = (winner == Player::South) == a_is_south;
                if a_won {
                    stats.a_wins += 1;
                } else {
                    stats.b_wins += 1;
                }
                if winner == summary.first {
                    stats.first_player_wins += 1;
                }
            }
            None => stats.draws += 1,
        }
        let reason = summary.reason.map_or("ply_cap", reason_name);
        *stats.reasons.entry(reason.to_string()).or_default() += 1;
    }
    if games > 0 {
        stats.average_plies = total_plies as f32 / games as f32;
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_names_match_the_serialized_names() {
        for reason in [
            EndReason::HeadquartersEntered,
            EndReason::NoPieces,
            EndReason::NoMoves,
            EndReason::Resigned,
            EndReason::Timeout,
            EndReason::IdleLimit,
            EndReason::MutualAnnihilation,
            EndReason::FlagCaptured,
        ] {
            let serialized = serde_json::to_value(reason).unwrap();
            assert_eq!(serialized, reason_name(reason));
        }
    }

    #[test]
    fn every_tier_finishes_a_game() {
        for difficulty in Difficulty::ALL {
            let summary = play_game(RuleSet::default(), 4, difficulty, Difficulty::Recruit);
            assert!(summary.reason.is_some(), "{difficulty:?}");
        }
    }

    #[test]
    fn a_search_bot_beats_the_recruit_over_a_handful_of_games() {
        let stats = run_match(
            RuleSet::default(),
            Difficulty::Commander,
            Difficulty::Recruit,
            10,
            100,
        );
        assert_eq!(stats.games, 10);
        assert!(
            stats.a_wins > stats.b_wins,
            "Commander {} - Recruit {} (draws {})",
            stats.a_wins,
            stats.b_wins,
            stats.draws
        );
    }
}
