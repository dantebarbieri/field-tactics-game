use std::ops::{Index, IndexMut};

use serde::{Deserialize, Serialize};

pub const ROWS: u8 = 8;
pub const COLS: u8 = 6;
pub const BRIDGE_COLS: [u8; 2] = [1, 4];
/// Size of the board array; slots 3 and 45 (the headquarters' right halves) stay unused.
pub const SLOTS: usize = ROWS as usize * COLS as usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Player {
    /// Starts on the bottom of the board (rows 4-7) and advances toward row 0.
    South,
    /// Starts on the top of the board (rows 0-3) and advances toward row 7.
    North,
}

impl Player {
    pub const BOTH: [Player; 2] = [Player::South, Player::North];

    pub fn opponent(self) -> Player {
        match self {
            Player::South => Player::North,
            Player::North => Player::South,
        }
    }

    pub fn index(self) -> usize {
        match self {
            Player::South => 0,
            Player::North => 1,
        }
    }

    /// Row delta of a single step toward the opponent's side.
    pub fn forward(self) -> i8 {
        match self {
            Player::South => -1,
            Player::North => 1,
        }
    }

    pub fn hq(self) -> Pos {
        let row = match self {
            Player::South => ROWS - 1,
            Player::North => 0,
        };
        Pos::new(row, 2).expect("hq is on the board")
    }

    pub fn owns_row(self, row: u8) -> bool {
        match self {
            Player::South => row >= ROWS / 2,
            Player::North => row < ROWS / 2,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerPlayer<T> {
    pub south: T,
    pub north: T,
}

impl<T> Index<Player> for PerPlayer<T> {
    type Output = T;

    fn index(&self, player: Player) -> &T {
        match player {
            Player::South => &self.south,
            Player::North => &self.north,
        }
    }
}

impl<T> IndexMut<Player> for PerPlayer<T> {
    fn index_mut(&mut self, player: Player) -> &mut T {
        match player {
            Player::South => &mut self.south,
            Player::North => &mut self.north,
        }
    }
}

/// Piece types, listed strongest officer first. Declaration order is the rank
/// order used by the combat rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PieceKind {
    General,
    LtGeneral,
    MajorGeneral,
    Colonel,
    LtColonel,
    Major,
    Captain,
    FirstLieutenant,
    SecondLieutenant,
    Airplane,
    Tank,
    Cavalry,
    Engineer,
    Spy,
    Mine,
    /// The DS game's Regiment. The id stays `flag` in saved games; players only see "Regiment".
    Flag,
}

impl PieceKind {
    pub const ALL: [PieceKind; 16] = [
        PieceKind::General,
        PieceKind::LtGeneral,
        PieceKind::MajorGeneral,
        PieceKind::Colonel,
        PieceKind::LtColonel,
        PieceKind::Major,
        PieceKind::Captain,
        PieceKind::FirstLieutenant,
        PieceKind::SecondLieutenant,
        PieceKind::Airplane,
        PieceKind::Tank,
        PieceKind::Cavalry,
        PieceKind::Engineer,
        PieceKind::Spy,
        PieceKind::Mine,
        PieceKind::Flag,
    ];

    /// Copies of this piece each side starts with.
    pub fn roster_count(self) -> u8 {
        use PieceKind::*;
        match self {
            General | LtGeneral | MajorGeneral | Colonel | LtColonel | Major | Cavalry | Spy
            | Flag => 1,
            Captain | FirstLieutenant | SecondLieutenant | Airplane | Tank | Engineer | Mine => 2,
        }
    }

    /// Officer rank, 0 (General) to 8 (Second Lieutenant); `None` for special pieces.
    pub fn officer_rank(self) -> Option<u8> {
        (self <= PieceKind::SecondLieutenant).then_some(self as u8)
    }

    pub fn is_immobile(self) -> bool {
        matches!(self, PieceKind::Mine | PieceKind::Flag)
    }

    /// Only these officers win the game by entering the enemy headquarters.
    pub fn can_capture_hq(self) -> bool {
        self <= PieceKind::Major
    }
}

pub fn roster_total() -> u8 {
    PieceKind::ALL.iter().map(|k| k.roster_count()).sum()
}

/// A cell on the 46-cell board. Row 0 is the top. The two headquarters
/// (rows 0 and 7) are single cells spanning columns 2 and 3; they are always
/// stored as column 2 so every cell has exactly one `Pos`.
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
        if row >= ROWS || col >= COLS {
            return None;
        }
        let col = if (row == 0 || row == ROWS - 1) && col == 3 {
            2
        } else {
            col
        };
        Some(Pos { row, col })
    }

    pub fn row(self) -> u8 {
        self.row
    }

    pub fn col(self) -> u8 {
        self.col
    }

    pub fn is_hq(self) -> bool {
        (self.row == 0 || self.row == ROWS - 1) && self.col == 2
    }

    pub(crate) fn slot(self) -> usize {
        self.row as usize * COLS as usize + self.col as usize
    }

    /// Inverse of `slot`; `None` for the unused slots (the HQ's right half) and out of range.
    pub(crate) fn from_slot(slot: usize) -> Option<Pos> {
        let pos = Pos::new((slot / COLS as usize) as u8, (slot % COLS as usize) as u8)?;
        (pos.slot() == slot).then_some(pos)
    }

    /// Every cell of the board, top-left to bottom-right (46 cells).
    pub fn all() -> Vec<Pos> {
        let mut cells = Vec::with_capacity(46);
        for row in 0..ROWS {
            for col in 0..COLS {
                let cell = Pos::new(row, col).expect("in range");
                if !cells.contains(&cell) {
                    cells.push(cell);
                }
            }
        }
        cells
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Move {
    pub from: Pos,
    pub to: Pos,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roster_has_23_pieces_and_board_46_cells() {
        assert_eq!(roster_total(), 23);
        assert_eq!(Pos::all().len(), 46);
    }

    /// The DS rules list these counts; the frontend's `ROSTER` must match.
    #[test]
    fn roster_counts_match_the_ds_inventory() {
        use PieceKind::*;
        let counts = [
            (General, 1),
            (LtGeneral, 1),
            (MajorGeneral, 1),
            (Colonel, 1),
            (LtColonel, 1),
            (Major, 1),
            (Captain, 2),
            (FirstLieutenant, 2),
            (SecondLieutenant, 2),
            (Airplane, 2),
            (Tank, 2),
            (Cavalry, 1),
            (Engineer, 2),
            (Spy, 1),
            (Mine, 2),
            (Flag, 1),
        ];
        assert_eq!(counts.len(), PieceKind::ALL.len());
        for (kind, count) in counts {
            assert_eq!(kind.roster_count(), count, "{kind:?}");
        }
    }

    #[test]
    fn hq_cells_are_canonical() {
        assert_eq!(Pos::new(0, 3), Pos::new(0, 2));
        assert_eq!(Pos::new(7, 3), Pos::new(7, 2));
        assert_ne!(Pos::new(3, 3), Pos::new(3, 2));
        assert!(Pos::new(8, 0).is_none() && Pos::new(0, 6).is_none());
    }

    #[test]
    fn pos_json_round_trips_and_rejects_off_board() {
        let pos = Pos::new(7, 3).unwrap();
        assert_eq!(serde_json::to_string(&pos).unwrap(), r#"{"row":7,"col":2}"#);
        assert!(serde_json::from_str::<Pos>(r#"{"row":9,"col":0}"#).is_err());
        assert_eq!(
            serde_json::from_str::<Pos>(r#"{"row":0,"col":3}"#).unwrap(),
            Pos::new(0, 2).unwrap()
        );
    }
}
