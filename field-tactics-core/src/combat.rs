//! The combat table.
//!
//! Source of truth is the chart in the DS game itself (decoded by the project
//! owner; see docs/RULES-DECISIONS.md). Combat is symmetric: the result does
//! not depend on which piece attacked. A Flag, which cannot move, always
//! fights as a General when attacked (unless the `flag_copies_piece_behind`
//! rule option is on, which is resolved by the game, not here).

use PieceKind::*;
use serde::{Deserialize, Serialize};

use crate::types::PieceKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    AttackerWins,
    DefenderWins,
    BothRemoved,
}

impl Outcome {
    pub fn flipped(self) -> Outcome {
        match self {
            Outcome::AttackerWins => Outcome::DefenderWins,
            Outcome::DefenderWins => Outcome::AttackerWins,
            Outcome::BothRemoved => Outcome::BothRemoved,
        }
    }
}

/// True if `a` defeats `d` outright (a tie is not a win for either side).
fn beats(a: PieceKind, d: PieceKind) -> bool {
    if let Some(rank) = a.officer_rank() {
        return match d.officer_rank() {
            Some(other) => rank < other,
            None => match d {
                Airplane | Tank => rank <= MajorGeneral as u8,
                Cavalry | Engineer => true,
                Spy => a != General,
                _ => false,
            },
        };
    }
    let low_officer = d.officer_rank().is_some_and(|r| r >= Colonel as u8);
    match a {
        Airplane => low_officer || matches!(d, Tank | Cavalry | Engineer | Spy | Mine),
        Tank => low_officer || matches!(d, Cavalry | Engineer | Spy),
        Cavalry => matches!(d, Engineer | Spy),
        Engineer => matches!(d, Spy | Mine),
        Spy => d == General,
        _ => false,
    }
}

/// Result of `attacker` fighting `defender`. A defending Flag counts as a General.
pub fn resolve(attacker: PieceKind, defender: PieceKind) -> Outcome {
    let defender = if defender == Flag { General } else { defender };
    if attacker == defender {
        Outcome::BothRemoved
    } else if beats(attacker, defender) {
        Outcome::AttackerWins
    } else if beats(defender, attacker) {
        Outcome::DefenderWins
    } else {
        Outcome::BothRemoved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The in-game chart, one string per row piece. Each character is the
    // result for the column piece against that row piece, columns in
    // `PieceKind::ALL` order: O = column piece wins, x = row piece wins,
    // T = both removed. There is no Flag row; the 16th column is the Flag.
    const CHART: [&str; 15] = [
        "TxxxxxxxxxxxxOTT",
        "OTxxxxxxxxxxxxTO",
        "OOTxxxxxxxxxxxTO",
        "OOOTxxxxxOOxxxTO",
        "OOOOTxxxxOOxxxTO",
        "OOOOOTxxxOOxxxTO",
        "OOOOOOTxxOOxxxTO",
        "OOOOOOOTxOOxxxTO",
        "OOOOOOOOTOOxxxTO",
        "OOOxxxxxxTxxxxxO",
        "OOOxxxxxxOTxxxTO",
        "OOOOOOOOOOOTxxTO",
        "OOOOOOOOOOOOTxxO",
        "xOOOOOOOOOOOOTTx",
        "TTTTTTTTTOTTOTTT",
    ];

    #[test]
    fn matches_the_in_game_chart() {
        for (row, line) in CHART.iter().enumerate() {
            let row_kind = PieceKind::ALL[row];
            for (col, symbol) in line.chars().enumerate() {
                let col_kind = PieceKind::ALL[col];
                // Column piece attacking the row piece.
                let expected = match symbol {
                    'O' => Outcome::AttackerWins,
                    'x' => Outcome::DefenderWins,
                    'T' => Outcome::BothRemoved,
                    other => panic!("bad symbol {other}"),
                };
                if col_kind != Flag {
                    assert_eq!(
                        resolve(col_kind, row_kind),
                        expected,
                        "{col_kind:?} attacks {row_kind:?}"
                    );
                }
                // Row piece attacking the column piece (the same cell read the other way).
                if row_kind != Flag {
                    assert_eq!(
                        resolve(row_kind, col_kind),
                        expected.flipped(),
                        "{row_kind:?} attacks {col_kind:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn flag_column_equals_general_column() {
        for kind in PieceKind::ALL.into_iter().filter(|k| *k != Flag) {
            assert_eq!(resolve(kind, Flag), resolve(kind, General), "{kind:?}");
        }
    }

    #[test]
    fn headline_cases() {
        assert_eq!(resolve(Spy, General), Outcome::AttackerWins);
        assert_eq!(resolve(General, Spy), Outcome::DefenderWins);
        assert_eq!(resolve(Engineer, Mine), Outcome::AttackerWins);
        assert_eq!(resolve(Colonel, Mine), Outcome::BothRemoved);
        assert_eq!(resolve(Colonel, Flag), Outcome::DefenderWins);
        assert_eq!(resolve(Spy, Flag), Outcome::AttackerWins);
        assert_eq!(resolve(General, Flag), Outcome::BothRemoved);
    }
}
