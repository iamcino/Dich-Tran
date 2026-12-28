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
    #[allow(unsafe_code)]
    pub(crate) fn correction(&self, sums: &Sums, turn: Color) -> i32 {
        let us = usize::from(turn == Color::Black);
        let stage = stage(sums.count);
        let (mine, yours) = self.output[stage * 2 * HIDDEN..][..2 * HIDDEN].split_at(HIDDEN);
        let total = {
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            {
                if std::arch::is_x86_feature_detected!("avx2") {
                    // SAFETY: CPU hỗ trợ AVX2; `mine` và `yours` đều có đúng `HIDDEN` phần tử.
                    unsafe { dot_pair_avx2(&sums.sides[us], mine, &sums.sides[1 - us], yours) }
                } else {
                    dot_scalar(&sums.sides[us], mine) + dot_scalar(&sums.sides[1 - us], yours)
                }
            }
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            {
                dot_pair_wasm128(&sums.sides[us], mine, &sums.sides[1 - us], yours)
            }
            #[cfg(not(any(
                target_arch = "x86",
                target_arch = "x86_64",
                all(target_arch = "wasm32", target_feature = "simd128")
            )))]
            {
                dot_scalar(&sums.sides[us], mine) + dot_scalar(&sums.sides[1 - us], yours)
            }
        };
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
/// Trọng số lớn nhất mà tệp mạng được phép có đủ làm tràn số 32 bit khi cộng cả 512 nút ở nhánh
/// vô hướng, nên cộng từng 256 nút.
fn dot_scalar(sums: &[i16; HIDDEN], weights: &[i16]) -> i64 {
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

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2")]
unsafe fn dot_pair_avx2(
    s_us: &[i16; HIDDEN],
    w_us: &[i16],
    s_them: &[i16; HIDDEN],
    w_them: &[i16],
) -> i64 {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    assert!(w_us.len() >= HIDDEN && w_them.len() >= HIDDEN);
    let zero = _mm256_setzero_si256();
    let qa = _mm256_set1_epi16(QA as i16);
    let mut acc_us = _mm256_setzero_si256();
    let mut acc_them = _mm256_setzero_si256();
    let mut i = 0;
    while i < HIDDEN {
        // SAFETY: `i + 16 <= HIDDEN` vì `HIDDEN == 512` là bội của 16.
        unsafe {
            let su = _mm256_loadu_si256(s_us.as_ptr().add(i).cast());
            let wu = _mm256_loadu_si256(w_us.as_ptr().add(i).cast());
            let vu = _mm256_min_epi16(_mm256_max_epi16(su, zero), qa);
            acc_us = _mm256_add_epi32(acc_us, _mm256_madd_epi16(_mm256_mullo_epi16(vu, wu), vu));

            let st = _mm256_loadu_si256(s_them.as_ptr().add(i).cast());
            let wt = _mm256_loadu_si256(w_them.as_ptr().add(i).cast());
            let vt = _mm256_min_epi16(_mm256_max_epi16(st, zero), qa);
            acc_them =
                _mm256_add_epi32(acc_them, _mm256_madd_epi16(_mm256_mullo_epi16(vt, wt), vt));
        }
        i += 16;
    }
    let acc = _mm256_add_epi32(acc_us, acc_them);
    let mut lanes = [0i32; 8];
    // SAFETY: `lanes` đủ 8 phần tử `i32` (32 byte).
    unsafe { _mm256_storeu_si256(lanes.as_mut_ptr().cast(), acc) };
    lanes.iter().map(|&x| i64::from(x)).sum()
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2")]
unsafe fn copy_move_both_avx2(
    dst: &mut [[i16; HIDDEN]; 2],
    src: &[[i16; HIDDEN]; 2],
    old0: &[i16; HIDDEN],
    new0: &[i16; HIDDEN],
    old1: &[i16; HIDDEN],
    new1: &[i16; HIDDEN],
) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    let [d0, d1] = dst;
    for (d, s, o, n) in [(d0, &src[0], old0, new0), (d1, &src[1], old1, new1)] {
        let mut i = 0;
        while i < HIDDEN {
            // SAFETY: `i + 16 <= HIDDEN` vì `HIDDEN == 512` là bội của 16.
            unsafe {
                let sv = _mm256_loadu_si256(s.as_ptr().add(i).cast());
                let ov = _mm256_loadu_si256(o.as_ptr().add(i).cast());
                let nv = _mm256_loadu_si256(n.as_ptr().add(i).cast());
                let r = _mm256_sub_epi16(_mm256_add_epi16(sv, nv), ov);
                _mm256_storeu_si256(d.as_mut_ptr().add(i).cast(), r);
            }
            i += 16;
        }
    }
}

#[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
#[allow(unsafe_code)]
#[target_feature(enable = "avx2")]
#[allow(clippy::too_many_arguments)]
unsafe fn copy_capture_both_avx2(
    dst: &mut [[i16; HIDDEN]; 2],
    src: &[[i16; HIDDEN]; 2],
    old0: &[i16; HIDDEN],
    new0: &[i16; HIDDEN],
    cap0: &[i16; HIDDEN],
    old1: &[i16; HIDDEN],
    new1: &[i16; HIDDEN],
    cap1: &[i16; HIDDEN],
) {
    #[cfg(target_arch = "x86")]
    use std::arch::x86::*;
    #[cfg(target_arch = "x86_64")]
    use std::arch::x86_64::*;

    let [d0, d1] = dst;
    for (d, s, o, n, c) in [
        (d0, &src[0], old0, new0, cap0),
        (d1, &src[1], old1, new1, cap1),
    ] {
        let mut i = 0;
        while i < HIDDEN {
            // SAFETY: `i + 16 <= HIDDEN` vì `HIDDEN == 512` là bội của 16.
            unsafe {
                let sv = _mm256_loadu_si256(s.as_ptr().add(i).cast());
                let ov = _mm256_loadu_si256(o.as_ptr().add(i).cast());
                let nv = _mm256_loadu_si256(n.as_ptr().add(i).cast());
                let cv = _mm256_loadu_si256(c.as_ptr().add(i).cast());
                let r = _mm256_sub_epi16(_mm256_sub_epi16(_mm256_add_epi16(sv, nv), ov), cv);
                _mm256_storeu_si256(d.as_mut_ptr().add(i).cast(), r);
            }
            i += 16;
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
#[allow(unsafe_code)]
fn dot_pair_wasm128(
    s_us: &[i16; HIDDEN],
    w_us: &[i16],
    s_them: &[i16; HIDDEN],
    w_them: &[i16],
) -> i64 {
    use core::arch::wasm32::*;

    assert!(w_us.len() >= HIDDEN && w_them.len() >= HIDDEN);
    let zero = i16x8_splat(0);
    let qa = i16x8_splat(QA as i16);
    let mut acc_us = i32x4_splat(0);
    let mut acc_them = i32x4_splat(0);
    let mut i = 0;
    while i < HIDDEN {
        // SAFETY: `i + 8 <= HIDDEN` vì `HIDDEN == 512` là bội của 8.
        unsafe {
            let su = v128_load(s_us.as_ptr().add(i).cast());
            let wu = v128_load(w_us.as_ptr().add(i).cast());
            let vu = i16x8_min(i16x8_max(su, zero), qa);
            acc_us = i32x4_add(acc_us, i32x4_dot_i16x8(i16x8_mul(vu, wu), vu));

            let st = v128_load(s_them.as_ptr().add(i).cast());
            let wt = v128_load(w_them.as_ptr().add(i).cast());
            let vt = i16x8_min(i16x8_max(st, zero), qa);
            acc_them = i32x4_add(acc_them, i32x4_dot_i16x8(i16x8_mul(vt, wt), vt));
        }
        i += 8;
    }
    let acc = i32x4_add(acc_us, acc_them);
    i64::from(i32x4_extract_lane::<0>(acc))
        + i64::from(i32x4_extract_lane::<1>(acc))
        + i64::from(i32x4_extract_lane::<2>(acc))
        + i64::from(i32x4_extract_lane::<3>(acc))
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
#[allow(unsafe_code)]
fn copy_move_both_wasm128(
    dst: &mut [[i16; HIDDEN]; 2],
    src: &[[i16; HIDDEN]; 2],
    old0: &[i16; HIDDEN],
    new0: &[i16; HIDDEN],
    old1: &[i16; HIDDEN],
    new1: &[i16; HIDDEN],
) {
    use core::arch::wasm32::*;

    let [d0, d1] = dst;
    for (d, s, o, n) in [(d0, &src[0], old0, new0), (d1, &src[1], old1, new1)] {
        let mut i = 0;
        while i < HIDDEN {
            // SAFETY: `i + 8 <= HIDDEN` vì `HIDDEN == 512` là bội của 8.
            unsafe {
                let sv = v128_load(s.as_ptr().add(i).cast());
                let ov = v128_load(o.as_ptr().add(i).cast());
                let nv = v128_load(n.as_ptr().add(i).cast());
                let r = i16x8_sub(i16x8_add(sv, nv), ov);
                v128_store(d.as_mut_ptr().add(i).cast(), r);
            }
            i += 8;
        }
    }
}

#[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
#[allow(unsafe_code)]
#[allow(clippy::too_many_arguments)]
fn copy_capture_both_wasm128(
    dst: &mut [[i16; HIDDEN]; 2],
    src: &[[i16; HIDDEN]; 2],
    old0: &[i16; HIDDEN],
    new0: &[i16; HIDDEN],
    cap0: &[i16; HIDDEN],
    old1: &[i16; HIDDEN],
    new1: &[i16; HIDDEN],
    cap1: &[i16; HIDDEN],
) {
    use core::arch::wasm32::*;

    let [d0, d1] = dst;
    for (d, s, o, n, c) in [
        (d0, &src[0], old0, new0, cap0),
        (d1, &src[1], old1, new1, cap1),
    ] {
        let mut i = 0;
        while i < HIDDEN {
            // SAFETY: `i + 8 <= HIDDEN` vì `HIDDEN == 512` là bội của 8.
            unsafe {
                let sv = v128_load(s.as_ptr().add(i).cast());
                let ov = v128_load(o.as_ptr().add(i).cast());
                let nv = v128_load(n.as_ptr().add(i).cast());
                let cv = v128_load(c.as_ptr().add(i).cast());
                let r = i16x8_sub(i16x8_sub(i16x8_add(sv, nv), ov), cv);
                v128_store(d.as_mut_ptr().add(i).cast(), r);
            }
            i += 8;
        }
    }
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
    pub fn empty() -> Self {
        Self {
            sides: [[0; HIDDEN]; 2],
            count: 0,
        }
    }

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

    /// Chép từ `prev` và áp dụng nước đi trong một lượt quét SIMD duy nhất.
    #[allow(unsafe_code)]
    pub fn copy_and_play(
        &mut self,
        prev: &Self,
        net: &Net,
        moved: i8,
        from: usize,
        to: usize,
        captured: i8,
    ) {
        if moved == 0 {
            self.sides = prev.sides;
            self.count = prev.count;
            return;
        }
        let (old, new) = (features(moved, from), features(moved, to));
        if captured != 0 {
            self.count = prev.count - 1;
            let cap = features(captured, to);
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            if std::arch::is_x86_feature_detected!("avx2") {
                // SAFETY: CPU hỗ trợ AVX2; mọi hàng có đúng `HIDDEN` phần tử.
                unsafe {
                    copy_capture_both_avx2(
                        &mut self.sides,
                        &prev.sides,
                        net.row(old[0]),
                        net.row(new[0]),
                        net.row(cap[0]),
                        net.row(old[1]),
                        net.row(new[1]),
                        net.row(cap[1]),
                    );
                }
                return;
            }
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            {
                copy_capture_both_wasm128(
                    &mut self.sides,
                    &prev.sides,
                    net.row(old[0]),
                    net.row(new[0]),
                    net.row(cap[0]),
                    net.row(old[1]),
                    net.row(new[1]),
                    net.row(cap[1]),
                );
                return;
            }
            for side in 0..2 {
                let (o, n, c) = (net.row(old[side]), net.row(new[side]), net.row(cap[side]));
                for i in 0..HIDDEN {
                    self.sides[side][i] = prev.sides[side][i] + n[i] - o[i] - c[i];
                }
            }
        } else {
            self.count = prev.count;
            #[cfg(any(target_arch = "x86", target_arch = "x86_64"))]
            if std::arch::is_x86_feature_detected!("avx2") {
                // SAFETY: CPU hỗ trợ AVX2; mọi hàng có đúng `HIDDEN` phần tử.
                unsafe {
                    copy_move_both_avx2(
                        &mut self.sides,
                        &prev.sides,
                        net.row(old[0]),
                        net.row(new[0]),
                        net.row(old[1]),
                        net.row(new[1]),
                    );
                }
                return;
            }
            #[cfg(all(target_arch = "wasm32", target_feature = "simd128"))]
            {
                copy_move_both_wasm128(
                    &mut self.sides,
                    &prev.sides,
                    net.row(old[0]),
                    net.row(new[0]),
                    net.row(old[1]),
                    net.row(new[1]),
                );
                return;
            }
            for side in 0..2 {
                let (o, n) = (net.row(old[side]), net.row(new[side]));
                for i in 0..HIDDEN {
                    self.sides[side][i] = prev.sides[side][i] + n[i] - o[i];
                }
            }
        }
    }

    /// Quân `moved` đi từ `from` tới `to`, bắt `captured` nếu khác 0.
    #[cfg(test)]
    pub fn play(&mut self, net: &Net, moved: i8, from: usize, to: usize, captured: i8) {
        let prev = self.clone();
        self.copy_and_play(&prev, net, moved, from, to, captured);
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
