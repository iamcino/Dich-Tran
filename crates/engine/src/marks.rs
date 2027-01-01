//! Đầu vào thêm của mạng: quân nào đang bị dọa, đang treo hay đang trơ trọi.
//!
//! Mạng chỉ thấy quân đứng ở đâu thì phải tự đoán ai đang ngó ai, mà một lớp ẩn thì khó đoán đúng.
//! Ở đây điều đó được tính sẵn từ bàn cờ rồi đưa thẳng vào mạng.

use dt_rules::Board;

use crate::{
    attack::{Reach, reach},
    net::{INPUTS, Net, features, gather},
};

/// Số tình trạng có đầu vào riêng. Bị ngó thì theo bậc của quân rẻ nhất đang ngó, rồi có quân giữ hay
/// không. Cuối cùng là không ai ngó cũng không ai giữ. Quân yên ổn thì không có đầu vào nào.
const STATES: usize = 11;
/// Mỗi quân ở mỗi ô có [`STATES`] đầu vào.
pub(crate) const MARKS: usize = INPUTS * STATES;
/// Chỉ chừng này nút ẩn đầu tiên của mỗi góc nhìn nhận các đầu vào thêm, để tính cho nhanh.
pub(crate) const SPAN: usize = 256;

/// Các ô có quân ở từng tình trạng, xem [`STATES`]. `sides` là các ô có quân của Đỏ rồi của Đen, `by`
/// là các ô mỗi bên bắt được, xem [`watch`].
pub(crate) fn states(sides: [u128; 2], by: &[Reach; 2]) -> [u128; STATES] {
    let mut states = [0; STATES];
    for side in 0..2 {
        let held = by[side].iter().fold(0, |a, b| a | b);
        let mut left = sides[side];
        for (grade, set) in by[1 - side].iter().enumerate() {
            let seen = left & set;
            left &= !set;
            states[grade * 2] |= seen & !held;
            states[grade * 2 + 1] |= seen & held;
        }
        states[STATES - 1] |= left & !held;
    }
    states
}

/// Các ô Đỏ rồi Đen bắt được.
pub(crate) fn watch(board: &Board, sides: [u128; 2]) -> [Reach; 2] {
    let all = sides[0] | sides[1];
    [1, -1].map(|side| reach::<false>(board, sides[usize::from(side < 0)], all, side))
}

/// Các ô có quân của Đỏ rồi của Đen.
pub(crate) fn sides(board: &Board) -> [u128; 2] {
    let mut sides = [0; 2];
    for (sq, &cell) in board.iter().enumerate() {
        if cell != 0 {
            sides[usize::from(cell < 0)] |= 1 << sq;
        }
    }
    sides
}

/// Các ô mà hai bàn có quân khác nhau.
fn differs(one: &Board, two: &Board) -> u128 {
    let mut set = 0;
    let mut at = 0;
    while at < 90 {
        // Tám ô một lúc, đoạn cuối chồng lên đoạn trước.
        let first = at.min(82);
        let part = |board: &Board| {
            let part: [i8; 8] = board[first..first + 8].try_into().expect("tám ô");
            u64::from_le_bytes(part.map(|cell| cell as u8))
        };
        let mut diff = part(one) ^ part(two);
        while diff != 0 {
            let byte = diff.trailing_zeros() as usize / 8;
            set |= 1 << (first + byte);
            diff &= !(255 << (byte * 8));
        }
        at += 8;
    }
    set
}

pub(crate) fn bits(mut set: u128) -> impl Iterator<Item = usize> {
    std::iter::from_fn(move || {
        let sq = set.trailing_zeros() as usize;
        (set != 0).then(|| {
            set &= set - 1;
            sq
        })
    })
}

/// Đầu vào thêm của quân `cell` ở `sq` với tình trạng `state`, theo góc nhìn Đỏ rồi góc nhìn Đen.
pub(crate) fn inputs(cell: i8, sq: usize, state: usize) -> [usize; 2] {
    features(cell, sq).map(|feature| feature * STATES + state)
}

/// Phần các đầu vào thêm góp vào lớp ẩn, của thế vừa chấm gần nhất. Thế sau thường chỉ khác vài
/// quân nên chỉ sửa chỗ khác.
pub(crate) struct Marks {
    cells: Board,
    states: [u128; STATES],
    pub(crate) sides: [[i16; SPAN]; 2],
}

impl Marks {
    pub fn new() -> Self {
        Self {
            cells: [0; 90],
            states: [0; STATES],
            sides: [[0; SPAN]; 2],
        }
    }

    /// Thành thế `board`, có quân của Đỏ rồi của Đen ở các ô `sides`.
    pub fn follow(&mut self, net: &Net, board: &Board, sides: [u128; 2], by: &[Reach; 2]) {
        // Nhiều nhất 32 quân bớt đi và 32 quân thêm vào.
        let blank = net.mark(0);
        let (mut more, mut less) = ([[blank; 32]; 2], [[blank; 32]; 2]);
        let (mut added, mut gone) = (0, 0);
        let states = states(sides, by);
        let other = differs(&self.cells, board);
        for (state, (now, old)) in states.iter().zip(&mut self.states).enumerate() {
            let old = std::mem::replace(old, *now);
            for sq in bits((old ^ now) | (old & now & other)) {
                if old >> sq & 1 == 1 {
                    let rows = inputs(self.cells[sq], sq, state).map(|i| net.mark(i));
                    (less[0][gone], less[1][gone]) = (rows[0], rows[1]);
                    gone += 1;
                }
                if now >> sq & 1 == 1 {
                    let rows = inputs(board[sq], sq, state).map(|i| net.mark(i));
                    (more[0][added], more[1][added]) = (rows[0], rows[1]);
                    added += 1;
                }
            }
        }
        self.cells = *board;
        for (side, sums) in self.sides.iter_mut().enumerate() {
            gather(sums, &more[side][..added], &less[side][..gone]);
        }
    }
}

#[cfg(test)]
mod tests {
    use dt_rules::Position;

    use super::*;
    use crate::learn::random;

    #[test]
    fn states_agree_with_the_moves() {
        let mut below = random(21);
        let mut seen = [0; STATES + 1];
        for _ in 0..60 {
            let mut pos = Position::initial();
            for _ in 0..100 {
                let moves = pos.legal_moves();
                if moves.is_empty() {
                    break;
                }
                pos.make(moves[below(moves.len())]);
                let board = *pos.board();
                let sides = sides(&board);
                let sets = states(sides, &watch(&board, sides));
                // 0 là ô trống hay quân yên ổn.
                let states: [usize; 90] = std::array::from_fn(|sq| {
                    (0..STATES)
                        .find(|&s| sets[s] >> sq & 1 == 1)
                        .map_or(0, |s| s + 1)
                });
                // Nước bắt hợp lệ của bên đến lượt thì quân bị bắt phải đang bị ngó.
                for mv in pos.legal_moves() {
                    let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                    if board[to] == 0 {
                        continue;
                    }
                    let grade = [0, 4, 1, 1, 2, 3, 2, 0][usize::from(board[from].unsigned_abs())];
                    assert!((1..=2 * grade + 2).contains(&states[to]), "{to}");
                }
                for (sq, &cell) in board.iter().enumerate() {
                    assert!(cell != 0 || states[sq] == 0);
                    seen[states[sq]] += usize::from(cell != 0);
                }
            }
        }
        assert!(seen.iter().all(|&n| n > 10), "{seen:?}");
    }

    #[test]
    fn following_moves_matches_a_fresh_count() {
        let mut below = random(22);
        let mut net = Net::zero();
        net.marks = (0..MARKS * SPAN).map(|_| below(121) as i16 - 60).collect();
        let mut marks = Marks::new();
        for _ in 0..10 {
            let mut pos = Position::initial();
            for _ in 0..80 {
                let moves = pos.legal_moves();
                if moves.is_empty() {
                    break;
                }
                pos.make(moves[below(moves.len())]);
                let sides = sides(pos.board());
                let by = watch(pos.board(), sides);
                marks.follow(&net, pos.board(), sides, &by);
                let mut fresh = Marks::new();
                fresh.follow(&net, pos.board(), sides, &by);
                assert!(marks.sides == fresh.sides);
            }
        }
    }
}
