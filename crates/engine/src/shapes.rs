//! Ván của mình cho biết mỗi nhóm quân thật ra thắng được bao nhiêu so với điểm mà nó hứa.
//!
//! Có những thế điểm cao mà không thắng nổi, như một Mã một Tốt gặp đủ Sĩ Tượng, và có những thế
//! điểm vừa phải mà hay thắng. Bảng này ghi cho từng nhóm quân một hệ số, học bằng cách đi ngược từ
//! kết quả của ván về các thế đã qua. Điểm tĩnh nhân với hệ số đó, nên ngay ở trung cuộc cách tìm đã
//! biết đổi quân nào thì tới tàn cuộc thắng được, đổi quân nào thì chỉ còn hòa.

use std::{collections::BTreeMap, sync::OnceLock};

use dt_rules::Board;

const MAGIC: &[u8; 8] = b"DTSHAPE1";
/// Hệ số bằng chừng này là giữ nguyên điểm.
pub const EVEN: i32 = 64;
/// Hệ số lớn nhất.
const MOST: f64 = 1.5;

/// Quân của hai bên, mỗi bên 12 bit, Đỏ ở phần cao: Mã, Xe, Pháo, Tốt đã qua sông (ba là từ ba trở
/// lên), Sĩ, Tượng, mỗi loại hai bit.
pub fn shape(board: &Board) -> u32 {
    let mut counts = [[0u32; 8]; 2];
    for (sq, &cell) in board.iter().enumerate() {
        let red = cell > 0;
        // Đỏ ngồi ở các hàng cuối, nên Tốt Đỏ qua sông là ở năm hàng đầu.
        if cell != 0 && (cell.abs() != 7 || (sq < 45) == red) {
            counts[usize::from(!red)][usize::from(cell.unsigned_abs())] += 1;
        }
    }
    let side = |counts: &[u32; 8]| {
        let kinds = [4, 5, 6, 7, 2, 3];
        kinds
            .iter()
            .fold(0, |all, &kind| all << 2 | counts[kind].min(3))
    };
    side(&counts[0]) << 12 | side(&counts[1])
}

/// Hai bên đổi chỗ cho nhau thì vẫn là một nhóm.
fn plain(shape: u32) -> u32 {
    shape.min(shape >> 12 | (shape & 0xfff) << 12)
}

/// Bảng băm mở, mỗi ô là khóa 24 bit rồi hệ số 8 bit. 0 là ô trống.
#[derive(Default)]
pub struct Shapes {
    spots: Vec<u32>,
}

impl Shapes {
    pub fn bundled() -> &'static Self {
        static SHAPES: OnceLock<Shapes> = OnceLock::new();
        SHAPES.get_or_init(|| {
            Shapes::from_bytes(include_bytes!("../models/shapes.bin")).unwrap_or_default()
        })
    }

    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let (rows, rest) = bytes.strip_prefix(MAGIC)?.as_chunks::<4>();
        if !rest.is_empty() {
            return None;
        }
        let mut spots = vec![0u32; (rows.len() * 2 + 1).next_power_of_two()];
        let mask = spots.len() - 1;
        for row in rows {
            let row = u32::from_le_bytes(*row);
            let mut at = place(row >> 8) & mask;
            while spots[at] != 0 {
                at = (at + 1) & mask;
            }
            spots[at] = row;
        }
        Some(Self { spots })
    }

    /// Hệ số của nhóm quân này, [`EVEN`] khi chưa gặp đủ.
    pub fn factor(&self, shape: u32) -> i32 {
        let shape = plain(shape);
        let Some(mask) = self.spots.len().checked_sub(1) else {
            return EVEN;
        };
        let mut at = place(shape) & mask;
        while self.spots[at] != 0 {
            if self.spots[at] >> 8 == shape {
                return (self.spots[at] & 0xff) as i32;
            }
            at = (at + 1) & mask;
        }
        EVEN
    }
}

fn place(shape: u32) -> usize {
    (shape.wrapping_mul(0x9e37_79b1) >> 8) as usize
}

/// Gom các thế đã đánh để dựng bảng.
#[derive(Default)]
pub struct Lessons {
    groups: BTreeMap<u32, (f64, f64)>,
}

impl Lessons {
    /// Ở thế có nhóm quân này, `promised` là phần thắng mà điểm hứa, `got` là kết quả thật, đều
    /// nhìn từ cùng một bên, từ 0 tới 1.
    pub fn add(&mut self, shape: u32, promised: f64, got: f64) {
        let (x, y) = (promised - 0.5, got - 0.5);
        let sums = self.groups.entry(plain(shape)).or_default();
        sums.0 += x * y;
        sums.1 += x * x;
    }

    /// Nhóm ít ván thì hệ số bị kéo về [`EVEN`]; `prior` là sức kéo. Nhóm gần như không đổi thì bỏ
    /// ra ngoài cho gọn.
    pub fn to_bytes(&self, prior: f64) -> Vec<u8> {
        let mut bytes = MAGIC.to_vec();
        for (&shape, &(xy, xx)) in &self.groups {
            let factor = ((xy + prior) / (xx + prior)).clamp(0.0, MOST) * f64::from(EVEN);
            let factor = (factor.round() as u32).max(1);
            if factor.abs_diff(EVEN as u32) > 1 {
                bytes.extend((shape << 8 | factor).to_le_bytes());
            }
        }
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dt_rules::Position;

    #[test]
    fn a_group_is_the_same_from_both_sides() {
        let read = |fen: &str| shape(Position::from_fen(fen).unwrap().board());
        let red = read("3k5/9/9/4P4/9/9/9/9/4A4/3AK2N1 w - - 0 1");
        let black = read("1n2ka3/4a4/9/9/9/9/4p4/9/9/5K3 b - - 0 1");
        assert_ne!(red, black);
        assert_eq!(plain(red), plain(black));
        // Tốt chưa qua sông thì khác Tốt đã qua sông.
        assert_ne!(read("3k5/9/9/9/9/9/4P4/9/4A4/3AK2N1 w - - 0 1"), red);

        let mut lessons = Lessons::default();
        (0..1_000).for_each(|_| lessons.add(red, 0.9, 0.5));
        let shapes = Shapes::from_bytes(&lessons.to_bytes(2.0)).unwrap();
        assert!(shapes.factor(black) < 4);
        assert_eq!(shapes.factor(0), EVEN);
    }
}
