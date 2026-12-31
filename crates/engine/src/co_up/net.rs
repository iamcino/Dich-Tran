//! Mạng đánh giá của cờ úp: học phần chênh so với điểm giá quân ở `eval.rs`, như mạng của cờ thường.
//!
//! Đầu vào là quân nào đứng ở ô nào, kể cả quân úp và quân vừa lật mà chưa xét là quân gì, cộng với
//! số quân từng loại còn chưa rõ của mỗi bên. Mạng chỉ nhận [`View`], nên không biết gì hơn cái ghế
//! đang ngồi.

use std::sync::{Arc, LazyLock};

use dt_rules::{Color, Move};

use super::view::{BLUR, View};
use crate::{
    net::{OUTPUT_MOST, QA, QB, SCALE, STAGES, output, stage},
    puzzle::sha256_hex,
};

/// Số nút ẩn của mỗi góc nhìn.
pub const HIDDEN: usize = 256;
const KINDS: usize = BLUR as usize;
const CELLS: usize = 2 * KINDS * 90;
/// Số quân mỗi loại lúc đầu, theo thứ tự Sĩ, Tượng, Mã, Xe, Pháo, Tốt, cộng dồn.
const POOL: [usize; 7] = [0, 2, 4, 6, 8, 10, 15];
pub const INPUTS: usize = CELLS + 2 * POOL[6];
/// Số đầu vào bật cùng lúc nhiều nhất: 32 quân và 30 quân chưa rõ.
pub const MOST_ON: usize = 62;
/// Để tổng luôn vừa số 16 bit.
pub const INPUT_MOST: i16 = i16::MAX / (MOST_ON as i16 + 1);
/// Mạng không được lệch quá mức này so với điểm gốc.
const MOST: i64 = 2_000;
const MAGIC: &[u8; 8] = b"DTCOUP\0\x01";

type Half = [i16; HIDDEN];

/// Trọng số của một mạng cờ úp. Không đổi sau khi tạo.
#[derive(Clone, PartialEq, Eq)]
pub struct Net {
    /// `INPUTS` hàng, mỗi hàng `HIDDEN` số.
    pub input: Vec<i16>,
    pub bias: Vec<i16>,
    /// `STAGES` hàng. Nửa đầu mỗi hàng cho góc nhìn của bên đến lượt, nửa sau cho bên kia.
    pub output: Vec<i16>,
    pub output_bias: Vec<i32>,
}

/// Mạng đi kèm ứng dụng.
pub fn bundled() -> Arc<Net> {
    static NET: LazyLock<Arc<Net>> = LazyLock::new(|| {
        let net = Net::from_bytes(include_bytes!("../../models/co-up.net"));
        Arc::new(net.expect("tệp đi kèm đã được kiểm thử"))
    });
    NET.clone()
}

/// Đầu vào của `cell` ở `sq`, theo góc nhìn Đỏ rồi góc nhìn Đen.
fn features(cell: i8, sq: usize) -> [usize; 2] {
    let kind = usize::from(cell.unsigned_abs()) - 1;
    let flipped = (9 - sq / 9) * 9 + sq % 9;
    let red = usize::from(cell < 0) * KINDS + kind;
    let black = usize::from(cell > 0) * KINDS + kind;
    [red * 90 + sq, black * 90 + flipped]
}

/// Đầu vào "bên `side` còn ít nhất `count` quân loại `kind` chưa rõ".
fn pool(side: usize, kind: usize, count: u8) -> [usize; 2] {
    let at = CELLS + POOL[kind] + usize::from(count) - 1;
    [at + side * POOL[6], at + (1 - side) * POOL[6]]
}

/// Mọi đầu vào đang bật, theo góc nhìn Đỏ rồi góc nhìn Đen.
pub fn on(board: &[i8; 90], unseen: &[[u8; 6]; 2], mut emit: impl FnMut([usize; 2])) {
    for (sq, &cell) in board.iter().enumerate() {
        if cell != 0 {
            emit(features(cell, sq));
        }
    }
    for (side, kinds) in unseen.iter().enumerate() {
        for (kind, &count) in kinds.iter().enumerate() {
            (1..=count).for_each(|count| emit(pool(side, kind, count)));
        }
    }
}

impl Net {
    pub fn zero() -> Self {
        Self {
            input: vec![0; INPUTS * HIDDEN],
            bias: vec![0; HIDDEN],
            output: vec![0; STAGES * 2 * HIDDEN],
            output_bias: vec![0; STAGES],
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let weights = self.input.iter().chain(&self.bias).chain(&self.output);
        let last = self.output_bias.iter().flat_map(|b| b.to_le_bytes());
        let body = weights.flat_map(|w| w.to_le_bytes()).chain(last);
        MAGIC.iter().copied().chain(body).collect()
    }

    /// `None` khi tệp không phải mạng cờ úp, thiếu dữ liệu hay có trọng số làm tràn số.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let body = bytes.strip_prefix(MAGIC)?;
        let sizes = [INPUTS * HIDDEN, HIDDEN, STAGES * 2 * HIDDEN];
        if body.len() != sizes.iter().sum::<usize>() * 2 + STAGES * 4 {
            return None;
        }
        let mut rest = body;
        let mut part = |size: usize, most: i16| -> Option<Vec<i16>> {
            let (now, after) = rest.split_at(size * 2);
            rest = after;
            let part = now
                .chunks_exact(2)
                .map(|b| i16::from_le_bytes([b[0], b[1]]));
            let part: Vec<i16> = part.collect();
            part.iter()
                .all(|w| (-most..=most).contains(w))
                .then_some(part)
        };
        Some(Self {
            input: part(sizes[0], INPUT_MOST)?,
            bias: part(sizes[1], INPUT_MOST)?,
            output: part(sizes[2], OUTPUT_MOST)?,
            output_bias: rest
                .as_chunks()
                .0
                .iter()
                .map(|&b| i32::from_le_bytes(b))
                .collect(),
        })
    }

    /// Tên theo nội dung.
    pub fn id(&self) -> String {
        format!("co-up-{}", &sha256_hex(&self.to_bytes())[..16])
    }

    fn shift(&self, sums: &mut [Half; 2], rows: [usize; 2], add: bool) {
        for (sums, row) in sums.iter_mut().zip(rows) {
            let row = &self.input[row * HIDDEN..][..HIDDEN];
            if add {
                sums.iter_mut().zip(row).for_each(|(s, w)| *s += w);
            } else {
                sums.iter_mut().zip(row).for_each(|(s, w)| *s -= w);
            }
        }
    }
}

/// Một thế như mạng thấy, để lưu làm bài học.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub board: [i8; 90],
    pub black: bool,
    pub unseen: [[u8; 6]; 2],
    /// Điểm giá quân, phần mà mạng cộng thêm vào, nhìn từ bên đến lượt.
    pub plain: i16,
}

impl View {
    pub fn seen(&self) -> Seen {
        Seen {
            board: self.board,
            black: self.turn == Color::Black,
            unseen: self.unseen,
            plain: self.evaluate() as i16,
        }
    }

    /// Thế sau nước lật `mv` khi chưa ai biết lật ra quân gì. Điểm của nó là trung bình các khả
    /// năng. `None` khi nước này không lật quân, hay khi có Tướng đang bị chiếu.
    pub fn seen_after_flip(&self, mv: Move) -> Option<Seen> {
        if !self.flips(mv) {
            return None;
        }
        let mut view = self.clone();
        view.make(mv, BLUR * self.turn.sign());
        (!view.exposed() && !view.in_check()).then(|| view.seen())
    }
}

#[derive(Clone)]
struct Slot {
    /// Khóa của thế đã tính, không kể bên đến lượt.
    key: Option<u64>,
    sums: [Half; 2],
    count: u8,
}

/// Lớp ẩn của các thế trên đường đang tìm, chỉ tính khi cần tới.
pub struct Eye {
    slots: Vec<Slot>,
    first: usize,
}

impl Eye {
    /// Bắt đầu tìm từ `view`.
    pub fn new(view: &View) -> Self {
        Self {
            slots: Vec::new(),
            first: view.past.len(),
        }
    }

    /// Phần chênh của thế, nhìn từ bên đến lượt.
    pub fn correction(&mut self, net: &Net, view: &View) -> i32 {
        let ply = view.past.len() - self.first;
        while self.slots.len() <= ply {
            self.slots.push(Slot {
                key: None,
                sums: [[0; HIDDEN]; 2],
                count: 0,
            });
        }
        let key = |ply: usize| Some(view.still_key(self.first + ply));
        let known = (0..=ply).rev().find(|&i| self.slots[i].key == key(i));
        let now = key(ply);
        match known {
            Some(known) if known == ply => {}
            Some(known) => {
                let (before, after) = self.slots.split_at_mut(ply);
                let slot = &mut after[0];
                slot.sums = before[known].sums;
                slot.count = before[known].count;
                for i in known..ply {
                    slot.follow(net, view, self.first + i);
                }
                slot.key = now;
            }
            None => {
                let slot = &mut self.slots[ply];
                for sums in &mut slot.sums {
                    sums.copy_from_slice(&net.bias);
                }
                on(&view.board, &view.unseen, |rows| {
                    net.shift(&mut slot.sums, rows, true);
                });
                slot.count = view.board.iter().filter(|&&cell| cell != 0).count() as u8;
                slot.key = now;
            }
        }
        debug_assert!({
            let mut sums = [[0; HIDDEN]; 2];
            sums.iter_mut()
                .for_each(|sums| sums.copy_from_slice(&net.bias));
            on(&view.board, &view.unseen, |rows| {
                net.shift(&mut sums, rows, true)
            });
            sums == self.slots[ply].sums
        });
        self.slots[ply].read(net, view.turn)
    }
}

impl Slot {
    /// Thêm nước thứ `i` của `view`.
    fn follow(&mut self, net: &Net, view: &View, i: usize) {
        let past = &view.past[i];
        let (from, to) = (usize::from(past.mv.from()), usize::from(past.mv.to()));
        net.shift(&mut self.sums, features(past.moved, from), false);
        net.shift(&mut self.sums, features(past.now, to), true);
        if past.captured != 0 {
            net.shift(&mut self.sums, features(past.captured, to), false);
            self.count -= 1;
        }
        let after = view.past.get(i + 1).map_or(&view.unseen, |p| &p.unseen);
        if past.unseen != *after {
            for (side, (before, after)) in past.unseen.iter().zip(after).enumerate() {
                for (kind, (&before, &after)) in before.iter().zip(after).enumerate() {
                    for count in after + 1..=before {
                        net.shift(&mut self.sums, pool(side, kind, count), false);
                    }
                }
            }
        }
    }

    fn read(&self, net: &Net, turn: Color) -> i32 {
        let us = turn as usize;
        let stage = stage(self.count);
        let (mine, yours) = net.output[stage * 2 * HIDDEN..][..2 * HIDDEN].split_at(HIDDEN);
        let total = output(&self.sums[us], mine) + output(&self.sums[1 - us], yours);
        let total = total / i64::from(QA) + i64::from(net.output_bias[stage]);
        (total * i64::from(SCALE) / i64::from(QA * QB)).clamp(-MOST, MOST) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CancelToken, Limits, co_up::arena, learn::random};

    /// Mạng trọng số bất kỳ, để mọi đầu vào đều có tác dụng.
    pub(crate) fn noisy() -> Net {
        let mut below = random(5);
        let mut net = Net::zero();
        let weights = net.input.iter_mut().chain(&mut net.bias);
        for w in weights.chain(&mut net.output) {
            *w = below(121) as i16 - 60;
        }
        net
    }

    #[test]
    fn following_moves_gives_the_same_score_as_starting_over() {
        let net = Net::from_bytes(&noisy().to_bytes()).expect("tệp này được nhận");
        assert!(net == noisy());
        for seed in 0..20 {
            let mut below = random(seed);
            let start = View::initial();
            let mut eye = Eye::new(&start);
            arena::play(seed, 0, |_, view| {
                // Hai ghế không biết như nhau, nên mỗi ghế một mắt; ở đây chỉ theo ghế Đỏ.
                if view.turn() == Color::Red {
                    let fresh = Eye::new(view).correction(&net, view);
                    assert_eq!(eye.correction(&net, view), fresh);
                }
                let moves = view.legal_moves();
                Some(moves[below(moves.len())])
            });
        }
    }

    #[test]
    fn the_bundled_network_is_the_one_its_manifest_names() {
        let manifest: serde_json::Value =
            serde_json::from_str(include_str!("../../models/co-up.json")).unwrap();
        assert_eq!(manifest["id"], bundled().id());
    }

    #[test]
    fn searching_with_a_network_and_a_helper_keeps_its_sums_right() {
        let limits = Limits {
            nodes: 3_000,
            threads: 2,
            ..Limits::default()
        };
        let mut searcher = crate::co_up::Searcher::new(1 << 20);
        searcher.net = Some(Arc::new(noisy()));
        let end = arena::play(7, 4, |_, view| {
            let best = searcher.search(view, limits, &CancelToken::default(), |_| {});
            best.map(|best| best.mv)
        });
        assert!(end.plies > 4);
    }
}
