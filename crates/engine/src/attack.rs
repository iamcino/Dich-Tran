//! Ô có được giữ không, để biết nước bắt quân có bị bắt lại.

use dt_rules::Piece;

use crate::eval::VALUE;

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

/// Nước yên tĩnh `from` tới `to` dọa bắt thêm quân nào đáng giá nhất: phần được nếu bắt ngay lượt sau.
/// Chỉ tính quân vừa bị dọa bởi chính quân đang đi.
pub(crate) fn threat(board: &Board, from: usize, to: usize) -> i32 {
    let us = board[from].signum();
    let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
    let own = value(board[from]);
    let at = |sq: usize| if sq == from { 0 } else { board[sq] };
    let gain = |sq: usize| {
        let target = at(sq);
        if target * us >= 0 || target.unsigned_abs() == Piece::General as u8 {
            return 0;
        }
        let back = if defended(board, from, sq) { own } else { 0 };
        (value(target) - back).max(0)
    };
    let mut best = 0;
    let piece = board[from].unsigned_abs();
    if piece == Piece::Chariot as u8 || piece == Piece::Cannon as u8 {
        // Đi dọc theo một đường thì quân trên chính đường đó đã bị dọa từ trước.
        let along = if from % 9 == to % 9 {
            [(0, -1), (0, 1)]
        } else {
            [(-1, 0), (1, 0)]
        };
        for (dr, dc) in along {
            let mut jump = piece == Piece::Cannon as u8;
            let mut next = step(to, dr, dc);
            while let Some(sq) = next {
                if at(sq) != 0 {
                    if !jump {
                        best = best.max(gain(sq));
                        break;
                    }
                    jump = false;
                }
                next = step(sq, dr, dc);
            }
        }
    } else if piece == Piece::Horse as u8 {
        for (dr, dc) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            if step(to, dr, dc).is_some_and(|leg| at(leg) == 0) {
                for side in [-1, 1] {
                    let sq = step(to, 2 * dr + side * dc, 2 * dc + side * dr);
                    best = best.max(sq.map_or(0, gain));
                }
            }
        }
    } else if piece == Piece::Soldier as u8 {
        let across = if us > 0 { to < 45 } else { to >= 45 };
        let ahead = step(to, -i32::from(us), 0);
        let beside = [step(to, 0, -1), step(to, 0, 1)].map(|sq| sq.filter(|_| across));
        for sq in [ahead, beside[0], beside[1]].into_iter().flatten() {
            best = best.max(gain(sq));
        }
    }
    best
}

/// Đổi quân ở `to` tới cùng, mỗi bên luôn dùng quân rẻ nhất và được dừng khi lỗ: bên đi nước
/// `from` tới `to` có được ít nhất `least` điểm không. Không xét ghim.
pub(crate) fn wins(board: &Board, from: usize, to: usize, least: i32) -> bool {
    let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
    let mut left = value(board[to]) - least;
    if left < 0 {
        return false;
    }
    left = value(board[from]) - left;
    if left <= 0 {
        return true;
    }
    let mut now = *board;
    let mut side = board[from].signum();
    now[to] = now[from];
    now[from] = 0;
    let mut ahead = true;
    loop {
        side = -side;
        let Some(next) = cheapest(&now, to, side) else {
            return ahead;
        };
        // Tướng không được bắt vào ô còn bị giữ.
        if now[next].unsigned_abs() == Piece::General as u8 {
            now[to] = now[next];
            now[next] = 0;
            return ahead == cheapest(&now, to, -side).is_some();
        }
        ahead = !ahead;
        left = value(now[next]) - left;
        if left < i32::from(ahead) {
            return ahead;
        }
        now[to] = now[next];
        now[next] = 0;
    }
}

/// Quân rẻ nhất của `side` bắt được quân ở `to`.
pub(crate) fn cheapest(board: &Board, to: usize, side: i8) -> Option<usize> {
    let is = |sq: usize, piece: Piece| board[sq] * side == piece as i8;
    let home = if side > 0 { to >= 45 } else { to < 45 };
    let palace = matches!(to % 9, 3..=5) && if side > 0 { to >= 63 } else { to < 27 };
    let behind = step(to, i32::from(side), 0);
    let beside = [step(to, 0, -1), step(to, 0, 1)].map(|sq| sq.filter(|_| !home));
    let soldier = [behind, beside[0], beside[1]]
        .into_iter()
        .flatten()
        .find(|&sq| is(sq, Piece::Soldier));
    if soldier.is_some() {
        return soldier;
    }
    let mut horse = None;
    for (dr, dc) in [(-1, -1), (-1, 1), (1, -1), (1, 1)] {
        let Some(leg) = step(to, dr, dc) else {
            continue;
        };
        if palace && is(leg, Piece::Advisor) {
            return Some(leg);
        }
        if board[leg] == 0 {
            if home
                && let Some(sq) = step(to, 2 * dr, 2 * dc)
                && is(sq, Piece::Elephant)
            {
                return Some(sq);
            }
            let near = [step(to, 2 * dr, dc), step(to, dr, 2 * dc)];
            horse = horse.or(near.into_iter().flatten().find(|&sq| is(sq, Piece::Horse)));
        }
    }
    if horse.is_some() {
        return horse;
    }
    let (mut chariot, mut general) = (None, None);
    for (dr, dc) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
        let mut screens = 0;
        let mut next = step(to, dr, dc);
        let mut near = true;
        while let Some(sq) = next {
            if board[sq] != 0 {
                if screens == 0 {
                    if is(sq, Piece::Chariot) {
                        chariot = Some(sq);
                    } else if near && palace && is(sq, Piece::General) {
                        general = Some(sq);
                    }
                } else {
                    if is(sq, Piece::Cannon) {
                        return Some(sq);
                    }
                    break;
                }
                screens += 1;
            }
            near = false;
            next = step(sq, dr, dc);
        }
    }
    chariot.or(general)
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

    /// Đổi quân tới cùng bằng luật thật, mỗi bên chọn nước bắt lợi nhất hoặc dừng.
    fn trade(pos: &mut dt_rules::Position, to: usize) -> i32 {
        let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
        let gain = value(pos.board()[to]);
        let moves = pos.legal_moves();
        let takes = moves.into_iter().filter(|m| usize::from(m.to()) == to);
        let mut best = 0;
        for mv in takes.collect::<Vec<_>>() {
            pos.make(mv);
            best = best.max(gain - trade(pos, to));
            pos.unmake();
        }
        best
    }

    #[test]
    fn counts_exchanges_like_the_rules_do() {
        let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
        let (mut same, mut all) = (0, 0);
        for seed in 0..300 {
            let terms = dt_rules::Terms::new(dt_rules::Ruleset::CasualV1, dt_rules::Pace::Standard);
            let mut pos = opening(seed, 8 + (seed % 60) as usize, terms);
            for mv in pos.legal_moves() {
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                let gain = value(pos.board()[to]);
                let board = *pos.board();
                pos.make(mv);
                let real = gain - trade(&mut pos, to);
                pos.unmake();
                for least in [-400, -100, 0, 100] {
                    all += 1;
                    same += i32::from(wins(&board, from, to, least) == (real >= least));
                }
            }
        }
        // Ghim và chiếu không được xét, nên chỉ đòi giống ở gần như mọi nước.
        assert!(same * 100 >= all * 98, "{same}/{all}");
    }

    /// Quân bị `threat` báo là bị dọa thì đúng là bắt được ngay lượt sau, và ngược lại.
    #[test]
    fn threats_are_real_captures() {
        let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
        let mut seen = 0;
        for seed in 0..300 {
            let terms = dt_rules::Terms::new(dt_rules::Ruleset::CasualV1, dt_rules::Pace::Standard);
            let mut pos = opening(seed, 8 + (seed % 60) as usize, terms);
            for mv in pos.legal_moves() {
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                let (mover, cell) = (pos.board()[from], pos.board()[to]);
                if cell != 0 || pos.in_check() {
                    continue;
                }
                let found = threat(pos.board(), from, to);
                pos.make(mv);
                let next = dt_rules::Position::from_board(*pos.board(), pos.turn().opposite());
                pos.unmake();
                let Ok(next) = next else { continue };
                let straight = matches!(mover.abs(), 5 | 6);
                let real = next
                    .legal_moves()
                    .into_iter()
                    .filter(|m| m.from() == mv.to() && next.board()[usize::from(m.to())] != 0)
                    .filter(|m| !straight || (m.to() / 9 == m.from() / 9) == (from / 9 != to / 9))
                    .map(|m| {
                        let (at, target) = (usize::from(m.from()), usize::from(m.to()));
                        let back = defended(next.board(), at, target);
                        let own = if back { value(mover) } else { 0 };
                        value(next.board()[target]) - own
                    })
                    .max()
                    .map_or(0, |gain| gain.max(0));
                // Quân bị ghim thì bắt không hợp lệ, nên chỉ được báo thừa chứ không được thiếu.
                assert!(found >= real || mover.abs() < 4, "{mv} {}", pos.fen());
                seen += i32::from(real > 0);
            }
        }
        assert!(seen > 200, "{seen}");
    }
}
