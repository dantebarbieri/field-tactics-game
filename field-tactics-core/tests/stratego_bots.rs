//! The Stratego computer opponent: it finishes games, plays only legal moves
//! from its own view, and the stronger tiers beat a random player.

use field_tactics_core::stratego::{Bot, Game, RuleSet};
use field_tactics_core::{Difficulty, EndReason, Phase, Player};

/// Classic Stratego has no automatic cutoff, so the harness bounds its own
/// games with an explicit opt-in stall guard.
fn bounded_rules() -> RuleSet {
    RuleSet {
        idle_plies_draw: Some(400),
    }
}

fn play(seed: u64, south: Difficulty, north: Difficulty) -> Game {
    let mut game = Game::new(bounded_rules(), seed);
    let mut bots = [
        Bot::new(south, Player::South, seed),
        Bot::new(north, Player::North, seed ^ 1),
    ];
    for bot in &bots {
        bot.set_up(&mut game).unwrap();
    }
    assert_eq!(game.phase(), Phase::Play);
    let mut guard = 0;
    while game.phase() == Phase::Play {
        let mover = if game.turn() == Player::South { 0 } else { 1 };
        // Both bots watch every view, so each sees the other's reveals.
        let other = 1 - mover;
        let spectate = game.view(Some(bots[other].player()));
        bots[other].choose_move(&spectate);
        let report = bots[mover].take_turn(&mut game).unwrap();
        assert_eq!(report.mover, bots[mover].player());
        guard += 1;
        assert!(guard < 2000, "the game never ended");
    }
    game
}

#[test]
fn every_tier_finishes_a_game_with_legal_moves() {
    for (i, difficulty) in Difficulty::ALL.into_iter().enumerate() {
        let game = play(100 + i as u64, difficulty, difficulty);
        assert_eq!(game.phase(), Phase::Over);
        assert!(game.result().is_some());
    }
}

#[test]
fn a_bot_only_ever_picks_from_the_legal_moves_it_was_given() {
    let mut game = Game::new_random(RuleSet::default(), 9);
    let mut bot = Bot::new(Difficulty::Commander, Player::South, 9);
    let view = game.view(Some(Player::South));
    let pick = bot.choose_move(&view).unwrap();
    assert!(view.legal_moves.contains(&pick));
    // It declines when it is not its turn.
    let blue = game.view(Some(Player::North));
    assert!(bot.choose_move(&blue).is_none());
    game.play(Player::South, pick).unwrap();
}

#[test]
fn the_general_beats_a_recruit_more_often_than_not() {
    let mut general = 0;
    let mut recruit = 0;
    for seed in 0..8u64 {
        let (south, north) = if seed % 2 == 0 {
            (Difficulty::General, Difficulty::Recruit)
        } else {
            (Difficulty::Recruit, Difficulty::General)
        };
        let game = play(seed + 40, south, north);
        let result = game.result().unwrap();
        if let Some(winner) = result.winner {
            let general_seat = if seed % 2 == 0 {
                Player::South
            } else {
                Player::North
            };
            if winner == general_seat {
                general += 1;
            } else {
                recruit += 1;
            }
        } else {
            assert_eq!(result.reason, EndReason::IdleLimit);
        }
    }
    assert!(
        general > recruit,
        "general won {general}, recruit won {recruit}"
    );
}
