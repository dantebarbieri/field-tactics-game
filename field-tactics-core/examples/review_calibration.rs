//! Reproduce the review scale. Equal games per ordered pair including self-play.
use field_tactics_core::{self as ds, AnyRecord, Difficulty, Phase, Player, review, stratego};

fn main() {
    macro_rules! measure {
        ($mode:ident,$variant:ident,$levels:expr,$rounds:expr) => {{
            use $mode::{Bot, Game};
            let mut results = [const { Vec::new() }; 4];
            let mut seed = 81000;
            for _ in 0..$rounds {
                for &a in $levels {
                    for &b in $levels {
                        seed += 1;
                        let mut game = Game::new_random(Default::default(), seed);
                        let mut bots = [
                            Bot::new(a, Player::South, seed + 10000),
                            Bot::new(b, Player::North, seed + 20000),
                        ];
                        while game.phase() != Phase::Over {
                            if game.ply() >= 1500 {
                                game.resign(game.turn()).unwrap();
                                break;
                            }
                            bots[game.turn().index()].take_turn(&mut game).unwrap();
                        }
                        let rows =
                            review::analyze(&AnyRecord::$variant(game.record().unwrap())).unwrap();
                        for player in Player::BOTH {
                            let q: Vec<_> = rows
                                .iter()
                                .filter(|r| r.player == player)
                                .map(|r| r.quality)
                                .collect();
                            if q.len() >= 15 {
                                results[[a, b][player.index()] as usize]
                                    .push(q.iter().sum::<f32>() / q.len() as f32);
                            }
                        }
                    }
                }
            }
            for &level in $levels {
                let q = &results[level as usize];
                let n = q.len() as f32;
                let mean = q.iter().sum::<f32>() / n;
                let sd = (q.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / (n - 1.)).sqrt();
                println!(
                    "{} {level:?}: n={n} mean={mean:.5} sd={sd:.5}",
                    stringify!($mode)
                );
            }
        }};
    }
    measure!(stratego, Stratego, &Difficulty::ALL[1..], 24);
    measure!(ds, Ds, &Difficulty::ALL, 10);
}
