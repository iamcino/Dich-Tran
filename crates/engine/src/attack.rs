//! Ô có được giữ không, để biết nước bắt quân có bị bắt lại.

use dt_rules::Piece;

type Board = [i8; 90];

fn step(sq: usize, dr: i32, dc: i32) -> Option<usize> {
    let (row, col) = ((sq / 9) as i32 + dr, (sq % 9) as i32 + dc);
    ((0..10).contains(&row) && (0..9).contains(&col)).then(|| (row * 9 + col) as usize)
}

/// Sau khi quân ở `from` bắt quân ở `to`, bên kia có quân nào bắt lại được không.
/// Không xét ghim, nên đôi khi nói có trong khi nước bắt lại không hợp lệ.
pub(crate) fn defended(board: &Board, from: usize, to: usize) -> bool {
    let them = board[to].signum();
    let at = |sq: usize| if sq == from { 0 } else { board[sq] * them };
    let is = |sq: usize, piece: Piece| at(sq) == piece as i8;
    let palace = matches!(to % 9, 3..=5) && if them > 0 { to >= 63 } else { to < 27 };
    let home = if them > 0 { to >= 45 } else { to < 45 };

    for (dr, dc) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let mut screens = 0;
        let mut next = step(to, dr, dc);
        let mut near = true;
        while let Some(sq) = next {
            if at(sq) != 0 {
                let hit = if screens == 0 {
                    is(sq, Piece::Chariot) || near && palace && is(sq, Piece::General)
                } else {
                    is(sq, Piece::Cannon)
                };
                if hit {
                    return true;
                }
                screens += 1;
                if screens == 2 {
                    break;
                }
            }
            near = false;
            next = step(sq, dr, dc);
        }
    }
    // Tốt Đỏ tiến về hàng nhỏ, nên giữ ô ngay trước mặt; qua sông thì giữ cả hai bên.
    let behind = step(to, i32::from(them), 0);
    if behind.is_some_and(|sq| is(sq, Piece::Soldier)) {
        return true;
    }
    let beside = [step(to, 0, -1), step(to, 0, 1)];
    if !home
        && beside
            .into_iter()
            .flatten()
            .any(|sq| is(sq, Piece::Soldier))
    {
        return true;
    }
    for (dr, dc) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let Some(leg) = step(to, dr, dc) else {
            continue;
        };
        if palace && is(leg, Piece::Advisor) {
            return true;
        }
        // Chân Mã nằm sát con Mã, mắt Tượng nằm giữa: nhìn từ `to` đều là ô chéo này.
        if at(leg) == 0 {
            let horses = [step(to, 2 * dr, dc), step(to, dr, 2 * dc)];
            if horses.into_iter().flatten().any(|sq| is(sq, Piece::Horse))
                || home && step(to, 2 * dr, 2 * dc).is_some_and(|sq| is(sq, Piece::Elephant))
            {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use dt_rules::Move;

    use super::*;
    use crate::learn::opening;

    #[test]
    fn agrees_with_the_moves_of_the_rules() {
        let mut seen = [0; 2];
        for seed in 0..300 {
            let terms = dt_rules::Terms::new(dt_rules::Ruleset::CasualV1, dt_rules::Pace::Standard);
            let mut pos = opening(seed, 8 + (seed % 60) as usize, terms);
            let captures: Vec<Move> = {
                let board = *pos.board();
                let all = pos.legal_moves();
                all.into_iter()
                    .filter(|m| board[usize::from(m.to())] != 0)
                    .collect()
            };
            for mv in captures {
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                let guess = defended(pos.board(), from, to);
                pos.make(mv);
                let real = pos.legal_moves().iter().any(|m| m.to() == mv.to());
                // Nước bắt lại hợp lệ thì chắc chắn phải được thấy.
                assert!(guess || !real, "{mv} {}", pos.fen());
                seen[usize::from(real)] += 1;
                pos.unmake();
            }
        }
        assert!(seen.iter().all(|&n| n > 50), "{seen:?}");
    }
}
