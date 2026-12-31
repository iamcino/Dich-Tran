//! Sinh nước và xét chiếu trên bàn thô.

use crate::types::{Board, Color, Move, Piece};

pub(crate) const ORTHOGONAL: [(i8, i8); 4] = [(-1, 0), (0, -1), (0, 1), (1, 0)];
const DIAGONAL: [(i8, i8); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];

fn offset(sq: usize, dr: i8, dc: i8) -> Option<usize> {
    let row = (sq / 9) as i8 + dr;
    let col = (sq % 9) as i8 + dc;
    ((0..10).contains(&row) && (0..9).contains(&col)).then(|| row as usize * 9 + col as usize)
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

/// Các ô từ mỗi ô đến mép bàn, theo thứ tự hướng của [`ORTHOGONAL`], và số ô của mỗi hướng.
/// Tính sẵn vì xét chiếu là việc engine làm nhiều nhất.
static RAYS: [[([u8; 9], u8); 4]; 90] = {
    let mut rays = [[([0; 9], 0); 4]; 90];
    let mut sq = 0;
    while sq < 90 {
        let mut dir = 0;
        while dir < 4 {
            let (dr, dc) = ORTHOGONAL[dir];
            let mut row = (sq / 9) as i8 + dr;
            let mut col = (sq % 9) as i8 + dc;
            let mut len = 0;
            while row >= 0 && row < 10 && col >= 0 && col < 9 {
                rays[sq][dir].0[len] = (row * 9 + col) as u8;
                len += 1;
                row += dr;
                col += dc;
            }
            rays[sq][dir].1 = len as u8;
            dir += 1;
        }
        sq += 1;
    }
    rays
};

/// Nước của Mã từ mỗi ô: ô chân Mã rồi ô đến, và số nước.
static HORSE: [([(u8, u8); 8], u8); 90] = {
    let mut moves = [([(0, 0); 8], 0); 90];
    let mut sq = 0;
    while sq < 90 {
        let (row, col) = ((sq / 9) as i8, (sq % 9) as i8);
        let mut len = 0;
        let mut way = 0;
        while way < 8 {
            let (dr, dc) = ORTHOGONAL[way / 2];
            let side = if way % 2 == 0 { -1 } else { 1 };
            let (r, c) = if dr != 0 {
                (row + 2 * dr, col + side)
            } else {
                (row + side, col + 2 * dc)
            };
            if r >= 0 && r < 10 && c >= 0 && c < 9 {
                let leg = (row + dr) * 9 + col + dc;
                moves[sq].0[len] = (leg as u8, (r * 9 + c) as u8);
                len += 1;
            }
            way += 1;
        }
        moves[sq].1 = len as u8;
        sq += 1;
    }
    moves
};

/// Mã ở đâu thì đi được tới mỗi ô: ô chân Mã, nằm sát con Mã, rồi ô Mã đứng, và số chỗ.
static HORSED: [([(u8, u8); 8], u8); 90] = {
    let mut from = [([(0, 0); 8], 0); 90];
    let mut sq = 0;
    while sq < 90 {
        let (moves, count) = HORSE[sq];
        let mut i = 0;
        while i < count as usize {
            let (leg, to) = moves[i];
            let list = &mut from[to as usize];
            list.0[list.1 as usize] = (leg, sq as u8);
            list.1 += 1;
            i += 1;
        }
        sq += 1;
    }
    from
};

/// Các ô mà quân nhà đi khỏi hay đi vào thì có thể làm Tướng bị chiếu, mỗi ô một bit. Chỉ đúng
/// khi Tướng `color` đang không bị chiếu. Nước không chạm ô nào ở đây và không phải nước Tướng
/// thì chắc chắn an toàn. `theirs` là các ô có quân địch.
pub(crate) fn guarded(board: &Board, theirs: u128, general: usize, color: Color) -> u128 {
    let enemy = color.opposite().sign();
    let mut mask = 0;
    for (dir, (ray, len)) in RAYS[general].iter().enumerate() {
        if theirs & RAY_BITS[general][dir] == 0 {
            continue;
        }
        let mut passed = 0u128;
        for &sq in &ray[..usize::from(*len)] {
            passed |= 1 << sq;
            let cell = board[usize::from(sq)] * enemy;
            let facing = cell == Piece::General as i8 && ORTHOGONAL[dir].1 == 0;
            if cell == Piece::Chariot as i8 || cell == Piece::Cannon as i8 || facing {
                mask |= passed;
            }
        }
    }
    let horse = Piece::Horse as i8 * enemy;
    for (dr, dc) in DIAGONAL {
        let near = [(2 * dr, dc), (dr, 2 * dc)];
        if let Some(leg) = offset(general, dr, dc)
            && near
                .iter()
                .any(|&(r, c)| offset(general, r, c).is_some_and(|s| board[s] == horse))
        {
            mask |= 1 << leg;
        }
    }
    mask
}

/// Các ô mà một nước chạm tới thì mới có thể làm Tướng ở ô đó bị chiếu: cùng hàng, cùng cột, chỗ
/// Mã chiếu và chân Mã.
const NEAR: [u128; 90] = {
    let mut near = [0; 90];
    let mut general = 0;
    while general < 90 {
        let mut sq = 0;
        while sq < 90 {
            let rows = (sq / 9) as i8 - (general / 9) as i8;
            let cols = (sq % 9) as i8 - (general % 9) as i8;
            if rows == 0 || cols == 0 || rows.abs() + cols.abs() <= 3 {
                near[general] |= 1 << sq;
            }
            sq += 1;
        }
        general += 1;
    }
    near
};

/// Nước từ `from` tới `to` có thể vừa làm Tướng ở `general` bị chiếu không, khi trước đó Tướng
/// này không bị chiếu.
pub(crate) fn may_check(general: usize, from: usize, to: usize) -> bool {
    NEAR[general] & (1 << from | 1 << to) != 0
}

/// Các ô của mỗi hướng trong [`RAYS`], mỗi ô một bit.
static RAY_BITS: [[u128; 4]; 90] = {
    let mut bits = [[0; 4]; 90];
    let mut sq = 0;
    while sq < 90 {
        let mut dir = 0;
        while dir < 4 {
            let (ray, len) = RAYS[sq][dir];
            let mut i = 0;
            while i < len as usize {
                bits[sq][dir] |= 1 << ray[i];
                i += 1;
            }
            dir += 1;
        }
        sq += 1;
    }
    bits
};

/// Chỗ Mã đứng để đi được tới mỗi ô.
static HORSED_BITS: [u128; 90] = {
    let mut bits = [0; 90];
    let mut sq = 0;
    while sq < 90 {
        let (from, count) = HORSED[sq];
        let mut i = 0;
        while i < count as usize {
            bits[sq] |= 1 << from[i].1;
            i += 1;
        }
        sq += 1;
    }
    bits
};

/// Chỗ Tốt Đỏ, rồi Tốt Đen, đứng để ăn được mỗi ô.
static SOLDIER_BITS: [[u128; 90]; 2] = {
    let mut bits = [[0; 90]; 2];
    let mut sq = 0;
    while sq < 90 {
        // Đỏ tiến về hàng nhỏ, và chỉ đi ngang khi đã qua sông.
        if sq < 81 {
            bits[0][sq] |= 1 << (sq + 9);
        }
        if sq >= 9 {
            bits[1][sq] |= 1 << (sq - 9);
        }
        let side = if sq < 45 { 0 } else { 1 };
        if sq % 9 > 0 {
            bits[side][sq] |= 1 << (sq - 1);
        }
        if sq % 9 < 8 {
            bits[side][sq] |= 1 << (sq + 1);
        }
        sq += 1;
    }
    bits
};

/// Quân đầu tiên trong `cells`, các ô có quân trên một hướng, tính từ gốc của hướng đó.
fn nearest(cells: u128, dir: usize) -> usize {
    if ORTHOGONAL[dir].0 + ORTHOGONAL[dir].1 < 0 {
        127 - cells.leading_zeros() as usize
    } else {
        cells.trailing_zeros() as usize
    }
}

/// Như [`general_attacked`], khi đã biết các ô có quân `enemy` và mọi ô có quân `all`. Chỉ đọc
/// `board` ở các ô trong `enemy`, nên hỏi trước được về thế sau một nước mà chưa phải đi nước đó.
pub(crate) fn general_attacked_by(
    board: &Board,
    enemy: u128,
    all: u128,
    general: usize,
    color: Color,
) -> bool {
    let side = color.opposite();
    let is =
        |sq: usize, piece: Piece| enemy & 1 << sq != 0 && board[sq] == piece as i8 * side.sign();
    for (dir, &ray) in RAY_BITS[general].iter().enumerate() {
        if enemy & ray == 0 {
            continue;
        }
        let cells = all & ray;
        let first = nearest(cells, dir);
        if is(first, Piece::Chariot) || ORTHOGONAL[dir].1 == 0 && is(first, Piece::General) {
            return true;
        }
        let rest = cells & !(1 << first);
        if rest != 0 && is(nearest(rest, dir), Piece::Cannon) {
            return true;
        }
    }
    if enemy & HORSED_BITS[general] != 0 {
        let (horses, count) = &HORSED[general];
        if horses[..usize::from(*count)]
            .iter()
            .any(|&(leg, from)| all & 1 << leg == 0 && is(usize::from(from), Piece::Horse))
        {
            return true;
        }
    }
    let mut near = enemy & SOLDIER_BITS[side as usize][general];
    while near != 0 {
        if is(near.trailing_zeros() as usize, Piece::Soldier) {
            return true;
        }
        near &= near - 1;
    }
    false
}

/// Tướng `color` tại `general` có đang bị chiếu không, kể cả lộ mặt Tướng.
pub(crate) fn general_attacked(board: &Board, general: usize, color: Color) -> bool {
    let enemy = color.opposite();
    let cell = |piece: Piece| piece as i8 * enemy.sign();
    let (chariot, cannon) = (cell(Piece::Chariot), cell(Piece::Cannon));

    for (dir, (ray, len)) in RAYS[general].iter().enumerate() {
        let mut pieces = ray[..usize::from(*len)]
            .iter()
            .map(|&sq| board[usize::from(sq)])
            .filter(|&cell| cell != 0);
        let Some(first) = pieces.next() else {
            continue;
        };
        let facing = ORTHOGONAL[dir].1 == 0 && first == cell(Piece::General);
        if first == chariot || facing || pieces.next() == Some(cannon) {
            return true;
        }
    }

    let (horses, count) = &HORSED[general];
    let horse = cell(Piece::Horse);
    if horses[..usize::from(*count)]
        .iter()
        .any(|&(leg, from)| board[usize::from(from)] == horse && board[usize::from(leg)] == 0)
    {
        return true;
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

/// Như [`pseudo_moves`], khi đã biết các ô có quân nhà.
pub(crate) fn moves_from(board: &Board, mut own: u128, color: Color, mut emit: impl FnMut(Move)) {
    while own != 0 {
        let from = own.trailing_zeros() as usize;
        own &= own - 1;
        if let Some((piece, _)) = Piece::from_cell(board[from]) {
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
            let (moves, len) = &HORSE[from];
            for &(leg, to) in &moves[..usize::from(*len)] {
                if board[usize::from(leg)] == 0 {
                    go(usize::from(to));
                }
            }
        }
        Piece::Chariot => {
            for (ray, len) in &RAYS[from] {
                for &to in &ray[..usize::from(*len)] {
                    go(usize::from(to));
                    if board[usize::from(to)] != 0 {
                        break;
                    }
                }
            }
        }
        Piece::Cannon => {
            for (ray, len) in &RAYS[from] {
                let mut squares = ray[..usize::from(*len)].iter().map(|&to| usize::from(to));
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
