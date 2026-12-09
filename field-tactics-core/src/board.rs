//! Board geometry: lines, neighbors, the river and the headquarters.
//!
//! The board is 8 rows by 6 columns with a river between rows 3 and 4 that
//! can only be crossed on the bridge columns. Rows 0 and 7 each hold one wide
//! headquarters cell that spans columns 2 and 3, so those rows have 5 cells.

use crate::types::{BRIDGE_COLS, COLS, Pos, ROWS};

pub fn is_bridge_col(col: u8) -> bool {
    BRIDGE_COLS.contains(&col)
}

/// The four cells next to the river on bridge columns. Immobile pieces may
/// not start here so the opening position always has a legal move.
pub fn bridge_front_cells() -> [Pos; 4] {
    let cell = |row, col| Pos::new(row, col).expect("on the board");
    [cell(3, 1), cell(3, 4), cell(4, 1), cell(4, 4)]
}

/// Columns whose vertical line passes through this cell (the headquarters
/// belongs to both column 2 and column 3).
pub fn columns_of(pos: Pos) -> Vec<u8> {
    if pos.is_hq() {
        vec![2, 3]
    } else {
        vec![pos.col()]
    }
}

/// One vertical step along a column line, honouring the river.
pub fn vertical_step(col: u8, row: u8, delta: i8) -> Option<Pos> {
    let next = row as i8 + delta;
    if !(0..ROWS as i8).contains(&next) {
        return None;
    }
    let next = next as u8;
    let crosses_river =
        (row == ROWS / 2 - 1 && next == ROWS / 2) || (row == ROWS / 2 && next == ROWS / 2 - 1);
    if crosses_river && !is_bridge_col(col) {
        return None;
    }
    Pos::new(next, col)
}

/// The cells of a row from left to right (5 on headquarters rows, else 6).
pub fn row_line(row: u8) -> Vec<Pos> {
    let mut line: Vec<Pos> = Vec::with_capacity(COLS as usize);
    for col in 0..COLS {
        let cell = Pos::new(row, col).expect("in range");
        if !line.contains(&cell) {
            line.push(cell);
        }
    }
    line
}

/// Orthogonal neighbours, including headquarters links and excluding river
/// crossings away from the bridges.
pub fn neighbors(pos: Pos) -> Vec<Pos> {
    let mut out = Vec::with_capacity(4);
    let line = row_line(pos.row());
    let index = line
        .iter()
        .position(|&p| p == pos)
        .expect("pos is on its row");
    if index > 0 {
        out.push(line[index - 1]);
    }
    if index + 1 < line.len() {
        out.push(line[index + 1]);
    }
    for col in columns_of(pos) {
        for delta in [-1, 1] {
            if let Some(next) = vertical_step(col, pos.row(), delta)
                && !out.contains(&next)
            {
                out.push(next);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(row: u8, col: u8) -> Pos {
        Pos::new(row, col).unwrap()
    }

    #[test]
    fn neighbors_are_symmetric() {
        for a in Pos::all() {
            for b in neighbors(a) {
                assert!(neighbors(b).contains(&a), "{a:?} -> {b:?} is not mutual");
            }
        }
    }

    #[test]
    fn headquarters_links() {
        let mut n = neighbors(p(0, 2));
        n.sort();
        assert_eq!(n, vec![p(0, 1), p(0, 4), p(1, 2), p(1, 3)]);
        let mut n = neighbors(p(7, 3));
        n.sort();
        assert_eq!(n, vec![p(6, 2), p(6, 3), p(7, 1), p(7, 4)]);
    }

    #[test]
    fn river_only_crossable_on_bridges() {
        assert!(neighbors(p(3, 1)).contains(&p(4, 1)));
        assert!(neighbors(p(3, 4)).contains(&p(4, 4)));
        for col in [0, 2, 3, 5] {
            assert!(!neighbors(p(3, col)).contains(&p(4, col)), "col {col}");
        }
    }

    #[test]
    fn rows_have_the_right_width() {
        assert_eq!(row_line(0).len(), 5);
        assert_eq!(row_line(7).len(), 5);
        assert_eq!(row_line(3).len(), 6);
    }
}
