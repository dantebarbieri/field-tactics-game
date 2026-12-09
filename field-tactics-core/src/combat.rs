//! The combat table.
//!
//! Source of truth is the in-game rules and strength chart of the DS game
//! (see docs/RULES-DECISIONS.md). Combat is symmetric: the result does not
//! depend on which piece attacked. The Flag (the DS "Regiment") has no fixed
//! strength: it fights as the piece directly behind it, and loses outright
//! when nothing is there, which the game resolves with `resolve_flag`.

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

/// Result of `attacker` fighting `defender`. Neither piece should be a Flag
/// (use `resolve_flag`); an unguarded Flag is treated as a defeated one.
pub fn resolve(attacker: PieceKind, defender: PieceKind) -> Outcome {
    if defender == Flag {
        return Outcome::AttackerWins;
    }
    if attacker == Flag {
        return Outcome::DefenderWins;
    }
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

/// Result of `attacker` fighting a Flag whose neighbour on the owner's back-row
/// side is `behind` (`None` when that cell is empty or off the board).
pub fn resolve_flag(attacker: PieceKind, behind: Option<PieceKind>) -> Outcome {
    match behind {
        Some(kind) => resolve(attacker, kind),
        None => Outcome::AttackerWins,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The in-game chart, one string per row piece. Each character is the
    // result for the column piece against that row piece, columns in
    // `PieceKind::ALL` order: O = column piece wins, x = row piece wins,
    // T = both removed. There is no Flag row, and the 16th (Flag) column is
    // only meaningful for the layout it was captured in, so it is not checked.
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
                if col_kind == Flag {
                    continue;
                }
                // Column piece attacking the row piece.
                let expected = match symbol {
                    'O' => Outcome::AttackerWins,
                    'x' => Outcome::DefenderWins,
                    'T' => Outcome::BothRemoved,
                    other => panic!("bad symbol {other}"),
                };
                assert_eq!(
                    resolve(col_kind, row_kind),
                    expected,
                    "{col_kind:?} attacks {row_kind:?}"
                );
                // Row piece attacking the column piece (the same cell read the other way).
                assert_eq!(
                    resolve(row_kind, col_kind),
                    expected.flipped(),
                    "{row_kind:?} attacks {col_kind:?}"
                );
            }
        }
    }

    #[test]
    fn a_flag_fights_as_the_piece_behind_it() {
        // A Captain behind the Flag: ties a Captain, beats a Second Lieutenant,
        // loses to a Major, exactly like the Captain column of the DS chart.
        assert_eq!(resolve_flag(Captain, Some(Captain)), Outcome::BothRemoved);
        assert_eq!(
            resolve_flag(SecondLieutenant, Some(Captain)),
            Outcome::DefenderWins
        );
        assert_eq!(resolve_flag(Major, Some(Captain)), Outcome::AttackerWins);
        assert_eq!(resolve_flag(Spy, Some(General)), Outcome::AttackerWins);
        assert_eq!(resolve_flag(Engineer, Some(Mine)), Outcome::AttackerWins);
        assert_eq!(resolve_flag(Colonel, Some(Mine)), Outcome::BothRemoved);
        for kind in PieceKind::ALL.into_iter().filter(|k| *k != Flag) {
            assert_eq!(resolve_flag(kind, Some(General)), resolve(kind, General));
        }
    }

    #[test]
    fn a_flag_with_nothing_behind_it_loses_to_anything() {
        for kind in PieceKind::ALL.into_iter().filter(|k| *k != Flag) {
            assert_eq!(resolve_flag(kind, None), Outcome::AttackerWins, "{kind:?}");
        }
    }

    #[test]
    fn headline_cases() {
        assert_eq!(resolve(Spy, General), Outcome::AttackerWins);
        assert_eq!(resolve(General, Spy), Outcome::DefenderWins);
        assert_eq!(resolve(Engineer, Mine), Outcome::AttackerWins);
        assert_eq!(resolve(Colonel, Mine), Outcome::BothRemoved);
        assert_eq!(resolve(Airplane, Mine), Outcome::AttackerWins);
        assert_eq!(resolve(General, Airplane), Outcome::AttackerWins);
    }
}
