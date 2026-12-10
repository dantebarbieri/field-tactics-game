//! The beginner "hint" engine: which types each hidden piece could still be.
//!
//! It reads only what one viewer is allowed to know: their view (their own
//! pieces, captured pieces shown face-up) and the public move history (who
//! moved where, who fought whom and how it ended, and any types a Stratego
//! fight or Scout run showed). From that it narrows every hidden piece to the
//! types consistent with:
//!
//! - its movement: a piece that moved is not a Mine/Bomb or Flag, and could
//!   make that particular step;
//! - its fights against pieces of known type;
//! - the roster: every type has a fixed count, so if the other pieces must use
//!   up all the Generals, this one is not a General.
//!
//! The roster step is an exact check: a type stays listed only if some full
//! assignment of types to the side's pieces satisfies every constraint with
//! this piece holding it.

use std::collections::HashMap;

use serde::Serialize;

use crate::combat::{self, Outcome};
use crate::game::MoveReport as DsReport;
use crate::movegen::{MoveOptions, destinations};
use crate::stratego::{self, MoveReport as StReport};
use crate::types::{PieceKind, Player, Pos};
use crate::view::PlayerView as DsView;

/// The types one hidden piece could be, strongest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PieceHint<K> {
    pub id: u8,
    pub owner: Player,
    pub kinds: Vec<K>,
}

/// One public fact about a move, in a form both modes share.
struct Event<K> {
    mover: Player,
    id: u8,
    from: (u8, u8),
    to: (u8, u8),
    combat: Option<(u8, u8, Outcome)>,
    revealed: Vec<(u8, K)>,
}

trait Rules<K> {
    fn roster(&self) -> Vec<(K, u8)>;
    /// Could a piece of `kind` owned by `mover` step `from` → `to`?
    fn can_move(&self, kind: K, mover: Player, from: (u8, u8), to: (u8, u8)) -> bool;
    /// Is `outcome` possible when `attacker` strikes `defender`?
    fn outcome_possible(&self, attacker: K, defender: K, outcome: Outcome) -> bool;
}

struct DsRules(MoveOptions);

impl Rules<PieceKind> for DsRules {
    fn roster(&self) -> Vec<(PieceKind, u8)> {
        PieceKind::ALL
            .into_iter()
            .map(|kind| (kind, kind.roster_count()))
            .collect()
    }

    fn can_move(&self, kind: PieceKind, mover: Player, from: (u8, u8), to: (u8, u8)) -> bool {
        let (Some(from), Some(to)) = (Pos::new(from.0, from.1), Pos::new(to.0, to.1)) else {
            return true;
        };
        // On an empty board every slide reaches at least as far as it did on
        // the real one, so this never rules out the true type.
        !kind.is_immobile() && destinations(from, kind, mover, self.0, &|_| None).contains(&to)
    }

    fn outcome_possible(&self, attacker: PieceKind, defender: PieceKind, outcome: Outcome) -> bool {
        // A Flag fights as the (unknown) piece behind it, so any result fits.
        defender == PieceKind::Flag || combat::resolve(attacker, defender) == outcome
    }
}

struct StRules;

impl Rules<stratego::Kind> for StRules {
    fn roster(&self) -> Vec<(stratego::Kind, u8)> {
        stratego::Kind::ALL
            .into_iter()
            .map(|kind| (kind, kind.roster_count()))
            .collect()
    }

    fn can_move(&self, kind: stratego::Kind, _: Player, from: (u8, u8), to: (u8, u8)) -> bool {
        let distance = from.0.abs_diff(to.0) + from.1.abs_diff(to.1);
        !kind.is_immobile() && (distance <= 1 || kind == stratego::Kind::Scout)
    }

    fn outcome_possible(
        &self,
        attacker: stratego::Kind,
        defender: stratego::Kind,
        outcome: Outcome,
    ) -> bool {
        stratego::resolve(attacker, defender) == outcome
    }
}

/// Hints for every piece whose type `view` hides, from a Field Tactics view
/// and the reports of every move so far.
pub fn ds_hints(view: &DsView, history: &[DsReport]) -> Vec<PieceHint<PieceKind>> {
    let pieces = view
        .pieces
        .iter()
        .map(|p| &p.piece)
        .chain(view.captured.south.iter())
        .chain(view.captured.north.iter())
        .map(|p| (p.id, p.owner, p.kind))
        .collect::<Vec<_>>();
    let events = history
        .iter()
        .map(|r| Event {
            mover: r.mover,
            id: r.piece_id,
            from: (r.from.row(), r.from.col()),
            to: (r.to.row(), r.to.col()),
            combat: r.combat.map(|c| (c.attacker.id, c.defender.id, c.outcome)),
            revealed: Vec::new(),
        })
        .collect::<Vec<_>>();
    let rules = DsRules(MoveOptions {
        engineer_long_move: view.rules.engineer_long_move,
        lateral_movement: view.rules.lateral_movement,
    });
    solve(&rules, &pieces, &events)
}

/// Hints for every piece whose type a Stratego `view` hides.
pub fn stratego_hints(
    view: &stratego::PlayerView,
    history: &[StReport],
) -> Vec<PieceHint<stratego::Kind>> {
    let pieces = view
        .pieces
        .iter()
        .map(|p| &p.piece)
        .chain(view.captured.south.iter())
        .chain(view.captured.north.iter())
        .map(|p| (p.id, p.owner, p.kind))
        .collect::<Vec<_>>();
    let events = history
        .iter()
        .map(|r| Event {
            mover: r.mover,
            id: r.piece_id,
            from: (r.from.row(), r.from.col()),
            to: (r.to.row(), r.to.col()),
            combat: r.combat.map(|c| (c.attacker.id, c.defender.id, c.outcome)),
            revealed: r.revealed.iter().map(|x| (x.id, x.kind)).collect(),
        })
        .collect::<Vec<_>>();
    solve(&StRules, &pieces, &events)
}

fn solve<K: Copy + Eq>(
    rules: &impl Rules<K>,
    pieces: &[(u8, Player, Option<K>)],
    events: &[Event<K>],
) -> Vec<PieceHint<K>> {
    let roster = rules.roster();
    // Every piece the view hides gets a hint, even one a past fight showed.
    let hidden: Vec<u8> = pieces
        .iter()
        .filter(|p| p.2.is_none())
        .map(|p| p.0)
        .collect();
    let mut known: HashMap<u8, K> = pieces
        .iter()
        .filter_map(|&(id, _, kind)| kind.map(|k| (id, k)))
        .collect();
    for event in events {
        for &(id, kind) in &event.revealed {
            known.insert(id, kind);
        }
    }

    // allowed[id][k]: type k is still consistent with what was seen.
    let mut allowed: HashMap<u8, Vec<bool>> = pieces
        .iter()
        .map(|&(id, _, _)| {
            let row = match known.get(&id) {
                Some(kind) => roster.iter().map(|(k, _)| k == kind).collect(),
                None => roster.iter().map(|&(_, n)| n > 0).collect(),
            };
            (id, row)
        })
        .collect();
    let mut restrict = |id: u8, keep: &dyn Fn(K) -> bool| {
        if known.contains_key(&id) {
            return;
        }
        if let Some(row) = allowed.get_mut(&id) {
            for (slot, &(kind, _)) in row.iter_mut().zip(&roster) {
                *slot = *slot && keep(kind);
            }
        }
    };
    for event in events {
        restrict(event.id, &|k| {
            rules.can_move(k, event.mover, event.from, event.to)
        });
        if let Some((attacker, defender, outcome)) = event.combat {
            match (known.get(&attacker).copied(), known.get(&defender).copied()) {
                (Some(a), None) => restrict(defender, &|d| rules.outcome_possible(a, d, outcome)),
                (None, Some(d)) => restrict(attacker, &|a| rules.outcome_possible(a, d, outcome)),
                _ => {}
            }
        }
    }

    let mut hints = Vec::new();
    for side in Player::BOTH {
        let ids: Vec<u8> = pieces.iter().filter(|p| p.1 == side).map(|p| p.0).collect();
        if !ids.iter().any(|id| hidden.contains(id)) {
            continue;
        }
        let rows: Vec<Vec<bool>> = ids.iter().map(|id| allowed[id].clone()).collect();
        let counts: Vec<u8> = roster.iter().map(|&(_, n)| n).collect();
        let feasible = feasible_types(&counts, &rows).unwrap_or(rows);
        for (id, row) in ids.iter().zip(feasible) {
            if !hidden.contains(id) {
                continue;
            }
            hints.push(PieceHint {
                id: *id,
                owner: side,
                kinds: roster
                    .iter()
                    .zip(row)
                    .filter(|(_, ok)| *ok)
                    .map(|(&(k, _), _)| k)
                    .collect(),
            });
        }
    }
    hints
}

/// For each item, the types it can hold in some complete assignment where
/// every item gets an allowed type and type `k` is used at most `counts[k]`
/// times (exactly, when items and counts add up). `None` when no assignment
/// exists at all, which only happens on inconsistent input.
fn feasible_types(counts: &[u8], allowed: &[Vec<bool>]) -> Option<Vec<Vec<bool>>> {
    let n = allowed.len();
    let mut result = vec![vec![false; counts.len()]; n];
    let first = assign(counts, allowed, None)?;
    for (i, &k) in first.iter().enumerate() {
        result[i][k] = true;
    }
    for i in 0..n {
        for k in 0..counts.len() {
            if !allowed[i][k] || result[i][k] {
                continue;
            }
            if let Some(found) = assign(counts, allowed, Some((i, k))) {
                for (j, &kind) in found.iter().enumerate() {
                    result[j][kind] = true;
                }
            }
        }
    }
    Some(result)
}

/// A type for every item (Kuhn's matching over one slot per roster copy), with
/// item `fixed.0` forced to type `fixed.1` when given.
fn assign(
    counts: &[u8],
    allowed: &[Vec<bool>],
    fixed: Option<(usize, usize)>,
) -> Option<Vec<usize>> {
    let slots: Vec<usize> = counts
        .iter()
        .enumerate()
        .flat_map(|(k, &n)| std::iter::repeat_n(k, n as usize))
        .collect();
    let edges: Vec<Vec<usize>> = allowed
        .iter()
        .enumerate()
        .map(|(i, row)| {
            (0..slots.len())
                .filter(|&s| match fixed {
                    Some((fi, fk)) if fi == i => slots[s] == fk,
                    _ => row[slots[s]],
                })
                .collect()
        })
        .collect();
    let mut owner: Vec<Option<usize>> = vec![None; slots.len()];

    fn augment(
        item: usize,
        edges: &[Vec<usize>],
        owner: &mut [Option<usize>],
        seen: &mut [bool],
    ) -> bool {
        for &slot in &edges[item] {
            if seen[slot] {
                continue;
            }
            seen[slot] = true;
            if owner[slot].is_none_or(|other| augment(other, edges, owner, seen)) {
                owner[slot] = Some(item);
                return true;
            }
        }
        false
    }

    for item in 0..allowed.len() {
        let mut seen = vec![false; slots.len()];
        if !augment(item, &edges, &mut owner, &mut seen) {
            return None;
        }
    }
    let mut out = vec![0; allowed.len()];
    for (slot, item) in owner.iter().enumerate() {
        if let Some(item) = item {
            out[*item] = slots[slot];
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::variant::{AnyGame, AnyRecord, AnyReport, AnyView};
    use crate::{RuleSet, game::Game as DsGame};

    fn ds_history(record: &AnyRecord) -> Vec<DsReport> {
        record
            .move_reports()
            .unwrap()
            .into_iter()
            .map(|r| match r {
                AnyReport::Ds(r) => r,
                AnyReport::Stratego(_) => unreachable!(),
            })
            .collect()
    }

    fn finished_ds_game(seed: u64) -> AnyRecord {
        let mut game = DsGame::new_random(RuleSet::default(), seed);
        let mut bots = [
            crate::Bot::new(crate::Difficulty::Recruit, Player::South, seed),
            crate::Bot::new(crate::Difficulty::Recruit, Player::North, seed + 1),
        ];
        for _ in 0..80 {
            if game.phase() != crate::Phase::Play {
                break;
            }
            let turn = game.turn();
            let view = game.view(Some(turn));
            let mv = bots[turn.index()].choose_move(&view).unwrap();
            game.play(turn, mv).unwrap();
        }
        if game.phase() == crate::Phase::Play {
            game.resign(Player::North).unwrap();
        }
        AnyRecord::Ds(game.record().unwrap())
    }

    #[test]
    fn the_true_type_is_always_listed() {
        for seed in 1..6 {
            let record = finished_ds_game(seed);
            let history = ds_history(&record);
            for k in 0..=history.len() {
                let game = AnyGame::from_record_until(&record, k).unwrap();
                let AnyView::Ds(truth) = game.view_revealed() else {
                    unreachable!()
                };
                let truth: HashMap<u8, PieceKind> = truth
                    .pieces
                    .iter()
                    .map(|p| &p.piece)
                    .chain(truth.captured.south.iter())
                    .chain(truth.captured.north.iter())
                    .map(|p| (p.id, p.kind.unwrap()))
                    .collect();
                for viewer in Player::BOTH {
                    let AnyView::Ds(view) = game.view(Some(viewer)) else {
                        unreachable!()
                    };
                    for hint in ds_hints(&view, &history[..k]) {
                        assert_eq!(hint.owner, viewer.opponent());
                        assert!(
                            hint.kinds.contains(&truth[&hint.id]),
                            "seed {seed} ply {k}: {hint:?} misses {:?}",
                            truth[&hint.id]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_piece_that_moved_is_not_a_mine_or_flag() {
        let record = finished_ds_game(3);
        let history = ds_history(&record);
        let game = AnyGame::from_record_until(&record, history.len()).unwrap();
        let AnyView::Ds(view) = game.view(Some(Player::South)) else {
            unreachable!()
        };
        let hints = ds_hints(&view, &history);
        let moved: Vec<u8> = history
            .iter()
            .filter(|r| r.mover == Player::North)
            .map(|r| r.piece_id)
            .collect();
        assert!(!moved.is_empty());
        for hint in hints.iter().filter(|h| moved.contains(&h.id)) {
            assert!(!hint.kinds.contains(&PieceKind::Mine), "{hint:?}");
            assert!(!hint.kinds.contains(&PieceKind::Flag), "{hint:?}");
        }
    }

    #[test]
    fn the_roster_pins_down_the_last_of_a_type() {
        // Three items, two Scouts and one Bomb left; one item moved, so it is a
        // Scout, and the two others share the remaining Scout and the Bomb.
        let counts = [2, 1];
        let allowed = vec![vec![true, false], vec![true, true], vec![true, true]];
        let result = feasible_types(&counts, &allowed).unwrap();
        assert_eq!(result[0], vec![true, false]);
        assert_eq!(result[1], vec![true, true]);
        // With two pinned Scouts, the third must be the Bomb.
        let allowed = vec![vec![true, false], vec![true, false], vec![true, true]];
        let result = feasible_types(&counts, &allowed).unwrap();
        assert_eq!(result[2], vec![false, true]);
    }

    #[test]
    fn stratego_fights_name_both_pieces_for_good() {
        let mut game = AnyGame::new_stratego(stratego::RuleSet::default(), 9);
        for player in Player::BOTH {
            game.setup_random_fill(player).unwrap();
            game.setup_ready(player).unwrap();
        }
        let mut history = Vec::new();
        let mut fought = None;
        for _ in 0..400 {
            if game.phase() != crate::Phase::Play {
                break;
            }
            let turn = game.turn();
            let view = game.view(Some(turn));
            let moves = view.legal_cells();
            // Prefer an attack so a fight happens soon.
            let pick = moves
                .iter()
                .copied()
                .find(|&(_, to)| {
                    let AnyView::Stratego(v) = &view else {
                        unreachable!()
                    };
                    v.pieces
                        .iter()
                        .any(|p| (p.pos.row(), p.pos.col()) == to && p.piece.owner != turn)
                })
                .unwrap_or(moves[0]);
            let AnyReport::Stratego(report) = game.play_cells(turn, pick.0, pick.1).unwrap() else {
                unreachable!()
            };
            if let Some(c) = report.combat
                && c.outcome == Outcome::AttackerWins
                && c.attacker.owner == Player::North
            {
                fought = Some(c.attacker.id);
            }
            history.push(report);
            if fought.is_some() {
                break;
            }
        }
        let survivor = fought.expect("North won a fight");
        let AnyView::Stratego(view) = game.view(Some(Player::South)) else {
            unreachable!()
        };
        // The view hides it again; the hint remembers it.
        assert!(
            view.pieces
                .iter()
                .any(|p| p.piece.id == survivor && p.piece.kind.is_none())
        );
        let hints = stratego_hints(&view, &history);
        let hint = hints.iter().find(|h| h.id == survivor).unwrap();
        assert_eq!(hint.kinds.len(), 1, "{hint:?}");
    }
}
