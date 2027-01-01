//! Postgame analysis. Only the replay driver sees the record. Evaluators receive
//! the mover's live view, before the action; combat is attached afterwards.
use crate::{AnyRecord, Difficulty, GameError, Outcome, Phase, Player};
use serde::Serialize;

#[derive(Debug, Serialize, PartialEq)]
#[serde(untagged)]
pub enum Rank {
    Ds(crate::PieceKind),
    Stratego(crate::stratego::Kind),
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Candidate {
    pub rank: Option<Rank>,
    pub from: (u8, u8),
    pub to: (u8, u8),
    pub score: f32,
    /// Attacker wins, exchange, attacker loses.
    pub fight: Option<[f32; 3]>,
    pub safety_gain: Option<f32>,
    pub reply_cost: f32,
}

pub(crate) fn bucket(outcome: Outcome) -> usize {
    match outcome {
        Outcome::AttackerWins => 0,
        Outcome::BothRemoved => 1,
        Outcome::DefenderWins => 2,
    }
}

#[derive(Debug, Serialize)]
pub struct Decision {
    pub step: usize,
    pub player: Player,
    pub choices: usize,
    pub played: Candidate,
    pub alternative: Candidate,
    pub quality: f32,
    pub outcome: Option<Outcome>,
}

fn compare(
    step: usize,
    player: Player,
    mut options: Vec<Candidate>,
    index: usize,
) -> Option<Decision> {
    let choices = options.len();
    if choices < 2 {
        return None;
    }
    let played = options.swap_remove(index);
    options.sort_by(|a, b| b.score.total_cmp(&a.score));
    let alternative = options.remove(0);
    let best = alternative.score.max(played.score);
    let worst = options
        .last()
        .unwrap_or(&alternative)
        .score
        .min(played.score);
    // Ignore near-identical options. Bound the influence of terminal scores.
    if best - worst < 1.0 {
        return None;
    }
    let quality = 1.0 / (1.0 + (best - played.score) / 10.0);
    Some(Decision {
        step,
        player,
        choices,
        played,
        alternative,
        quality,
        outcome: None,
    })
}

pub fn analyze(record: &AnyRecord) -> Result<Vec<Decision>, GameError> {
    let mut rows = Vec::new();
    macro_rules! replay {
        ($mode:ident,$record:expr) => {{
            use $mode::{Action, Bot, Game};
            let mut game = Game::from_record_until($record, 0)?;
            let mut judges =
                [Player::South, Player::North].map(|p| Bot::new(Difficulty::General, p, 71));
            for (i, action) in $record.actions.iter().enumerate() {
                if let Action::Move { player, mv } = *action {
                    let view = game.view(Some(player));
                    let index = view
                        .legal_moves
                        .iter()
                        .position(|m| *m == mv)
                        .ok_or(GameError::IllegalMove)?;
                    let scores = judges[player.index()].evaluate_choices(&view);
                    let decision = compare(i + 1, player, scores, index);
                    let report = game.play(player, mv)?;
                    if let Some(mut row) = decision {
                        row.outcome = report.combat.map(|c| c.outcome);
                        rows.push(row);
                    }
                } else {
                    game.apply(*action)?;
                }
            }
            if game.phase() != Phase::Over {
                return Err(GameError::WrongPhase);
            }
        }};
    }
    use crate as ds;
    use crate::stratego;
    match record {
        AnyRecord::Ds(r) => replay!(ds, r),
        AnyRecord::Stratego(r) => replay!(stratego, r),
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{self as ds, stratego};

    #[test]
    fn forced_and_indistinguishable_moves_are_excluded() {
        let candidate = |score| Candidate {
            score,
            ..Default::default()
        };
        assert!(compare(1, Player::South, vec![candidate(4.)], 0).is_none());
        assert!(compare(1, Player::South, vec![candidate(4.), candidate(4.2)], 1).is_none());
        let row = compare(
            1,
            Player::South,
            vec![candidate(4.), candidate(14.), candidate(8.)],
            0,
        )
        .unwrap();
        assert_eq!(row.alternative.score, 14.);
        assert_eq!(row.quality, 0.5);
    }

    #[test]
    fn reviews_only_completed_games_and_compares_real_legal_moves() {
        macro_rules! check {
            ($mode:ident,$variant:ident) => {{
                use $mode::{Bot, Game};
                let mut game = Game::new_random(Default::default(), 54);
                let mut bots = Player::BOTH.map(|p| Bot::new(Difficulty::Sergeant, p, 45));
                let mut positions = Vec::new();
                while game.phase() != Phase::Over && game.ply() < 60 {
                    let p = game.turn();
                    let view = game.view(Some(p));
                    let mv = bots[p.index()].choose_move(&view).unwrap();
                    let report = game.play(p, mv).unwrap();
                    positions.push((view, mv, report));
                }
                if game.phase() != Phase::Over {
                    game.resign(game.turn()).unwrap();
                }
                let mut record = game.record().unwrap();
                let rows = analyze(&AnyRecord::$variant(record.clone())).unwrap();
                assert!(rows.iter().any(|r| r.outcome.is_some()));
                for r in rows {
                    let (view, mv, report) = &positions[r.step - 1];
                    assert_eq!(r.played.from, (mv.from.row(), mv.from.col()));
                    assert_eq!(r.played.to, (mv.to.row(), mv.to.col()));
                    assert_eq!(r.outcome, report.combat.map(|c| c.outcome));
                    assert_eq!(r.played.fight.is_some(), r.outcome.is_some());
                    if let Some(odds) = r.played.fight {
                        assert!((odds.iter().sum::<f32>() - 1.).abs() < 0.001);
                    }
                    assert!(view.legal_moves.iter().any(|m| m != mv
                        && r.alternative.from == (m.from.row(), m.from.col())
                        && r.alternative.to == (m.to.row(), m.to.col())));
                }
                record.actions.pop();
                assert!(analyze(&AnyRecord::$variant(record)).is_err());
            }};
        }
        check!(ds, Ds);
        check!(stratego, Stratego);
    }

    #[test]
    fn changing_unseen_ranks_cannot_change_the_first_decision() {
        let mut game = stratego::Game::new_random(Default::default(), 42);
        let mv = game.view(Some(Player::South)).legal_moves[0];
        game.play(Player::South, mv).unwrap();
        game.resign(Player::North).unwrap();
        let mut record = game.record().unwrap();
        let first = analyze(&AnyRecord::Stratego(record.clone())).unwrap();
        let ranks = &mut record.layouts.north;
        let other = ranks.iter().position(|p| p.kind != ranks[0].kind).unwrap();
        (ranks[0].kind, ranks[other].kind) = (ranks[other].kind, ranks[0].kind);
        let second = analyze(&AnyRecord::Stratego(record)).unwrap();
        assert_eq!(first[0].played, second[0].played);
        assert_eq!(first[0].alternative, second[0].alternative);
    }
}
