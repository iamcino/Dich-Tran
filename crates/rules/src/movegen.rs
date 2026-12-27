//! Sinh nước và xét chiếu trên bàn thô.

use crate::types::{Board, Color, Move, Piece};

pub(crate) const ORTHOGONAL: [(i8, i8); 4] = [(-1, 0), (0, -1), (0, 1), (1, 0)];
const DIAGONAL: [(i8, i8); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];

fn offset(sq: usize, dr: i8, dc: i8) -> Option<usize> {
    let row = (sq / 9) as i8 + dr;
    let col = (sq % 9) as i8 + dc;
    ((0..10).contains(&row) && (0..9).contains(&col)).then(|| row as usize * 9 + col as usize)
}

/// Các ô từ `sq` (không kể `sq`) theo một hướng đến mép bàn.
fn ray(sq: usize, (dr, dc): (i8, i8)) -> impl Iterator<Item = usize> {
    std::iter::successors(offset(sq, dr, dc), move |&s| offset(s, dr, dc))
}

pub(crate) fn in_palace(sq: usize, color: Color) -> bool {
    let row = sq / 9;
    (3..=5).contains(&(sq % 9))
        && match color {
            Color::Red => row >= 7,
            Color::Black => row <= 2,
        }
}

pub(crate) fn on_own_side(sq: usize, color: Color) -> bool {
    match color {
        Color::Red => sq >= 45,
        Color::Black => sq < 45,
    }
}

fn forward(color: Color) -> i8 {
    match color {
        Color::Red => -1,
        Color::Black => 1,
    }
}

/// Tướng `color` tại `general` có đang bị chiếu không, kể cả lộ mặt Tướng.
pub(crate) fn general_attacked(board: &Board, general: usize, color: Color) -> bool {
    let enemy = color.opposite();
    let cell = |piece: Piece| piece as i8 * enemy.sign();

    for dir in ORTHOGONAL {
        let mut pieces = ray(general, dir).filter(|&s| board[s] != 0);
        if let Some(first) = pieces.next() {
            let facing = dir.1 == 0 && board[first] == cell(Piece::General);
            if facing || board[first] == cell(Piece::Chariot) {
                return true;
            }
        }
        if pieces
            .next()
            .is_some_and(|second| board[second] == cell(Piece::Cannon))
        {
            return true;
        }
    }

    // Chân Mã nằm sát con Mã, không phải sát Tướng.
    for (dr, dc) in DIAGONAL {
        for (horse, leg) in [((2 * dr, dc), (dr, dc)), ((dr, 2 * dc), (dr, dc))] {
            if let Some(from) = offset(general, horse.0, horse.1)
                && board[from] == cell(Piece::Horse)
                && offset(general, leg.0, leg.1).is_some_and(|s| board[s] == 0)
            {
                return true;
            }
        }
    }

    // Tốt địch đứng trước mặt, hoặc đứng ngang sau khi qua sông.
    let soldier = cell(Piece::Soldier);
    let ahead = offset(general, -forward(enemy), 0);
    let beside = [offset(general, 0, -1), offset(general, 0, 1)];
    ahead.is_some_and(|s| board[s] == soldier)
        || beside
            .into_iter()
            .flatten()
            .any(|s| board[s] == soldier && !on_own_side(s, enemy))
}

/// Như [`general_attacked`] trong cờ úp: quân đã lật còn có Sĩ và Tượng đi khắp bàn.
/// Quân úp (±8) không có trong các mã này nên chỉ là quân cản hoặc ngòi.
pub(crate) fn general_attacked_roaming(board: &Board, general: usize, color: Color) -> bool {
    let enemy = color.opposite().sign();
    general_attacked(board, general, color)
        || DIAGONAL.into_iter().any(|(dr, dc)| {
            let Some(near) = offset(general, dr, dc) else {
                return false;
            };
            // Mắt Tượng nằm giữa, nên nhìn từ hai đầu đều như nhau.
            board[near] == Piece::Advisor as i8 * enemy
                || board[near] == 0
                    && offset(general, 2 * dr, 2 * dc)
                        .is_some_and(|far| board[far] == Piece::Elephant as i8 * enemy)
        })
}

/// Nước đúng cách đi của quân, chưa loại nước để Tướng bị chiếu.
pub(crate) fn pseudo_moves(board: &Board, color: Color, mut emit: impl FnMut(Move)) {
    for from in 0..90 {
        if let Some((piece, owner)) = Piece::from_cell(board[from])
            && owner == color
        {
            piece_moves(board, from, piece, color, false, &mut emit);
        }
    }
}

/// Nước của một quân `piece` đứng ở `from`. `roam` cho Sĩ ra khỏi cung và Tượng qua
/// sông, như quân đã lật trong cờ úp.
pub(crate) fn piece_moves(
    board: &Board,
    from: usize,
    piece: Piece,
    color: Color,
    roam: bool,
    emit: &mut impl FnMut(Move),
) {
    let mut go = |to: usize| {
        if board[to] * color.sign() <= 0 {
            emit(Move::from_index(from, to));
        }
    };
    match piece {
        Piece::General => ORTHOGONAL
            .iter()
            .filter_map(|&(dr, dc)| offset(from, dr, dc))
            .filter(|&to| in_palace(to, color))
            .for_each(go),
        Piece::Advisor => DIAGONAL
            .iter()
            .filter_map(|&(dr, dc)| offset(from, dr, dc))
            .filter(|&to| roam || in_palace(to, color))
            .for_each(go),
        Piece::Elephant => {
            for (dr, dc) in DIAGONAL {
                if let Some(to) = offset(from, 2 * dr, 2 * dc)
                    && (roam || on_own_side(to, color))
                    && offset(from, dr, dc).is_some_and(|eye| board[eye] == 0)
                {
                    go(to);
                }
            }
        }
        Piece::Horse => {
            for (dr, dc) in ORTHOGONAL {
                if offset(from, dr, dc).is_none_or(|leg| board[leg] != 0) {
                    continue;
                }
                for side in [-1, 1] {
                    let (r, c) = if dr != 0 {
                        (2 * dr, side)
                    } else {
                        (side, 2 * dc)
                    };
                    if let Some(to) = offset(from, r, c) {
                        go(to);
                    }
                }
            }
        }
        Piece::Chariot => {
            for dir in ORTHOGONAL {
                for to in ray(from, dir) {
                    go(to);
                    if board[to] != 0 {
                        break;
                    }
                }
            }
        }
        Piece::Cannon => {
            for dir in ORTHOGONAL {
                let mut squares = ray(from, dir);
                // Hết đoạn trống thì `find` đã nuốt ngòi, ô có quân kế tiếp là đích ăn.
                let screen = squares.by_ref().find(|&to| {
                    if board[to] == 0 {
                        go(to);
                    }
                    board[to] != 0
                });
                if screen.is_some()
                    && let Some(target) = squares.find(|&to| board[to] != 0)
                {
                    go(target);
                }
            }
        }
        Piece::Soldier => {
            if let Some(to) = offset(from, forward(color), 0) {
                go(to);
            }
            if !on_own_side(from, color) {
                [-1, 1]
                    .iter()
                    .filter_map(|&dc| offset(from, 0, dc))
                    .for_each(go);
            }
        }
    }
}
