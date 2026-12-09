//! Classic 40-piece Stratego, as a separate mode next to the DS Field Tactics rules.
//!
//! The normative text is the Hasbro 1999 instruction sheet (see
//! docs/RULES-DECISIONS.md): fixed Red and Blue armies of 40, Red moves first,
//! no Tournament rules. The two modes share only the small, mode-neutral
//! types (`Player`, `Phase`, `GameResult`, `Outcome`, `GameError`); boards,
//! pieces, rosters, moves and views live here so neither mode can leak into
//! the other.
//!
//! Wire format: JSON shapes mirror the DS mode where the meaning is the same
//! (`{row, col}` cells, `{from, to}` moves, `{id, owner, kind}` pieces). Piece
//! kinds carry an `st_` prefix, so a kind string never means two things.

pub mod bot;
pub mod game;
pub mod view;

use serde::{Deserialize, Serialize};

pub use bot::Bot;
pub use game::{Action, Game, GameRecord, LayoutEntry, MoveReport, Piece, Revealed, RuleSet};
pub use view::{PlayerView, SetupView};

use crate::combat::Outcome;
use crate::types::Player;

pub const ROWS: u8 = 10;
pub const COLS: u8 = 10;
pub const SLOTS: usize = ROWS as usize * COLS as usize;
/// Rows each side may fill during setup: its own first four.
pub const SETUP_ROWS: u8 = 4;
pub const ARMY_SIZE: usize = 40;

pub fn owns_row(player: Player, row: u8) -> bool {
    match player {
        Player::South => row >= ROWS - SETUP_ROWS,
        Player::North => row < SETUP_ROWS,
    }
}

/// A square. Row 0 is the top (Blue's back row); the two lakes are `is_lake`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "RawPos", into = "RawPos")]
pub struct Pos {
    row: u8,
    col: u8,
}

#[derive(Serialize, Deserialize)]
struct RawPos {
    row: u8,
    col: u8,
}

impl TryFrom<RawPos> for Pos {
    type Error = String;

    fn try_from(raw: RawPos) -> Result<Self, String> {
        Pos::new(raw.row, raw.col)
            .ok_or_else(|| format!("({}, {}) is off the board", raw.row, raw.col))
    }
}

impl From<Pos> for RawPos {
    fn from(pos: Pos) -> RawPos {
        RawPos {
            row: pos.row,
            col: pos.col,
        }
    }
}

impl Pos {
    pub fn new(row: u8, col: u8) -> Option<Pos> {
        (row < ROWS && col < COLS).then_some(Pos { row, col })
    }

    pub fn row(self) -> u8 {
        self.row
    }

    pub fn col(self) -> u8 {
        self.col
    }

    /// The two 2x2 lakes: columns 2-3 and 6-7 of the two middle rows.
    pub fn is_lake(self) -> bool {
        matches!(self.row, 4 | 5) && matches!(self.col, 2 | 3 | 6 | 7)
    }

    pub(crate) fn slot(self) -> usize {
        self.row as usize * COLS as usize + self.col as usize
    }

    pub(crate) fn from_slot(slot: usize) -> Option<Pos> {
        (slot < SLOTS).then(|| Pos {
            row: (slot / COLS as usize) as u8,
            col: (slot % COLS as usize) as u8,
        })
    }

    pub(crate) fn step(self, d_row: i8, d_col: i8) -> Option<Pos> {
        let row = self.row.checked_add_signed(d_row)?;
        let col = self.col.checked_add_signed(d_col)?;
        Pos::new(row, col)
    }

    /// Squares a piece can stand on: every cell except the lakes (92).
    pub fn playable() -> Vec<Pos> {
        (0..SLOTS)
            .filter_map(Pos::from_slot)
            .filter(|pos| !pos.is_lake())
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Move {
    pub from: Pos,
    pub to: Pos,
}

/// The twelve piece types, strongest first. Wire names are `st_<name>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Kind {
    #[serde(rename = "st_marshal")]
    Marshal,
    #[serde(rename = "st_general")]
    General,
    #[serde(rename = "st_colonel")]
    Colonel,
    #[serde(rename = "st_major")]
    Major,
    #[serde(rename = "st_captain")]
    Captain,
    #[serde(rename = "st_lieutenant")]
    Lieutenant,
    #[serde(rename = "st_sergeant")]
    Sergeant,
    #[serde(rename = "st_miner")]
    Miner,
    #[serde(rename = "st_scout")]
    Scout,
    #[serde(rename = "st_spy")]
    Spy,
    #[serde(rename = "st_bomb")]
    Bomb,
    #[serde(rename = "st_flag")]
    Flag,
}

impl Kind {
    pub const ALL: [Kind; 12] = [
        Kind::Marshal,
        Kind::General,
        Kind::Colonel,
        Kind::Major,
        Kind::Captain,
        Kind::Lieutenant,
        Kind::Sergeant,
        Kind::Miner,
        Kind::Scout,
        Kind::Spy,
        Kind::Bomb,
        Kind::Flag,
    ];

    /// Copies of this piece each army starts with (Hasbro 1999: 33 movable, 7 not).
    pub fn roster_count(self) -> u8 {
        match self {
            Kind::Marshal | Kind::General | Kind::Spy | Kind::Flag => 1,
            Kind::Colonel => 2,
            Kind::Major => 3,
            Kind::Captain | Kind::Lieutenant | Kind::Sergeant => 4,
            Kind::Miner => 5,
            Kind::Scout => 8,
            Kind::Bomb => 6,
        }
    }

    /// The printed rank: Marshal 10 down to Scout 2, Spy 1 (the "S"). Bombs
    /// and the Flag have none.
    pub fn rank(self) -> Option<u8> {
        match self {
            Kind::Marshal => Some(10),
            Kind::General => Some(9),
            Kind::Colonel => Some(8),
            Kind::Major => Some(7),
            Kind::Captain => Some(6),
            Kind::Lieutenant => Some(5),
            Kind::Sergeant => Some(4),
            Kind::Miner => Some(3),
            Kind::Scout => Some(2),
            Kind::Spy => Some(1),
            Kind::Bomb | Kind::Flag => None,
        }
    }

    pub fn is_immobile(self) -> bool {
        matches!(self, Kind::Bomb | Kind::Flag)
    }

    /// The wire name, `st_<name>`.
    pub fn wire_name(self) -> &'static str {
        match self {
            Kind::Marshal => "st_marshal",
            Kind::General => "st_general",
            Kind::Colonel => "st_colonel",
            Kind::Major => "st_major",
            Kind::Captain => "st_captain",
            Kind::Lieutenant => "st_lieutenant",
            Kind::Sergeant => "st_sergeant",
            Kind::Miner => "st_miner",
            Kind::Scout => "st_scout",
            Kind::Spy => "st_spy",
            Kind::Bomb => "st_bomb",
            Kind::Flag => "st_flag",
        }
    }

    pub fn from_wire_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.wire_name() == name)
    }
}

pub fn roster_total() -> usize {
    Kind::ALL.iter().map(|k| k.roster_count() as usize).sum()
}

/// The result of `attacker` striking `defender`, per the instruction sheet:
/// the lower rank is removed, equal ranks both go, a Miner defuses a Bomb,
/// any other piece is lost against a Bomb, the Spy beats a Marshal only when it
/// attacks, and the Flag is taken by any attacker.
pub fn resolve(attacker: Kind, defender: Kind) -> Outcome {
    match defender {
        Kind::Flag => Outcome::AttackerWins,
        Kind::Bomb => {
            if attacker == Kind::Miner {
                Outcome::AttackerWins
            } else {
                Outcome::DefenderWins
            }
        }
        _ => {
            if attacker == Kind::Spy && defender == Kind::Marshal {
                return Outcome::AttackerWins;
            }
            let attack = attacker.rank().unwrap_or(0);
            let defend = defender.rank().unwrap_or(0);
            match attack.cmp(&defend) {
                std::cmp::Ordering::Greater => Outcome::AttackerWins,
                std::cmp::Ordering::Less => Outcome::DefenderWins,
                std::cmp::Ordering::Equal => Outcome::BothRemoved,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_army_is_forty_pieces_with_seven_that_do_not_move() {
        assert_eq!(roster_total(), ARMY_SIZE);
        let immobile: usize = Kind::ALL
            .iter()
            .filter(|k| k.is_immobile())
            .map(|k| k.roster_count() as usize)
            .sum();
        assert_eq!(immobile, 7);
        assert_eq!(Kind::Scout.roster_count(), 8);
        assert_eq!(Kind::Miner.roster_count(), 5);
    }

    #[test]
    fn the_board_has_92_standable_squares_and_two_lakes() {
        assert_eq!(Pos::playable().len(), 92);
        let lakes = (0..SLOTS)
            .filter_map(Pos::from_slot)
            .filter(|p| p.is_lake())
            .count();
        assert_eq!(lakes, 8);
        assert!(Pos::new(4, 2).unwrap().is_lake());
        assert!(Pos::new(5, 7).unwrap().is_lake());
        assert!(!Pos::new(4, 4).unwrap().is_lake());
        assert!(Pos::new(10, 0).is_none());
    }

    #[test]
    fn kind_wire_names_round_trip() {
        for kind in Kind::ALL {
            let json = serde_json::to_string(&kind).unwrap();
            assert_eq!(json, format!("\"{}\"", kind.wire_name()));
            assert_eq!(Kind::from_wire_name(kind.wire_name()), Some(kind));
        }
        assert_eq!(Kind::from_wire_name("general"), None);
    }

    #[test]
    fn combat_follows_the_instruction_sheet() {
        use Kind::*;
        use Outcome::*;
        assert_eq!(resolve(Marshal, General), AttackerWins);
        assert_eq!(resolve(General, Marshal), DefenderWins);
        assert_eq!(resolve(Captain, Captain), BothRemoved);
        assert_eq!(resolve(Scout, Spy), AttackerWins);
        assert_eq!(resolve(Spy, Scout), DefenderWins);
        // The Spy only beats the Marshal by striking first.
        assert_eq!(resolve(Spy, Marshal), AttackerWins);
        assert_eq!(resolve(Marshal, Spy), AttackerWins);
        assert_eq!(resolve(Spy, Spy), BothRemoved);
        // Bombs: only a Miner defuses one; every other attacker is lost.
        assert_eq!(resolve(Miner, Bomb), AttackerWins);
        assert_eq!(resolve(Marshal, Bomb), DefenderWins);
        assert_eq!(resolve(Scout, Bomb), DefenderWins);
        assert_eq!(resolve(Sergeant, Flag), AttackerWins);
    }

    #[test]
    fn pos_json_round_trips_and_rejects_off_board() {
        let pos = Pos::new(9, 9).unwrap();
        assert_eq!(serde_json::to_string(&pos).unwrap(), r#"{"row":9,"col":9}"#);
        assert!(serde_json::from_str::<Pos>(r#"{"row":10,"col":0}"#).is_err());
    }
}
