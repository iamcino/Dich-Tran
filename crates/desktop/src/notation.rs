//! Human-readable Vietnamese descriptive notation from committed history, never
//! used to validate a move. File numbers are relative to the moving side.
use dt_protocol::{Move, Snapshot};

pub fn history(snapshot: &Snapshot, coordinates: bool) -> Vec<String> {
    if coordinates {
        return snapshot.history.iter().map(|&m| String::from(m)).collect();
    }
    let mut board = snapshot
        .initial_board
        .as_ref()
        .map(|b| b.cells().to_vec())
        .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
    let mut out = Vec::with_capacity(snapshot.history.len());
    for &mv in &snapshot.history {
        out.push(describe(&board, mv));
        board[mv.to().index()] = board[mv.from().index()];
        board[mv.from().index()] = 0;
    }
    out
}
fn describe(board: &[i8], mv: Move) -> String {
    let from = mv.from().index();
    let to = mv.to().index();
    let cell = board[from];
    let piece = cell.unsigned_abs();
    if !(1..=7).contains(&piece) {
        return String::from(mv);
    }
    let red = cell > 0;
    let row = from / 9;
    let col = from % 9;
    let dest_row = to / 9;
    let dest_col = to % 9;
    let file = |c: usize| if red { 9 - c } else { c + 1 };
    let mut same_file = (0..10)
        .filter(|&r| board[r * 9 + col] == cell)
        .collect::<Vec<_>>();
    if !red {
        same_file.reverse();
    }
    let source = if same_file.len() > 1 {
        let rank = same_file.iter().position(|r| *r == row).unwrap_or_default();
        if rank == 0 {
            "t".into()
        } else if rank + 1 == same_file.len() {
            "s".into()
        } else if same_file.len() == 3 {
            "g".into()
        } else {
            format!("{}", rank + 1)
        }
    } else {
        file(col).to_string()
    };
    let name = ["", "Tg", "S", "T", "M", "X", "P", "B"][usize::from(piece)];
    let (verb, num) = if row == dest_row {
        ("bình", file(dest_col))
    } else {
        let advance = if red { dest_row < row } else { dest_row > row };
        let number = if matches!(piece, 2..=4) {
            file(dest_col)
        } else {
            row.abs_diff(dest_row)
        };
        (if advance { "tiến" } else { "thoái" }, number)
    };
    format!("{name}{source} {verb} {num}")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dt01_descriptive_notation_uses_side_relative_files() {
        let fixture: Vec<Snapshot> =
            serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
        assert_eq!(
            history(&fixture[4], false),
            ["P2 bình 5", "P8 bình 5", "M8 tiến 7", "M2 tiến 3"]
        );
        assert_eq!(history(&fixture[4], true), ["h2e2", "h7e7", "b0c2", "b9c7"]);
    }
}
