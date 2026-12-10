//! A bot rebuilt from a game record mid-game plays exactly the moves the
//! original bot would have, in both modes: decisions draw from a fresh
//! per-decision generator and memory is derived from the bot's own views.
//! This is what lets a server resume a bot game after a restart.

use field_tactics_core::rng::Rng;
use field_tactics_core::{Bot, Difficulty, Game, Phase, Player, RuleSet, stratego};

const CUTS: [usize; 4] = [0, 7, 40, 101];

#[test]
fn a_field_tactics_bot_resumed_mid_game_plays_the_same_moves() {
    for difficulty in [Difficulty::Recruit, Difficulty::Sergeant] {
        let seed = 77;
        let mut game = Game::new_random(RuleSet::default(), seed);
        let mut bots = Player::BOTH.map(|p| Bot::new(difficulty, p, seed));
        let mut moves = Vec::new();
        while game.phase() == Phase::Play && moves.len() < 140 {
            let mover = game.turn().index();
            let view = game.view(Some(game.turn()));
            let mv = bots[mover].choose_move(&view).unwrap();
            game.play(game.turn(), mv).unwrap();
            moves.push(mv);
        }
        let record = game.record().unwrap();
        for cut in CUTS.into_iter().filter(|&cut| cut < moves.len()) {
            let mut replay = Game::from_record_until(&record, cut).unwrap();
            let mut resumed =
                Player::BOTH.map(|p| Bot::resume(difficulty, p, seed, &record, cut).unwrap());
            for (ply, expected) in moves.iter().enumerate().skip(cut).take(30) {
                let mover = replay.turn();
                let mv = resumed[mover.index()]
                    .choose_move(&replay.view(Some(mover)))
                    .unwrap();
                assert_eq!(mv, *expected, "{difficulty:?}: cut {cut}, ply {ply}");
                replay.play(mover, mv).unwrap();
            }
        }
    }
}

#[test]
fn a_stratego_bot_resumed_mid_game_plays_the_same_moves() {
    for difficulty in Difficulty::ALL {
        let seed = 91;
        let rules = stratego::RuleSet {
            idle_plies_draw: Some(400),
        };
        let mut game = stratego::Game::new_random(rules, seed);
        let mut bots = Player::BOTH.map(|p| stratego::Bot::new(difficulty, p, seed));
        let mut moves = Vec::new();
        while game.phase() == Phase::Play && moves.len() < 200 {
            let mover = game.turn().index();
            let view = game.view(Some(game.turn()));
            let mv = bots[mover].choose_move(&view).unwrap();
            game.play(game.turn(), mv).unwrap();
            moves.push(mv);
        }
        let record = game.record().unwrap();
        for cut in CUTS.into_iter().filter(|&cut| cut < moves.len()) {
            let mut replay = stratego::Game::from_record_until(&record, cut).unwrap();
            let mut resumed = Player::BOTH
                .map(|p| stratego::Bot::resume(difficulty, p, seed, &record, cut).unwrap());
            for (ply, expected) in moves.iter().enumerate().skip(cut).take(40) {
                let mover = replay.turn();
                let mv = resumed[mover.index()]
                    .choose_move(&replay.view(Some(mover)))
                    .unwrap();
                assert_eq!(mv, *expected, "{difficulty:?}: cut {cut}, ply {ply}");
                replay.play(mover, mv).unwrap();
            }
        }
    }
}

#[test]
fn a_decision_draws_nothing_from_the_game_and_repeats_exactly() {
    let game = Game::new_random(RuleSet::default(), 5);
    let view = game.view(Some(game.turn()));
    let a = Bot::new(Difficulty::Commander, game.turn(), 5).choose_move(&view);
    let b = Bot::new(Difficulty::Commander, game.turn(), 5).choose_move(&view);
    assert_eq!(a, b);
    let mut x = Rng::for_decision(5, 3, 0);
    let mut y = Rng::for_decision(5, 3, 1);
    let mut z = Rng::for_decision(5, 4, 0);
    let (x, y, z) = (x.next_u64(), y.next_u64(), z.next_u64());
    assert!(x != y && x != z && y != z);
}
