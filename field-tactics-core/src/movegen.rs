//! Legal destinations for a single piece.
//!
//! Generation only needs to know which cells hold a friendly or an enemy
//! piece, never an enemy's type, so the same code serves the full game and a
//! player's partial view of it.

use serde::{Deserialize, Serialize};

use crate::board::{columns_of, neighbors, row_line, vertical_step};
use crate::types::{PieceKind, Player, Pos, ROWS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LateralMovement {
    /// An Airplane steps one cell left or right.
    #[default]
    OneSpace,
    /// An Airplane flies any distance left or right, over pieces like it does
    /// along its column.
    Unlimited,
}

impl LateralMovement {
    fn reach(self) -> usize {
        match self {
            LateralMovement::OneSpace => 1,
            LateralMovement::Unlimited => usize::MAX,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MoveOptions {
    /// Engineers slide any distance along a row (and along a column inside
    /// their half or across a bridge) instead of stepping one cell.
    pub engineer_long_move: bool,
    /// How far an Airplane may fly left or right. Only Airplanes use it.
    pub lateral_movement: LateralMovement,
}

type OwnerAt<'a> = dyn Fn(Pos) -> Option<Player> + 'a;

/// Cells `kind` (owned by `owner`) standing on `from` may move to or attack.
pub fn destinations(
    from: Pos,
    kind: PieceKind,
    owner: Player,
    options: MoveOptions,
    owner_at: &OwnerAt<'_>,
) -> Vec<Pos> {
    let can_land = |p: Pos| owner_at(p) != Some(owner);
    let mut out: Vec<Pos> = Vec::new();

    match kind {
        PieceKind::Mine | PieceKind::Flag => {}
        PieceKind::Airplane => {
            // Straight along a column, over anything, across the river.
            for col in columns_of(from) {
                for row in 0..ROWS {
                    let cell = Pos::new(row, col).expect("in range");
                    if cell != from && can_land(cell) {
                        out.push(cell);
                    }
                }
            }
            // Plus the lateral setting's reach sideways, over anything.
            let line = row_line(from.row());
            let index = line.iter().position(|&p| p == from).expect("on its row");
            let reach = options.lateral_movement.reach();
            let first = index.saturating_sub(reach);
            let last = index.saturating_add(reach).min(line.len() - 1);
            for &cell in &line[first..=last] {
                if cell != from && can_land(cell) {
                    out.push(cell);
                }
            }
        }
        PieceKind::Tank | PieceKind::Cavalry => {
            let forward = owner.forward();
            for n in neighbors(from) {
                let dr = n.row() as i8 - from.row() as i8;
                if dr != forward && can_land(n) {
                    out.push(n); // sideways or back, one step
                }
            }
            for col in columns_of(from) {
                let Some(first) = vertical_step(col, from.row(), forward) else {
                    continue;
                };
                match owner_at(first) {
                    None => {
                        out.push(first);
                        if let Some(second) = vertical_step(col, first.row(), forward)
                            && can_land(second)
                        {
                            out.push(second);
                        }
                    }
                    Some(o) if o != owner => out.push(first),
                    Some(_) => {}
                }
            }
        }
        PieceKind::Engineer if options.engineer_long_move => {
            let line = row_line(from.row());
            let index = line.iter().position(|&p| p == from).expect("on its row");
            for range in [
                (index + 1..line.len()).collect::<Vec<_>>(),
                (0..index).rev().collect::<Vec<_>>(),
            ] {
                for i in range {
                    if !slide_step(line[i], owner, owner_at, &mut out) {
                        break;
                    }
                }
            }
            for col in columns_of(from) {
                for delta in [-1i8, 1] {
                    let mut row = from.row();
                    while let Some(next) = vertical_step(col, row, delta) {
                        if !slide_step(next, owner, owner_at, &mut out) {
                            break;
                        }
                        row = next.row();
                    }
                }
            }
        }
        _ => {
            out.extend(neighbors(from).into_iter().filter(|&n| can_land(n)));
        }
    }

    out.sort();
    out.dedup();
    out
}

/// Records `cell` if it can be entered. Returns whether the slide may continue
/// past it (only through empty cells).
fn slide_step(cell: Pos, owner: Player, owner_at: &OwnerAt<'_>, out: &mut Vec<Pos>) -> bool {
    match owner_at(cell) {
        None => {
            out.push(cell);
            true
        }
        Some(o) if o != owner => {
            out.push(cell);
            false
        }
        Some(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn p(row: u8, col: u8) -> Pos {
        Pos::new(row, col).unwrap()
    }

    const LONG: MoveOptions = MoveOptions {
        engineer_long_move: true,
        lateral_movement: LateralMovement::OneSpace,
    };
    const SHORT: MoveOptions = MoveOptions {
        engineer_long_move: false,
        lateral_movement: LateralMovement::OneSpace,
    };

    fn moves(
        from: Pos,
        kind: PieceKind,
        owner: Player,
        options: MoveOptions,
        others: &[(Pos, Player)],
    ) -> Vec<Pos> {
        let map: HashMap<Pos, Player> = others.iter().copied().collect();
        destinations(from, kind, owner, options, &|cell| map.get(&cell).copied())
    }

    use Player::*;

    #[test]
    fn immobile_pieces_never_move() {
        assert!(moves(p(5, 2), PieceKind::Mine, South, LONG, &[]).is_empty());
        assert!(moves(p(5, 2), PieceKind::Flag, South, LONG, &[]).is_empty());
    }

    #[test]
    fn officer_steps_one_cell_and_stops_at_the_river() {
        let m = moves(p(4, 2), PieceKind::Colonel, South, LONG, &[]);
        assert_eq!(m, vec![p(4, 1), p(4, 3), p(5, 2)]);
        let m = moves(p(4, 1), PieceKind::Spy, South, LONG, &[]);
        assert_eq!(m, vec![p(3, 1), p(4, 0), p(4, 2), p(5, 1)]);
    }

    #[test]
    fn cannot_land_on_a_friend_but_can_attack_an_enemy() {
        let m = moves(
            p(5, 2),
            PieceKind::Major,
            South,
            LONG,
            &[(p(5, 3), South), (p(5, 1), North)],
        );
        assert!(!m.contains(&p(5, 3)));
        assert!(m.contains(&p(5, 1)));
    }

    #[test]
    fn airplane_flies_over_pieces_across_the_river_and_one_step_sideways() {
        let blockers = [(p(5, 0), South), (p(3, 0), North), (p(2, 0), South)];
        let m = moves(p(6, 0), PieceKind::Airplane, South, LONG, &blockers);
        // Whole column except friends and itself, plus the one sideways step.
        let mut expected = vec![p(0, 0), p(1, 0), p(3, 0), p(4, 0), p(7, 0), p(6, 1)];
        expected.sort();
        assert_eq!(m, expected);
    }

    #[test]
    fn airplane_in_the_hq_uses_both_hq_columns() {
        let m = moves(p(0, 2), PieceKind::Airplane, North, LONG, &[]);
        assert!(m.contains(&p(7, 2)));
        assert!(m.contains(&p(6, 2)) && m.contains(&p(6, 3)));
        assert!(m.contains(&p(0, 1)) && m.contains(&p(0, 4)));
        assert_eq!(m.iter().filter(|c| **c == p(7, 2)).count(), 1);
    }

    #[test]
    fn unlimited_lateral_movement_flies_the_whole_row_over_pieces_but_only_for_airplanes() {
        let wide = MoveOptions {
            engineer_long_move: true,
            lateral_movement: LateralMovement::Unlimited,
        };
        let m = moves(
            p(5, 1),
            PieceKind::Airplane,
            South,
            wide,
            &[(p(5, 2), North), (p(5, 3), South)],
        );
        for cell in [p(5, 0), p(5, 2), p(5, 4), p(5, 5)] {
            assert!(m.contains(&cell), "{cell:?}");
        }
        assert!(!m.contains(&p(5, 3)), "cannot land on a friend");
        // One space is the default, and the HQ counts as a single cell on its row.
        let m = moves(p(0, 1), PieceKind::Airplane, North, LONG, &[]);
        assert!(m.contains(&p(0, 0)) && m.contains(&p(0, 2)) && !m.contains(&p(0, 4)));
        let m = moves(p(0, 1), PieceKind::Airplane, North, wide, &[]);
        assert!(m.contains(&p(0, 4)) && m.contains(&p(0, 5)));
        // No other piece gains anything from the setting.
        for kind in [
            PieceKind::Tank,
            PieceKind::Cavalry,
            PieceKind::Engineer,
            PieceKind::Spy,
        ] {
            assert_eq!(
                moves(p(5, 1), kind, South, wide, &[]),
                moves(p(5, 1), kind, South, LONG, &[]),
                "{kind:?}"
            );
        }
    }

    #[test]
    fn tank_and_cavalry_cannot_jump_a_piece_on_a_bridge_column() {
        for kind in [PieceKind::Tank, PieceKind::Cavalry] {
            // A piece on the near bridge entrance ends the move there.
            let m = moves(p(5, 1), kind, South, LONG, &[(p(4, 1), North)]);
            assert!(m.contains(&p(4, 1)) && !m.contains(&p(3, 1)), "{kind:?}");
            let m = moves(p(5, 1), kind, South, LONG, &[(p(4, 1), South)]);
            assert!(!m.contains(&p(4, 1)) && !m.contains(&p(3, 1)), "{kind:?}");
            // A piece on the far entrance can only be attacked, not passed.
            let m = moves(p(4, 1), kind, South, LONG, &[(p(3, 1), South)]);
            assert!(!m.contains(&p(3, 1)) && !m.contains(&p(2, 1)), "{kind:?}");
        }
    }

    #[test]
    fn tank_moves_two_forward_but_not_through_a_piece() {
        let m = moves(p(5, 0), PieceKind::Tank, South, LONG, &[]);
        assert_eq!(m, vec![p(4, 0), p(5, 1), p(6, 0)]);
        let m = moves(p(6, 0), PieceKind::Tank, South, LONG, &[]);
        assert!(m.contains(&p(5, 0)) && m.contains(&p(4, 0)));
        let blocked = moves(p(6, 0), PieceKind::Tank, South, LONG, &[(p(5, 0), North)]);
        assert!(blocked.contains(&p(5, 0)) && !blocked.contains(&p(4, 0)));
        let friend = moves(
            p(6, 0),
            PieceKind::Cavalry,
            South,
            LONG,
            &[(p(5, 0), South)],
        );
        assert!(!friend.contains(&p(5, 0)) && !friend.contains(&p(4, 0)));
    }

    #[test]
    fn tank_can_capture_on_its_second_step_and_cross_a_bridge_in_one_move() {
        let m = moves(p(5, 1), PieceKind::Tank, South, LONG, &[(p(3, 1), North)]);
        assert!(m.contains(&p(4, 1)) && m.contains(&p(3, 1)));
        // Off a bridge column the river stops the second step.
        let m = moves(p(5, 2), PieceKind::Tank, South, LONG, &[]);
        assert!(m.contains(&p(4, 2)) && !m.contains(&p(3, 2)));
    }

    #[test]
    fn northern_tank_moves_toward_row_7() {
        let m = moves(p(1, 0), PieceKind::Tank, North, LONG, &[]);
        assert!(
            m.contains(&p(2, 0))
                && m.contains(&p(3, 0))
                && m.contains(&p(0, 0))
                && m.contains(&p(1, 1))
        );
        assert!(!m.contains(&p(4, 0)));
    }

    #[test]
    fn engineer_slides_along_rows_and_stops_at_pieces() {
        let m = moves(
            p(5, 2),
            PieceKind::Engineer,
            South,
            LONG,
            &[(p(5, 4), North), (p(5, 0), South)],
        );
        for cell in [p(5, 1), p(5, 3), p(5, 4)] {
            assert!(m.contains(&cell), "{cell:?}");
        }
        assert!(!m.contains(&p(5, 5)) && !m.contains(&p(5, 0)));
    }

    #[test]
    fn engineer_columns_stay_in_the_half_unless_on_a_bridge_column() {
        let m = moves(p(6, 2), PieceKind::Engineer, South, LONG, &[]);
        assert!(m.contains(&p(4, 2)) && m.contains(&p(7, 2)) && !m.contains(&p(3, 2)));
        let m = moves(p(6, 1), PieceKind::Engineer, South, LONG, &[]);
        assert!(m.contains(&p(0, 1)) && m.contains(&p(7, 1)));
        let m = moves(
            p(6, 1),
            PieceKind::Engineer,
            South,
            LONG,
            &[(p(3, 1), North)],
        );
        assert!(m.contains(&p(3, 1)) && !m.contains(&p(2, 1)));
    }

    #[test]
    fn engineer_without_the_long_move_option_steps_like_an_officer() {
        let m = moves(p(5, 2), PieceKind::Engineer, South, SHORT, &[]);
        assert_eq!(m, vec![p(4, 2), p(5, 1), p(5, 3), p(6, 2)]);
    }

    #[test]
    fn engineer_in_the_hq_slides_down_both_hq_columns() {
        let m = moves(p(7, 2), PieceKind::Engineer, South, LONG, &[]);
        assert!(m.contains(&p(4, 2)) && m.contains(&p(4, 3)) && !m.contains(&p(3, 2)));
        assert!(m.contains(&p(7, 0)) && m.contains(&p(7, 5)));
    }
}
