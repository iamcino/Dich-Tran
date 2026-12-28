//! Mạng đánh giá nhỏ, cập nhật dần theo từng nước.
//!
//! Mạng chỉ học phần **chênh** so với điểm trong `eval.rs`. Mạng toàn số 0 vì vậy đúng bằng
//! engine gốc, và mạng hỏng hay bị gỡ thì engine gốc vẫn chạy như cũ.
//!
//! Đầu vào là quân nào đứng ở ô nào, nhìn từ mỗi bên. Tính bằng số nguyên nên cùng tệp cho cùng
//! điểm trên mọi máy.

use std::fmt;

use dt_rules::{Color, Position};

use crate::puzzle::sha256_hex;

/// Số nút ẩn của mỗi góc nhìn.
pub const HIDDEN: usize = 512;
/// Mỗi giai đoạn của ván, tính theo số quân còn lại, có lớp ra riêng.
pub const STAGES: usize = 8;
/// 14 loại quân (7 của mình, 7 của địch) trên 90 ô.
pub const INPUTS: usize = 14 * 90;
/// Đầu ra của nút ẩn nằm trong 0 đến `QA`, ứng với 0 đến 1.
pub(crate) const QA: i32 = 255;
/// Hệ số nguyên của trọng số lớp ra.
pub(crate) const QB: i32 = 64;
/// Một đơn vị đầu ra ứng với chừng này điểm.
pub(crate) const SCALE: i32 = 400;
/// Mạng không được lệch quá mức này so với điểm gốc.
const MOST: i32 = 2_000;
/// Trọng số lớp ra lớn nhất, để tích trung gian vừa số 16 bit và tổng vừa số 32 bit.
pub(crate) const OUTPUT_MOST: i16 = 127;

const MAGIC: &[u8; 8] = b"DTNET\0\0\x02";
const WEIGHTS: usize = INPUTS * HIDDEN + HIDDEN + STAGES * 2 * HIDDEN;
const FILE_BYTES: usize = MAGIC.len() + WEIGHTS * 2 + STAGES * 4;

/// Trọng số của một mạng. Không đổi sau khi tạo.
#[derive(Clone, PartialEq, Eq)]
pub struct Net {
    /// `INPUTS` hàng, mỗi hàng `HIDDEN` số.
    pub(crate) input: Vec<i16>,
    pub(crate) bias: [i16; HIDDEN],
    /// `STAGES` hàng. Nửa đầu mỗi hàng cho góc nhìn của bên đến lượt, nửa sau cho bên kia.
    pub(crate) output: Vec<i16>,
    pub(crate) output_bias: [i32; STAGES],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadNet(&'static str);

impl fmt::Display for BadNet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for BadNet {}

impl fmt::Debug for Net {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Net").field("id", &self.id()).finish()
    }
}

impl Net {
    /// Mạng cho điểm đúng bằng engine gốc.
    pub fn zero() -> Self {
        Self {
            input: vec![0; INPUTS * HIDDEN],
            bias: [0; HIDDEN],
            output: vec![0; STAGES * 2 * HIDDEN],
            output_bias: [0; STAGES],
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(FILE_BYTES);
        bytes.extend(MAGIC);
        let weights = self.input.iter().chain(&self.bias).chain(&self.output);
        bytes.extend(weights.flat_map(|w| w.to_le_bytes()));
        bytes.extend(self.output_bias.iter().flat_map(|b| b.to_le_bytes()));
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BadNet> {
        let body = bytes
            .strip_prefix(MAGIC)
            .ok_or(BadNet("không phải tệp mạng của Dịch Trận"))?;
        if bytes.len() != FILE_BYTES {
            return Err(BadNet("tệp mạng thiếu hoặc thừa dữ liệu"));
        }
        let (weights, last) = body.split_at(WEIGHTS * 2);
        let mut weights = weights
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]));
        let input: Vec<i16> = weights.by_ref().take(INPUTS * HIDDEN).collect();
        // Tổng nhiều nhất 32 quân cộng độ lệch phải vừa số 16 bit, nếu không điểm sẽ sai lặng lẽ.
        let bias: Vec<i16> = weights.by_ref().take(HIDDEN).collect();
        let most = i32::from(i16::MAX) / 33;
        if input
            .iter()
            .chain(&bias)
            .any(|&w| i32::from(w).abs() > most)
        {
            return Err(BadNet("trọng số quá lớn"));
        }
        let output: Vec<i16> = weights.collect();
        if output
            .iter()
            .any(|w| !(-OUTPUT_MOST..=OUTPUT_MOST).contains(w))
        {
            return Err(BadNet("trọng số quá lớn"));
        }
        let mut output_bias = [0; STAGES];
        for (bias, bytes) in output_bias.iter_mut().zip(last.chunks_exact(4)) {
            *bias = i32::from_le_bytes(bytes.try_into().expect("đúng bốn byte"));
        }
        Ok(Self {
            input,
            bias: bias.try_into().expect("đã lấy đủ số"),
            output,
            output_bias,
        })
    }

    /// Tên theo nội dung, nên hai mạng khác nhau không bao giờ trùng tên.
    pub fn id(&self) -> String {
        format!("net-{}", &sha256_hex(&self.to_bytes())[..16])
    }

    fn row(&self, feature: usize) -> &[i16; HIDDEN] {
        let row = &self.input[feature * HIDDEN..][..HIDDEN];
        row.try_into().expect("đúng một hàng")
    }

    /// Phần chênh, nhìn từ bên đến lượt.
    pub(crate) fn correction(&self, sums: &Sums, turn: Color) -> i32 {
        let us = usize::from(turn == Color::Black);
        let stage = stage(sums.count);
        let (mine, yours) = self.output[stage * 2 * HIDDEN..][..2 * HIDDEN].split_at(HIDDEN);
        let total = dot(&sums.sides[us], mine) + dot(&sums.sides[1 - us], yours);
        let total = total / i64::from(QA) + i64::from(self.output_bias[stage]);
        (total * i64::from(SCALE) / i64::from(QA * QB)).clamp(-i64::from(MOST), i64::from(MOST))
            as i32
    }

    /// Điểm tĩnh của thế, tính lại từ đầu, nhìn từ bên đến lượt.
    pub fn evaluate(&self, pos: &Position) -> i32 {
        crate::evaluate(pos) + self.correction(&Sums::new(self, pos.board()), pos.turn())
    }
}

/// Đầu ra của nút ẩn là bình phương của phần nằm trong 0 đến `QA`.
///
/// Trọng số lớn nhất mà tệp mạng được phép có đủ làm tràn số 32 bit khi cộng cả 512 nút, nên cộng
/// từng 256 nút, phần này luôn vừa.
fn dot(sums: &[i16; HIDDEN], weights: &[i16]) -> i64 {
    const PART: usize = 256;
    const _: () = assert!(PART as i64 * (QA * QA * OUTPUT_MOST as i32) as i64 <= i32::MAX as i64);
    let part = |(sums, weights): (&[i16], &[i16])| -> i64 {
        let each = sums.iter().zip(weights).map(|(&sum, &weight)| {
            let on = sum.clamp(0, QA as i16);
            i32::from(on * weight) * i32::from(on)
        });
        i64::from(each.sum::<i32>())
    };
    sums.chunks(PART).zip(weights.chunks(PART)).map(part).sum()
}

/// Giai đoạn của ván khi trên bàn còn `count` quân.
pub(crate) fn stage(count: u8) -> usize {
    (usize::from(count.max(1) - 1) / 4).min(STAGES - 1)
}

/// Đầu vào ứng với mã quân `cell` ở `sq`, theo góc nhìn Đỏ rồi góc nhìn Đen.
pub(crate) fn features(cell: i8, sq: usize) -> [usize; 2] {
    let kind = usize::from(cell.unsigned_abs()) - 1;
    let flipped = (9 - sq / 9) * 9 + sq % 9;
    let red = usize::from(cell < 0) * 7 + kind;
    let black = usize::from(cell > 0) * 7 + kind;
    [red * 90 + sq, black * 90 + flipped]
}

/// Tổng của lớp ẩn trước khi cắt, theo góc nhìn Đỏ rồi góc nhìn Đen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Sums {
    sides: [[i16; HIDDEN]; 2],
    /// Số quân trên bàn.
    count: u8,
}

impl Sums {
    pub fn new(net: &Net, board: &[i8; 90]) -> Self {
        let mut sums = Self {
            sides: [net.bias; 2],
            count: 0,
        };
        for (sq, &cell) in board.iter().enumerate() {
            if cell != 0 {
                sums.change(net, cell, sq, true);
            }
        }
        sums
    }

    /// Quân `moved` đi từ `from` tới `to`, bắt `captured` nếu khác 0.
    pub fn play(&mut self, net: &Net, moved: i8, from: usize, to: usize, captured: i8) {
        if captured != 0 {
            self.change(net, captured, to, false);
        }
        let (old, new) = (features(moved, from), features(moved, to));
        for (side, sums) in self.sides.iter_mut().enumerate() {
            let (old, new) = (net.row(old[side]), net.row(new[side]));
            for ((sum, old), new) in sums.iter_mut().zip(old).zip(new) {
                *sum += new - old;
            }
        }
    }

    fn change(&mut self, net: &Net, cell: i8, sq: usize, add: bool) {
        self.count = if add { self.count + 1 } else { self.count - 1 };
        for (sums, feature) in self.sides.iter_mut().zip(features(cell, sq)) {
            let row = net.row(feature);
            if add {
                sums.iter_mut().zip(row).for_each(|(s, w)| *s += w);
            } else {
                sums.iter_mut().zip(row).for_each(|(s, w)| *s -= w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use dt_rules::Position;

    use super::*;
    use crate::learn::random;

    /// Mạng trọng số bất kỳ, để mọi ô và mọi loại quân đều có tác dụng.
    fn noisy() -> Net {
        let mut below = random(3);
        let mut any = |most: usize| below(2 * most + 1) as i16 - most as i16;
        let mut net = Net::zero();
        net.input.iter_mut().for_each(|w| *w = any(60));
        net.output.iter_mut().for_each(|w| *w = any(60));
        net
    }

    #[test]
    fn the_largest_weights_a_file_may_hold_do_not_overflow() {
        for (weight, expected) in [(OUTPUT_MOST, 2_000), (-OUTPUT_MOST, -2_000)] {
            let mut net = Net::zero();
            net.bias.fill(QA as i16);
            net.output.fill(weight);
            let net = Net::from_bytes(&net.to_bytes()).expect("tệp này được nhận");
            let pos = Position::initial();
            assert_eq!(net.evaluate(&pos) - crate::evaluate(&pos), expected);
        }
    }

    #[test]
    fn changing_one_move_at_a_time_matches_a_full_count() {
        let net = noisy();
        let mut below = random(8);
        for _ in 0..20 {
            let mut pos = Position::initial();
            let mut sums = Sums::new(&net, pos.board());
            for _ in 0..80 {
                let moves = pos.legal_moves();
                if moves.is_empty() {
                    break;
                }
                let mv = moves[below(moves.len())];
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                sums.play(&net, pos.board()[from], from, to, pos.board()[to]);
                pos.make(mv);
                assert_eq!(sums, Sums::new(&net, pos.board()));
            }
        }
    }
}
