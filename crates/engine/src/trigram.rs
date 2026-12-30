//! Bát quái: ba câu hỏi có hay không về mỗi bên, thành tám quẻ, để biết nên cầm quân theo lối nào.
//!
//! Hào dưới là hơn quân, hào giữa là đang nắm nhịp, hào trên là Tướng yên. Có thì là hào dương, không
//! thì là hào âm. Quẻ của mình đặt cạnh quẻ của đối phương thành 64 cách.

use dt_rules::{Color, Position};

use crate::attack::{defended, wins};
use crate::eval::VALUE;

/// Hơn chừng này điểm quân mới gọi là hơn quân, tức hơn một Tốt qua sông.
const AHEAD: i32 = 100;

/// Tên quẻ theo số: hào dưới là 1, hào giữa là 2, hào trên là 4.
pub const NAMES: [&str; 8] = [
    "Khôn", "Chấn", "Khảm", "Đoài", "Cấn", "Ly", "Tốn", "Càn",
];

/// Số ô có quân của bên kia mà bên đến lượt bắt được có lời, và có nước chiếu nào không mất quân không.
fn reach(pos: &Position) -> (usize, bool) {
    let board = pos.board();
    let (mut hit, mut check) = ([false; 90], false);
    let mut now = pos.clone();
    for mv in pos.legal_moves() {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        if board[to] != 0 {
            hit[to] |= wins(board, from, to, VALUE[1] / 2);
        } else if !check {
            now.make(mv);
            check = now.in_check() && !covered(board, from, to);
            now.unmake();
        }
    }
    (hit.iter().filter(|hit| **hit).count(), check)
}

/// Đi tới ô trống `to` thì có bị bắt không.
fn covered(board: &[i8; 90], from: usize, to: usize) -> bool {
    let mut now = *board;
    // `defended` hỏi về quân đang đứng ở `to`, nên đặt vào đó một quân của bên kia.
    now[to] = -board[from].signum();
    defended(&now, from, to)
}

/// Quẻ của `side`.
pub fn trigram(pos: &Position, side: Color) -> usize {
    let sum = |sign: i32| -> i32 {
        let cells = pos.board().iter().map(|&cell| i32::from(cell) * sign);
        let own = cells.filter(|&cell| cell > 0);
        own.map(|cell| VALUE[cell as usize]).sum()
    };
    let sign = i32::from(side.sign());
    let pressed = pos.in_check();
    let seen = |turn: Color| match (turn == pos.turn(), pressed) {
        (true, _) => reach(pos),
        // Đang chiếu thì đã nắm nhịp, khỏi đếm thêm.
        (false, true) => (0, true),
        (false, false) => {
            let mut again = pos.clone();
            again.pass();
            reach(&again)
        }
    };
    let ((mine, _), (theirs, check)) = (seen(side), seen(side.opposite()));
    let tempo = mine > theirs || pressed && pos.turn() != side;
    let calm = !(check || pressed && pos.turn() == side);
    usize::from(sum(sign) - sum(-sign) >= AHEAD) | usize::from(tempo) << 1 | usize::from(calm) << 2
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_sides_of_the_first_position_look_alike() {
        let pos = Position::initial();
        assert_eq!(trigram(&pos, Color::Red), trigram(&pos, Color::Black));
        assert_eq!(NAMES[trigram(&pos, Color::Red)], "Cấn");
    }

    #[test]
    fn a_rook_up_with_the_move_and_a_safe_general_is_all_yang() {
        let pos = Position::from_fen("3k5/9/9/4p4/9/9/9/9/4R4/4K4 w - - 0 1").unwrap();
        assert_eq!(NAMES[trigram(&pos, Color::Red)], "Càn");
        assert_eq!(NAMES[trigram(&pos, Color::Black)], "Khôn");
    }
}
