//! Ô có được giữ không, để biết nước bắt quân có bị bắt lại.

use dt_rules::Piece;

use crate::eval::VALUE;

type Board = [i8; 90];

const fn step(sq: usize, dr: i32, dc: i32) -> Option<usize> {
    let (row, col) = ((sq / 9) as i32 + dr, (sq % 9) as i32 + dc);
    if row < 0 || row > 9 || col < 0 || col > 8 {
        return None;
    }
    Some((row * 9 + col) as usize)
}

/// Không có ô nào ở hướng này.
const NONE: u8 = 90;

const fn cell(sq: Option<usize>) -> u8 {
    match sq {
        Some(sq) => sq as u8,
        None => NONE,
    }
}

const SIDES: [(i32, i32); 4] = [(-1, 0), (1, 0), (0, -1), (0, 1)];
const CORNERS: [(i32, i32); 4] = [(-1, -1), (-1, 1), (1, -1), (1, 1)];

/// Các ô thẳng hàng từ mỗi ô ra bốn phía của [`SIDES`], gần trước xa sau, hết thì là [`NONE`].
static RAYS: [[[u8; 10]; 4]; 90] = {
    let mut rays = [[[NONE; 10]; 4]; 90];
    let mut sq = 0;
    while sq < 90 {
        let mut d = 0;
        while d < 4 {
            let (mut at, mut n) = (sq, 0);
            while let Some(next) = step(at, SIDES[d].0, SIDES[d].1) {
                rays[sq][d][n] = next as u8;
                (at, n) = (next, n + 1);
            }
            d += 1;
        }
        sq += 1;
    }
    rays
};

/// Theo từng góc của [`CORNERS`]: ô chéo kề, hai ô mà con Mã đứng đó nhảy tới được qua ô chéo ấy, và ô
/// mà con Tượng đứng đó nhảy tới được.
static DIAGONALS: [[[u8; 4]; 4]; 90] = {
    let mut all = [[[NONE; 4]; 4]; 90];
    let mut sq = 0;
    while sq < 90 {
        let mut d = 0;
        while d < 4 {
            let (dr, dc) = CORNERS[d];
            all[sq][d] = [
                cell(step(sq, dr, dc)),
                cell(step(sq, 2 * dr, dc)),
                cell(step(sq, dr, 2 * dc)),
                cell(step(sq, 2 * dr, 2 * dc)),
            ];
            d += 1;
        }
        sq += 1;
    }
    all
};

/// Theo từng phía của [`SIDES`]: chân Mã, rồi hai ô con Mã đứng ở đây nhảy tới qua chân ấy.
static JUMPS: [[[u8; 3]; 4]; 90] = {
    let mut all = [[[NONE; 3]; 4]; 90];
    let mut sq = 0;
    while sq < 90 {
        let mut d = 0;
        while d < 4 {
            let (dr, dc) = SIDES[d];
            all[sq][d] = [
                cell(step(sq, dr, dc)),
                cell(step(sq, 2 * dr - dc, 2 * dc - dr)),
                cell(step(sq, 2 * dr + dc, 2 * dc + dr)),
            ];
            d += 1;
        }
        sq += 1;
    }
    all
};

/// Như [`RAYS`], mỗi tia là một tập ô.
static LINES: [[u128; 4]; 91] = {
    let mut lines = [[0; 4]; 91];
    let mut sq = 0;
    while sq < 90 {
        let mut d = 0;
        while d < 4 {
            let mut n = 0;
            while RAYS[sq][d][n] != NONE {
                lines[sq][d] |= 1 << RAYS[sq][d][n];
                n += 1;
            }
            d += 1;
        }
        sq += 1;
    }
    lines
};

/// Quân gần nhất theo hướng `side` trong `cells`, mọi quân đều nằm trên tia ấy. [`NONE`] khi không có.
fn nearest(cells: u128, side: usize) -> usize {
    if cells == 0 {
        usize::from(NONE)
    } else if side.is_multiple_of(2) {
        127 - cells.leading_zeros() as usize
    } else {
        cells.trailing_zeros() as usize
    }
}

/// Theo hướng `side` từ `sq`: các ô tới hết quân thứ nhất, rồi các ô sau đó tới hết quân thứ hai.
fn spans(all: u128, sq: usize, side: usize) -> [u128; 2] {
    let line = LINES[sq][side];
    let past = LINES[nearest(line & all, side)][side];
    let far = past & !LINES[nearest(past & all, side)][side];
    [line & !past, far]
}

fn ray(sq: usize, side: usize) -> impl Iterator<Item = usize> {
    RAYS[sq][side]
        .iter()
        .take_while(|&&next| next != NONE)
        .map(|&next| usize::from(next))
}

/// Tập ô bắt được theo bậc quân bắt: Tốt, Sĩ Tượng, Mã Pháo, Xe, Tướng.
pub(crate) type Reach = [u128; 5];

/// Các ô tới được từ mỗi ô, tính sẵn. Hướng của Mã theo [`SIDES`], của Tượng theo [`CORNERS`].
struct Steps {
    /// Chân Mã theo từng phía, [`NONE`] khi ngoài bàn.
    legs: [[u8; 4]; 90],
    horse: [[u128; 4]; 90],
    /// Mắt Tượng theo từng góc.
    eyes: [[u8; 4]; 90],
    /// Chỉ trong nửa bàn nhà, rồi khắp bàn.
    elephant: [[[u128; 4]; 90]; 2],
    /// Chỉ trong cung, rồi khắp bàn.
    advisor: [[u128; 90]; 2],
    general: [u128; 90],
    /// Đỏ rồi Đen.
    soldier: [[u128; 90]; 2],
}

const fn in_palace(sq: u8) -> bool {
    sq != NONE && sq % 9 >= 3 && sq % 9 <= 5 && (sq >= 63 || sq < 27)
}

const fn bit(sq: u8) -> u128 {
    if sq == NONE { 0 } else { 1 << sq }
}

static STEPS: Steps = {
    let mut steps = Steps {
        legs: [[NONE; 4]; 90],
        horse: [[0; 4]; 90],
        eyes: [[NONE; 4]; 90],
        elephant: [[[0; 4]; 90]; 2],
        advisor: [[0; 90]; 2],
        general: [0; 90],
        soldier: [[0; 90]; 2],
    };
    let mut sq = 0;
    while sq < 90 {
        let mut d = 0;
        while d < 4 {
            let [leg, a, b] = JUMPS[sq][d];
            steps.legs[sq][d] = leg;
            steps.horse[sq][d] = bit(a) | bit(b);
            let [eye, _, _, far] = DIAGONALS[sq][d];
            steps.eyes[sq][d] = eye;
            if (far >= 45) == (sq >= 45) {
                steps.elephant[0][sq][d] = bit(far);
            }
            steps.elephant[1][sq][d] = bit(far);
            if in_palace(eye) {
                steps.advisor[0][sq] |= bit(eye);
            }
            steps.advisor[1][sq] |= bit(eye);
            let near = RAYS[sq][d][0];
            if in_palace(near) {
                steps.general[sq] |= bit(near);
            }
            d += 1;
        }
        let across = bit(cell(step(sq, 0, -1))) | bit(cell(step(sq, 0, 1)));
        steps.soldier[0][sq] = bit(cell(step(sq, -1, 0))) | if sq < 45 { across } else { 0 };
        steps.soldier[1][sq] = bit(cell(step(sq, 1, 0))) | if sq >= 45 { across } else { 0 };
        sq += 1;
    }
    steps
};

/// Như [`spans`] cho cả hai phía trong cùng hàng, gộp lại.
fn along_row(all: u128, sq: usize) -> [u128; 2] {
    let first = sq / 9 * 9;
    let row = (all >> first) as u32 & 511;
    let at = 1u32 << (sq - first);
    let (low, high) = (at - 1, 511 & !(2 * at - 1));
    // Từ bit thấp nhất của `set` trở xuống, hoặc mọi bit khi `set` rỗng.
    let up_to = |set: u32| set ^ set.wrapping_sub(1);
    // Từ bit cao nhất của `set` trở lên, hoặc mọi bit khi `set` rỗng.
    let down_to =
        |set: u32| !(u32::MAX >> set.leading_zeros().min(31) >> 1) | if set == 0 { 1 } else { 0 };
    let (right, left) = (row & high, row & low);
    let near_right = high & up_to(right);
    let near_left = if left == 0 { low } else { low & down_to(left) };
    let far_right = high & up_to(right & right.wrapping_sub(1)) & !near_right;
    let second = left & !near_left;
    let far_left = if second == 0 {
        low
    } else {
        low & down_to(second)
    } & !near_left;
    [near_right | near_left, far_right | far_left].map(|part| u128::from(part) << first)
}

/// `cells` là các ô có quân của `side`. Mọi ô mà chúng đang bắt được nếu có quân đối phương ở đó, mỗi ô một bit. Không xét ghim.
/// `FREE` là Sĩ và Tượng đi khắp bàn như quân đã lật trong cờ úp.
pub(crate) fn reach<const FREE: bool>(
    board: &Board,
    mut cells: u128,
    all: u128,
    side: i8,
) -> Reach {
    let mut by = Reach::default();
    let free = usize::from(FREE);
    // Mọi bit bật khi ô `sq` trống hay nằm ngoài bàn.
    let open = |sq: u8| (all >> sq & 1).wrapping_sub(1);
    while cells != 0 {
        let sq = cells.trailing_zeros() as usize;
        cells &= cells - 1;
        let kind = board[sq].unsigned_abs();
        if kind == Piece::Soldier as u8 {
            by[0] |= STEPS.soldier[usize::from(side < 0)][sq];
        } else if kind == Piece::Chariot as u8 {
            by[3] |= spans(all, sq, 0)[0] | spans(all, sq, 1)[0] | along_row(all, sq)[0];
        } else if kind == Piece::Cannon as u8 {
            by[2] |= spans(all, sq, 0)[1] | spans(all, sq, 1)[1] | along_row(all, sq)[1];
        } else if kind == Piece::Horse as u8 {
            for d in 0..4 {
                by[2] |= STEPS.horse[sq][d] & open(STEPS.legs[sq][d]);
            }
        } else if kind == Piece::Advisor as u8 {
            by[1] |= STEPS.advisor[free][sq];
        } else if kind == Piece::General as u8 {
            by[4] |= STEPS.general[sq];
        } else {
            for d in 0..4 {
                by[1] |= STEPS.elephant[free][sq][d] & open(STEPS.eyes[sq][d]);
            }
        }
    }
    by
}

/// Sau khi quân ở `from` bắt quân ở `to`, bên kia có quân nào bắt lại được không.
/// Không xét ghim, nên đôi khi nói có trong khi nước bắt lại không hợp lệ.
pub(crate) fn defended(board: &Board, from: usize, to: usize) -> bool {
    let them = board[to].signum();
    let at = |sq: usize| if sq == from { 0 } else { board[sq] * them };
    let is = |sq: usize, piece: Piece| at(sq) == piece as i8;
    let palace = matches!(to % 9, 3..=5) && if them > 0 { to >= 63 } else { to < 27 };
    let home = if them > 0 { to >= 45 } else { to < 45 };

    for d in 0..4 {
        let mut screens = 0;
        let mut near = true;
        for sq in ray(to, d) {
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
    let has = |sq: u8, piece: Piece| sq != NONE && is(usize::from(sq), piece);
    for [leg, a, b, far] in DIAGONALS[to] {
        if leg == NONE {
            continue;
        }
        if palace && has(leg, Piece::Advisor) {
            return true;
        }
        // Chân Mã nằm sát con Mã, mắt Tượng nằm giữa: nhìn từ `to` đều là ô chéo này.
        if at(usize::from(leg)) == 0
            && (has(a, Piece::Horse) || has(b, Piece::Horse) || home && has(far, Piece::Elephant))
        {
            return true;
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
        let along = if from % 9 == to % 9 { [2, 3] } else { [0, 1] };
        for d in along {
            let mut jump = piece == Piece::Cannon as u8;
            for sq in ray(to, d) {
                if at(sq) != 0 {
                    if !jump {
                        best = best.max(gain(sq));
                        break;
                    }
                    jump = false;
                }
            }
        }
    } else if piece == Piece::Horse as u8 {
        for [leg, a, b] in JUMPS[to] {
            if leg != NONE && at(usize::from(leg)) == 0 {
                for sq in [a, b] {
                    if sq != NONE {
                        best = best.max(gain(usize::from(sq)));
                    }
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
    let has = |sq: u8, piece: Piece| sq != NONE && is(usize::from(sq), piece);
    for [leg, a, b, far] in DIAGONALS[to] {
        if leg == NONE {
            continue;
        }
        if palace && has(leg, Piece::Advisor) {
            return Some(usize::from(leg));
        }
        if board[usize::from(leg)] == 0 {
            if home && has(far, Piece::Elephant) {
                return Some(usize::from(far));
            }
            if horse.is_none() {
                let near = [a, b].into_iter().find(|&sq| has(sq, Piece::Horse));
                horse = near.map(usize::from);
            }
        }
    }
    if horse.is_some() {
        return horse;
    }
    let (mut chariot, mut general) = (None, None);
    for d in 0..4 {
        let mut screens = 0;
        let mut near = true;
        for sq in ray(to, d) {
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
        }
    }
    chariot.or(general)
}

/// Các ô mà một loại quân của mình đứng vào thì dọa bắt được quân có lời: lời nhiều, rồi lời ít.
pub(crate) type Aims = [[u128; 2]; 8];

/// Dọa bắt lời ít nhất chừng này mới đáng kể, và từ chừng nào thì là lời nhiều.
const GAINS: [i32; 2] = [50, 250];

/// `cells` là các ô có quân đối phương, `all` là mọi ô có quân, `held` là các ô họ đang giữ, `us` là phe mình. Nhìn trên bàn lúc
/// chưa đi, và chỉ xét Xe, Pháo, Mã, Tốt.
pub(crate) fn aims(board: &Board, mut cells: u128, all: u128, held: u128, us: i8) -> Aims {
    let mut aims = Aims::default();
    while cells != 0 {
        let sq = cells.trailing_zeros() as usize;
        cells &= cells - 1;
        let kind = board[sq].unsigned_abs();
        if kind == Piece::General as u8 {
            continue;
        }
        let target = VALUE[usize::from(kind)];
        let level = |own: Piece| {
            let back = if held >> sq & 1 == 1 {
                VALUE[own as usize]
            } else {
                0
            };
            let gain = target - back;
            (gain >= GAINS[0]).then_some(usize::from(gain < GAINS[1]))
        };
        let [chariot, cannon] = [level(Piece::Chariot), level(Piece::Cannon)];
        if chariot.is_some() || cannon.is_some() {
            let (mut near, mut far) = (0u128, 0u128);
            for d in 0..4 {
                let [first, second] = spans(all, sq, d);
                near |= first & !all;
                far |= second & !all;
            }
            if let Some(level) = chariot {
                aims[Piece::Chariot as usize][level] |= near;
            }
            if let Some(level) = cannon {
                aims[Piece::Cannon as usize][level] |= far;
            }
        }
        if let Some(level) = level(Piece::Horse) {
            for [leg, a, b, _] in DIAGONALS[sq] {
                if leg != NONE && board[usize::from(leg)] == 0 {
                    aims[Piece::Horse as usize][level] |= 1 << a | 1 << b;
                }
            }
        }
        if let Some(level) = level(Piece::Soldier) {
            let into = &mut aims[Piece::Soldier as usize][level];
            let across = if us > 0 { sq < 45 } else { sq >= 45 };
            *into |= 1 << cell(step(sq, i32::from(us), 0));
            if across {
                *into |= 1 << cell(step(sq, 0, -1)) | 1 << cell(step(sq, 0, 1));
            }
        }
    }
    aims
}

#[cfg(test)]
mod tests {
    use dt_rules::Move;

    use super::*;
    use crate::learn::opening;

    /// Bản viết thẳng theo luật đi quân, để đối chiếu với [`reach`].
    fn plain_reach<const FREE: bool>(board: &Board, mut cells: u128, all: u128, side: i8) -> Reach {
        let mut by = Reach::default();
        let palace = |sq: u8| {
            sq != NONE && matches!(sq % 9, 3..=5) && if side > 0 { sq >= 63 } else { sq < 27 }
        };
        while cells != 0 {
            let sq = cells.trailing_zeros() as usize;
            cells &= cells - 1;
            let kind = board[sq].unsigned_abs();
            let into = &mut by[if kind == Piece::Soldier as u8 {
                0
            } else if kind == Piece::Advisor as u8 || kind == Piece::Elephant as u8 {
                1
            } else if kind == Piece::Chariot as u8 {
                3
            } else if kind == Piece::General as u8 {
                4
            } else {
                2
            }];
            let mut add = |sq: u8| {
                if sq != NONE {
                    *into |= 1 << sq;
                }
            };
            if kind == Piece::Chariot as u8 || kind == Piece::Cannon as u8 {
                let jump = usize::from(kind == Piece::Cannon as u8);
                for d in 0..4 {
                    *into |= spans(all, sq, d)[jump];
                }
            } else if kind == Piece::Horse as u8 {
                for [leg, a, b] in JUMPS[sq] {
                    if leg != NONE && board[usize::from(leg)] == 0 {
                        add(a);
                        add(b);
                    }
                }
            } else if kind == Piece::Soldier as u8 {
                add(cell(step(sq, -i32::from(side), 0)));
                if if side > 0 { sq < 45 } else { sq >= 45 } {
                    add(cell(step(sq, 0, -1)));
                    add(cell(step(sq, 0, 1)));
                }
            } else if kind == Piece::General as u8 {
                for [next, ..] in RAYS[sq] {
                    if palace(next) {
                        add(next);
                    }
                }
            } else if kind == Piece::Advisor as u8 {
                for [next, ..] in DIAGONALS[sq] {
                    if FREE || palace(next) {
                        add(next);
                    }
                }
            } else {
                for [eye, _, _, next] in DIAGONALS[sq] {
                    let home = FREE || if side > 0 { next >= 45 } else { next < 45 };
                    if next != NONE && home && board[usize::from(eye)] == 0 {
                        add(next);
                    }
                }
            }
        }
        by
    }

    #[test]
    fn stored_steps_match_the_plain_rules() {
        let mut below = crate::learn::random(91);
        for _ in 0..4_000 {
            // Bàn bất kỳ, mỗi quân ở ô nó có thể đứng.
            let mut board = [0i8; 90];
            for _ in 0..4 + below(28) {
                let side = if below(2) == 0 { 1 } else { -1 };
                let sq = below(90);
                let home = if side > 0 { sq >= 45 } else { sq < 45 };
                let kind = 1 + below(7) as i8;
                let at_home = match kind {
                    1 | 2 => in_palace(sq as u8) && home,
                    3 => home,
                    _ => true,
                };
                if at_home {
                    board[sq] = kind * side;
                }
            }
            let side_of = |side: i8| {
                let own = (0..90).filter(|&sq| board[sq] * side > 0);
                own.fold(0u128, |set, sq| set | 1 << sq)
            };
            let all = side_of(1) | side_of(-1);
            for side in [1, -1] {
                let own = side_of(side);
                assert_eq!(
                    reach::<false>(&board, own, all, side),
                    plain_reach::<false>(&board, own, all, side)
                );
                assert_eq!(
                    reach::<true>(&board, own, all, side),
                    plain_reach::<true>(&board, own, all, side)
                );
            }
        }
    }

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
    fn maps_agree_with_looking_at_one_square() {
        let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
        let mut aimed = 0;
        for seed in 0..200 {
            let terms = dt_rules::Terms::new(dt_rules::Ruleset::CasualV1, dt_rules::Pace::Standard);
            let pos = opening(seed, 8 + (seed % 60) as usize, terms);
            let (board, us) = (pos.board(), pos.turn().sign());
            let [ours, theirs] = [pos.turn(), pos.turn().opposite()].map(|c| pos.cells_of(c));
            let by = reach::<false>(board, theirs, ours | theirs, -us);
            let held = by.iter().fold(0, |all, one| all | one);
            for sq in (0..90).filter(|&sq| board[sq] * us > 0) {
                let seen = cheapest(board, sq, -us);
                assert_eq!(held >> sq & 1 == 1, seen.is_some(), "{sq} {}", pos.fen());
            }
            let aims = aims(board, theirs, ours | theirs, held, us);
            for mv in pos.legal_moves() {
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                let kind = usize::from(board[from].unsigned_abs());
                // Xe, Pháo rời chỗ có thể mở hay đóng đường, nên chỉ so Mã.
                if board[to] != 0 || kind != Piece::Horse as usize {
                    continue;
                }
                if aims[kind][0] >> to & 1 == 1 {
                    let mut after = *board;
                    (after[to], after[from]) = (after[from], 0);
                    let all = (ours & !(1 << from) | 1 << to) | theirs;
                    let hits = reach::<false>(&after, 1 << to, all, us)[2] & theirs;
                    let most = (0..90)
                        .filter(|sq| hits >> sq & 1 == 1)
                        .map(|sq| value(board[sq]))
                        .max();
                    assert!(most >= Some(GAINS[1]), "{mv} {}", pos.fen());
                    aimed += 1;
                }
            }
        }
        assert!(aimed > 20, "{aimed}");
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
