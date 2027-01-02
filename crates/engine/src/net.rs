//! Mạng đánh giá nhỏ, cập nhật dần theo từng nước.
//!
//! Mạng chỉ học phần **chênh** so với điểm trong `eval.rs`. Mạng toàn số 0 vì vậy đúng bằng
//! engine gốc, và mạng hỏng hay bị gỡ thì engine gốc vẫn chạy như cũ.
//!
//! Đầu vào là quân nào đứng ở ô nào, nhìn từ mỗi bên. Tính bằng số nguyên nên cùng tệp cho cùng
//! điểm trên mọi máy.

use std::fmt;

use dt_rules::{Color, Position};

use crate::{
    marks::{MARKS, Marks, SPAN, watch},
    puzzle::sha256_hex,
};

/// Số nút ẩn của mỗi góc nhìn.
pub const HIDDEN: usize = 1024;
/// Mỗi giai đoạn của ván, tính theo số quân còn lại, có lớp ra riêng.
pub const STAGES: usize = 8;
/// 14 loại quân (7 của mình, 7 của địch) trên 90 ô.
pub const INPUTS: usize = 14 * 90;
/// Mỗi góc nhìn có bộ trọng số riêng theo chỗ đứng của Tướng nhà, xem [`group`].
pub const GROUPS: usize = 4;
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

/// Tệp chỉ có một bộ trọng số, dùng chung cho mọi chỗ đứng của Tướng.
const ONE: &[u8; 8] = b"DTNET\0\0\x02";
/// Tệp có đủ [`GROUPS`] bộ.
const MANY: &[u8; 8] = b"DTNET\0\0\x03";
/// Như [`MANY`], thêm các hàng của `marks` ở cuối.
const MARKED: &[u8; 8] = b"DTNET\0\0\x04";

const fn file_bytes(groups: usize) -> usize {
    let weights = groups * INPUTS * HIDDEN + HIDDEN + STAGES * 2 * HIDDEN;
    ONE.len() + weights * 2 + STAGES * 4
}

/// Tệp của mạng hẹp bằng một nửa, đổi thành tệp rộng cho đúng điểm cũ: nửa thêm vào nối ra bằng 0.
/// Nhờ vậy vẫn đấu và học tiếp được từ các mạng trước.
fn widen(bytes: &[u8]) -> Option<Vec<u8>> {
    // Số byte của nửa hàng, mỗi số hai byte.
    const HALF: usize = HIDDEN;
    let groups = if bytes.starts_with(MANY) { GROUPS } else { 1 };
    let rows = (groups * INPUTS + 1 + STAGES * 2) * HALF;
    if bytes.len() != ONE.len() + rows + STAGES * 4 {
        return None;
    }
    let (magic, body) = bytes.split_at(ONE.len());
    let (body, last) = body.split_at(rows);
    let rows = body
        .chunks_exact(HALF)
        .flat_map(|row| row.iter().copied().chain([0; HALF]));
    Some(
        magic
            .iter()
            .copied()
            .chain(rows)
            .chain(last.iter().copied())
            .collect(),
    )
}

/// Trọng số của một mạng. Không đổi sau khi tạo.
#[derive(Clone, PartialEq, Eq)]
pub struct Net {
    /// `GROUPS * INPUTS` hàng, mỗi hàng `HIDDEN` số.
    pub(crate) input: Vec<i16>,
    pub(crate) bias: [i16; HIDDEN],
    /// `STAGES` hàng. Nửa đầu mỗi hàng cho góc nhìn của bên đến lượt, nửa sau cho bên kia.
    pub(crate) output: Vec<i16>,
    pub(crate) output_bias: [i32; STAGES],
    /// `MARKS` hàng cho các đầu vào của `marks.rs`, hoặc rỗng khi mạng không dùng chúng.
    pub(crate) marks: Vec<i8>,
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
            input: vec![0; GROUPS * INPUTS * HIDDEN],
            bias: [0; HIDDEN],
            output: vec![0; STAGES * 2 * HIDDEN],
            output_bias: [0; STAGES],
            marks: Vec::new(),
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        // Các bộ giống nhau thì chỉ ghi một, nên mạng cũ giữ nguyên tệp và tên.
        let (first, rest) = self.input.split_at(INPUTS * HIDDEN);
        let same = rest.chunks_exact(INPUTS * HIDDEN).all(|part| part == first);
        let (magic, input) = if !self.marks.is_empty() {
            (MARKED, &self.input[..])
        } else if same {
            (ONE, first)
        } else {
            (MANY, &self.input[..])
        };
        let mut bytes = Vec::with_capacity(file_bytes(GROUPS));
        bytes.extend(magic);
        let weights = input.iter().chain(&self.bias).chain(&self.output);
        bytes.extend(weights.flat_map(|w| w.to_le_bytes()));
        bytes.extend(self.output_bias.iter().flat_map(|b| b.to_le_bytes()));
        bytes.extend(self.marks.iter().map(|&w| w as u8));
        bytes
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, BadNet> {
        if let Some(body) = bytes.strip_prefix(MARKED) {
            if bytes.len() != file_bytes(GROUPS) + MARKS * SPAN {
                return Err(BadNet("tệp mạng thiếu hoặc thừa dữ liệu"));
            }
            let (plain, marks) = body.split_at(file_bytes(GROUPS) - MANY.len());
            let mut net = Self::from_bytes(&[MANY, plain].concat())?;
            // Số 8 bit nên cộng đủ 32 quân vẫn vừa số 16 bit.
            net.marks = marks.iter().map(|&w| w as i8).collect();
            return Ok(net);
        }
        let (groups, body) = match (bytes.strip_prefix(ONE), bytes.strip_prefix(MANY)) {
            (Some(body), _) => (1, body),
            (_, Some(body)) => (GROUPS, body),
            _ => return Err(BadNet("không phải tệp mạng của Dịch Trận")),
        };
        if let Some(bytes) = widen(bytes) {
            return Self::from_bytes(&bytes);
        }
        if bytes.len() != file_bytes(groups) {
            return Err(BadNet("tệp mạng thiếu hoặc thừa dữ liệu"));
        }
        let (weights, last) = body.split_at(body.len() - STAGES * 4);
        let mut weights = weights
            .chunks_exact(2)
            .map(|pair| i16::from_le_bytes([pair[0], pair[1]]));
        let input: Vec<i16> = weights.by_ref().take(groups * INPUTS * HIDDEN).collect();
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
            input: input.repeat(GROUPS / groups),
            bias: bias.try_into().expect("đã lấy đủ số"),
            output,
            output_bias,
            marks: Vec::new(),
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

    /// Hàng của đầu vào `index` trong [`Net::marks`].
    pub(crate) fn mark(&self, index: usize) -> &[i8; SPAN] {
        let row = &self.marks[index * SPAN..][..SPAN];
        row.try_into().expect("đúng một hàng")
    }

    /// Phần chênh, nhìn từ bên đến lượt. `marks` phải có khi mạng có các hàng ấy.
    pub(crate) fn correction(&self, sums: &Sums, marks: Option<&Marks>, turn: Color) -> i32 {
        let total = self.total(sums, turn) + marks.map_or(0, |m| self.added(sums, m, turn));
        self.scaled(sums, total)
    }

    /// Trọng số đầu ra của góc nhìn bên đến lượt rồi bên kia, và góc nhìn nào là của bên đến lượt.
    fn weights(&self, sums: &Sums, turn: Color) -> ([&[i16]; 2], usize) {
        let weights = &self.output[stage(sums.count) * 2 * HIDDEN..][..2 * HIDDEN];
        let (mine, yours) = weights.split_at(HIDDEN);
        ([mine, yours], usize::from(turn == Color::Black))
    }

    /// Tổng của lớp ra khi chưa có các đầu vào của `marks.rs`.
    pub(crate) fn total(&self, sums: &Sums, turn: Color) -> i64 {
        let ([mine, yours], us) = self.weights(sums, turn);
        output(&sums.sides[us], mine) + output(&sums.sides[1 - us], yours)
    }

    /// Phần mà `marks` thêm vào [`Self::total`]. Chỉ [`SPAN`] nút đầu của mỗi góc nhìn có đổi.
    pub(crate) fn added(&self, sums: &Sums, marks: &Marks, turn: Color) -> i64 {
        let ([mine, yours], us) = self.weights(sums, turn);
        let part = |side: usize, weights: &[i16]| {
            let first = sums.sides[side].first_chunk().expect("phần đầu");
            output::<SPAN>(&join(first, &marks.sides[side]), &weights[..SPAN])
                - output::<SPAN>(first, &weights[..SPAN])
        };
        part(us, mine) + part(1 - us, yours)
    }

    /// Đổi tổng của lớp ra thành điểm.
    pub(crate) fn scaled(&self, sums: &Sums, total: i64) -> i32 {
        let total = total / i64::from(QA) + i64::from(self.output_bias[stage(sums.count)]);
        (total * i64::from(SCALE) / i64::from(QA * QB)).clamp(-i64::from(MOST), i64::from(MOST))
            as i32
    }

    /// Điểm tĩnh của thế, tính lại từ đầu, nhìn từ bên đến lượt.
    pub fn evaluate(&self, pos: &Position) -> i32 {
        let marks = (!self.marks.is_empty()).then(|| {
            let mut marks = Marks::new();
            let sides = [Color::Red, Color::Black].map(|c| pos.cells_of(c));
            marks.follow(self, pos.board(), sides, &watch(pos.board(), sides));
            marks
        });
        let sums = Sums::new(self, pos.board());
        crate::evaluate(pos) + self.correction(&sums, marks.as_ref(), pos.turn())
    }
}

/// Đầu ra của nút ẩn là bình phương của phần nằm trong 0 đến `QA`.
///
/// Trọng số lớn nhất mà tệp mạng được phép có đủ làm tràn số 32 bit khi cộng cả hàng, nên cộng
/// từng 256 nút, phần này luôn vừa.
fn dot<const N: usize>(sums: &[i16; N], weights: &[i16]) -> i64 {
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

/// Như [`dot`], bằng lệnh AVX2 khi máy có. Hai đường luôn ra cùng một số.
#[allow(unsafe_code)]
pub(crate) fn output<const N: usize>(sums: &[i16; N], weights: &[i16]) -> i64 {
    let weights: &[i16; N] = weights.try_into().expect("đúng một hàng");
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: vừa kiểm tra máy có AVX2.
        return unsafe { wide::dot(sums, weights) };
    }
    dot(sums, weights)
}

/// Chép `last` sang `sums` rồi cộng các hàng trọng số của nước đi, làm một lượt.
#[inline(always)]
fn blend(
    sums: &mut [i16; HIDDEN],
    last: &[i16; HIDDEN],
    [new, old]: [&[i16; HIDDEN]; 2],
    taken: Option<&[i16; HIDDEN]>,
) {
    match taken {
        None => {
            for i in 0..HIDDEN {
                sums[i] = last[i] + (new[i] - old[i]);
            }
        }
        Some(taken) => {
            for i in 0..HIDDEN {
                sums[i] = last[i] - taken[i] + (new[i] - old[i]);
            }
        }
    }
}

/// Bản dùng lệnh AVX2 của hai vòng lặp nóng nhất. Chỗ duy nhất trong engine, cùng lệnh nạp trước
/// của bảng chuyển vị, dùng `unsafe`.
#[cfg(target_arch = "x86_64")]
#[allow(unsafe_code)]
mod wide {
    use std::arch::x86_64::{
        __m256i, _mm_loadu_si128, _mm256_add_epi16, _mm256_add_epi32, _mm256_cvtepi8_epi16,
        _mm256_loadu_si256, _mm256_madd_epi16, _mm256_max_epi16, _mm256_min_epi16,
        _mm256_mullo_epi16, _mm256_set1_epi16, _mm256_setzero_si256, _mm256_storeu_si256,
        _mm256_sub_epi16,
    };

    use super::{HIDDEN, OUTPUT_MOST, QA, SPAN};

    /// Mỗi làn 32 bit cộng `HIDDEN / 8` tích, trọng số lớn nhất tệp cho phép cũng không tràn.
    const _: () = assert!(
        (HIDDEN / 8) as i64 * (QA * QA * OUTPUT_MOST as i32) as i64 <= i32::MAX as i64
            && QA * OUTPUT_MOST as i32 <= i16::MAX as i32
    );

    #[target_feature(enable = "avx2")]
    pub fn dot<const N: usize>(sums: &[i16; N], weights: &[i16; N]) -> i64 {
        const { assert!(N <= HIDDEN) };
        let (zero, most) = (_mm256_setzero_si256(), _mm256_set1_epi16(QA as i16));
        let mut total = zero;
        let (sums, weights) = (sums.as_chunks::<16>().0, weights.as_chunks::<16>().0);
        for (sums, weights) in sums.iter().zip(weights) {
            let on = _mm256_min_epi16(_mm256_max_epi16(load(sums), zero), most);
            let part = _mm256_madd_epi16(_mm256_mullo_epi16(on, load(weights)), on);
            total = _mm256_add_epi32(total, part);
        }
        let mut lanes = [0i32; 8];
        // SAFETY: `lanes` rộng đúng 32 byte, và lệnh này không cần căn lề.
        unsafe { _mm256_storeu_si256(lanes.as_mut_ptr().cast(), total) };
        lanes.iter().map(|&lane| i64::from(lane)).sum()
    }

    #[target_feature(enable = "avx2")]
    fn load(part: &[i16; 16]) -> __m256i {
        // SAFETY: `part` rộng đúng 32 byte, và lệnh này không cần căn lề.
        unsafe { _mm256_loadu_si256(part.as_ptr().cast()) }
    }

    /// Cùng mã với [`super::blend`], để trình biên dịch tự ghép thành lệnh AVX2.
    #[target_feature(enable = "avx2")]
    pub fn blend(
        sums: &mut [i16; HIDDEN],
        last: &[i16; HIDDEN],
        rows: [&[i16; HIDDEN]; 2],
        taken: Option<&[i16; HIDDEN]>,
    ) {
        super::blend(sums, last, rows, taken);
    }

    /// Cùng mã với [`super::join_rows`].
    #[target_feature(enable = "avx2")]
    pub fn join(one: &[i16; SPAN], two: &[i16; SPAN]) -> [i16; SPAN] {
        super::join_rows(one, two)
    }

    /// Cùng kết quả với [`super::gather_rows`]. Viết tay vì trình biên dịch cứ chép qua chép lại bộ nhớ.
    #[target_feature(enable = "avx2")]
    pub fn gather(sums: &mut [i16; SPAN], more: &[&[i8; SPAN]], less: &[&[i8; SPAN]]) {
        const PARTS: usize = 4;
        let blocks = sums.as_chunks_mut::<16>().0.as_chunks_mut::<PARTS>().0;
        for (at, block) in blocks.iter_mut().enumerate() {
            let mut parts = [_mm256_setzero_si256(); PARTS];
            for (part, sums) in parts.iter_mut().zip(&*block) {
                *part = load(sums);
            }
            let wide = |row: &[i8; SPAN], part: usize| {
                let bytes = &row.as_chunks::<16>().0[at * PARTS + part];
                // SAFETY: `bytes` rộng đúng 16 byte, và lệnh này không cần căn lề.
                _mm256_cvtepi8_epi16(unsafe { _mm_loadu_si128(bytes.as_ptr().cast()) })
            };
            for row in more {
                for (i, part) in parts.iter_mut().enumerate() {
                    *part = _mm256_add_epi16(*part, wide(row, i));
                }
            }
            for row in less {
                for (i, part) in parts.iter_mut().enumerate() {
                    *part = _mm256_sub_epi16(*part, wide(row, i));
                }
            }
            for (part, sums) in parts.iter().zip(block) {
                // SAFETY: `sums` rộng đúng 32 byte, và lệnh này không cần căn lề.
                unsafe { _mm256_storeu_si256(sums.as_mut_ptr().cast(), *part) };
            }
        }
    }

    /// Cùng mã với [`super::add_rows`].
    #[target_feature(enable = "avx2")]
    pub fn shift(
        sums: &mut [i16; HIDDEN],
        more: Option<&[i16; HIDDEN]>,
        less: Option<&[i16; HIDDEN]>,
    ) {
        super::add_rows(sums, more, less);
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

/// Bộ trọng số khi Tướng nhà đứng ở `sq`, nhìn từ chính bên đó: giữa hàng cuối, lệch một bên ở hàng
/// cuối, giữa hàng hai, hoặc chỗ khác.
fn group(sq: usize) -> usize {
    match (sq / 9, sq % 9) {
        (9, 4) => 0,
        (9, _) => 1,
        (8, 4) => 2,
        _ => 3,
    }
}

/// Bộ trọng số của góc nhìn Đỏ rồi góc nhìn Đen.
pub(crate) fn groups(board: &[i8; 90]) -> [usize; 2] {
    let at = |king: i8| board.iter().position(|&cell| cell == king).unwrap_or(85);
    let black = at(-1);
    [group(at(1)), group((9 - black / 9) * 9 + black % 9)]
}

/// Tướng `moved` đi như thế này thì đổi bộ trọng số, nên phải tính lại từ đầu.
pub(crate) fn regroups(moved: i8, from: usize, to: usize) -> bool {
    let seen = |sq: usize| {
        if moved > 0 {
            sq
        } else {
            (9 - sq / 9) * 9 + sq % 9
        }
    };
    moved.abs() == 1 && group(seen(from)) != group(seen(to))
}

/// Tổng của lớp ẩn ở thế gần nhất đã gặp với mỗi góc nhìn và mỗi bộ trọng số. Tướng đổi chỗ thì chỉ
/// phải sửa các quân khác với thế đó, thay vì cộng lại cả bàn.
pub(crate) struct Seen(Vec<([i8; 90], [i16; HIDDEN])>);

impl Seen {
    pub fn new(net: &Net) -> Self {
        Self(vec![([0; 90], net.bias); 2 * GROUPS])
    }

    fn sums(&mut self, net: &Net, board: &[i8; 90], side: usize, group: usize) -> &[i16; HIDDEN] {
        let (last, sums) = &mut self.0[side * GROUPS + group];
        for (sq, (old, &new)) in last.iter_mut().zip(board).enumerate() {
            if *old == new {
                continue;
            }
            let row = |cell: i8| net.row(group * INPUTS + features(cell, sq)[side]);
            shift(
                sums,
                (new != 0).then(|| row(new)),
                (*old != 0).then(|| row(*old)),
            );
            *old = new;
        }
        sums
    }
}

/// Cộng hai phần của lớp ẩn, chạm biên của số 16 bit thì dừng ở biên.
#[allow(unsafe_code)]
fn join(one: &[i16; SPAN], two: &[i16; SPAN]) -> [i16; SPAN] {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: vừa kiểm tra máy có AVX2.
        return unsafe { wide::join(one, two) };
    }
    join_rows(one, two)
}

#[inline(always)]
fn join_rows(one: &[i16; SPAN], two: &[i16; SPAN]) -> [i16; SPAN] {
    let mut sums = *one;
    for (sum, more) in sums.iter_mut().zip(two) {
        *sum = sum.saturating_add(*more);
    }
    sums
}

/// Cộng mọi hàng trong `more` và bớt mọi hàng trong `less`, mỗi đoạn của `sums` chỉ đọc ghi một lần.
#[allow(unsafe_code)]
pub(crate) fn gather(sums: &mut [i16; SPAN], more: &[&[i8; SPAN]], less: &[&[i8; SPAN]]) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: vừa kiểm tra máy có AVX2.
        return unsafe { wide::gather(sums, more, less) };
    }
    gather_rows(sums, more, less);
}

#[inline(always)]
fn gather_rows(sums: &mut [i16; SPAN], more: &[&[i8; SPAN]], less: &[&[i8; SPAN]]) {
    const PART: usize = 128;
    for (at, sums) in sums.as_chunks_mut::<PART>().0.iter_mut().enumerate() {
        let mut part = *sums;
        for row in more {
            let row = &row.as_chunks::<PART>().0[at];
            part.iter_mut()
                .zip(row)
                .for_each(|(s, w)| *s = s.wrapping_add(i16::from(*w)));
        }
        for row in less {
            let row = &row.as_chunks::<PART>().0[at];
            part.iter_mut()
                .zip(row)
                .for_each(|(s, w)| *s = s.wrapping_sub(i16::from(*w)));
        }
        *sums = part;
    }
}

/// Cộng một hàng trọng số và bớt một hàng khác.
#[allow(unsafe_code)]
fn shift(sums: &mut [i16; HIDDEN], more: Option<&[i16; HIDDEN]>, less: Option<&[i16; HIDDEN]>) {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") {
        // SAFETY: vừa kiểm tra máy có AVX2.
        return unsafe { wide::shift(sums, more, less) };
    }
    add_rows(sums, more, less);
}

#[inline(always)]
fn add_rows(sums: &mut [i16; HIDDEN], more: Option<&[i16; HIDDEN]>, less: Option<&[i16; HIDDEN]>) {
    if let Some(row) = more {
        sums.iter_mut().zip(row).for_each(|(s, w)| *s += w);
    }
    if let Some(row) = less {
        sums.iter_mut().zip(row).for_each(|(s, w)| *s -= w);
    }
}

/// Tổng của lớp ẩn trước khi cắt, theo góc nhìn Đỏ rồi góc nhìn Đen.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Sums {
    sides: [[i16; HIDDEN]; 2],
    /// Bộ trọng số của từng góc nhìn.
    groups: [usize; 2],
    /// Số quân trên bàn.
    count: u8,
}

impl Sums {
    pub fn new(net: &Net, board: &[i8; 90]) -> Self {
        let mut sums = Self {
            sides: [net.bias; 2],
            groups: groups(board),
            count: 0,
        };
        for (sq, &cell) in board.iter().enumerate() {
            if cell != 0 {
                sums.change(net, cell, sq, true);
            }
        }
        sums
    }

    /// Tính lại góc nhìn của bên vừa đổi bộ trọng số. Góc nhìn kia không đổi theo Tướng này.
    pub fn regroup(&mut self, net: &Net, board: &[i8; 90], black: bool, seen: &mut Seen) {
        let side = usize::from(black);
        let group = groups(board)[side];
        self.groups[side] = group;
        self.sides[side] = *seen.sums(net, board, side, group);
    }

    /// Thành thế sau khi quân `moved` đi từ `from` tới `to` ở thế `last`, bắt `captured` nếu khác
    /// 0. `moved` là 0 khi nhường lượt.
    #[allow(unsafe_code)]
    pub fn follow(
        &mut self,
        last: &Self,
        net: &Net,
        moved: i8,
        from: usize,
        to: usize,
        captured: i8,
    ) {
        if moved == 0 {
            self.clone_from(last);
            return;
        }
        let (old, new) = (features(moved, from), features(moved, to));
        let taken = (captured != 0).then(|| features(captured, to));
        self.count = last.count - u8::from(captured != 0);
        self.groups = last.groups;
        #[cfg(target_arch = "x86_64")]
        let wide = is_x86_feature_detected!("avx2");
        for side in 0..2 {
            let first = self.groups[side] * INPUTS;
            let rows = [net.row(first + new[side]), net.row(first + old[side])];
            let taken = taken.map(|taken| net.row(first + taken[side]));
            let (sums, last) = (&mut self.sides[side], &last.sides[side]);
            #[cfg(target_arch = "x86_64")]
            if wide {
                // SAFETY: vừa kiểm tra máy có AVX2.
                unsafe { wide::blend(sums, last, rows, taken) };
                continue;
            }
            blend(sums, last, rows, taken);
        }
    }

    fn change(&mut self, net: &Net, cell: i8, sq: usize, add: bool) {
        self.count = if add { self.count + 1 } else { self.count - 1 };
        let rows = self.groups.into_iter().zip(features(cell, sq));
        for (sums, (group, feature)) in self.sides.iter_mut().zip(rows) {
            let row = net.row(group * INPUTS + feature);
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
    fn a_network_half_as_wide_still_reads_and_keeps_its_scores() {
        let mut net = noisy();
        // Nửa sau không nối ra thì mạng rộng chỉ là mạng hẹp.
        for row in net.output.chunks_exact_mut(HIDDEN) {
            row[HIDDEN / 2..].fill(0);
        }
        let bytes = net.to_bytes();
        let end = bytes.len() - STAGES * 4;
        let halves = bytes[ONE.len()..end].chunks_exact(HIDDEN * 2);
        let halves = halves.flat_map(|row| &row[..HIDDEN]);
        let narrow: Vec<u8> = bytes[..ONE.len()]
            .iter()
            .chain(halves)
            .chain(&bytes[end..])
            .copied()
            .collect();
        let read = Net::from_bytes(&narrow).expect("tệp hẹp vẫn đọc được");
        let mut below = random(4);
        let mut pos = Position::initial();
        for _ in 0..60 {
            assert_eq!(read.evaluate(&pos), net.evaluate(&pos));
            let moves = pos.legal_moves();
            if moves.is_empty() {
                break;
            }
            pos.make(moves[below(moves.len())]);
        }
        assert!(Net::from_bytes(&narrow[..narrow.len() - 1]).is_err());
    }

    #[test]
    fn a_network_with_marks_reads_back_whole() {
        let mut net = noisy();
        let mut below = random(31);
        net.marks = (0..MARKS * SPAN).map(|_| below(255) as u8 as i8).collect();
        let bytes = net.to_bytes();
        let read = Net::from_bytes(&bytes).expect("tệp này được nhận");
        assert!(read == net && read.id() != noisy().id());
        assert!(Net::from_bytes(&bytes[..bytes.len() - 1]).is_err());
        // Thiếu các hàng ấy thì điểm khác đi.
        let mut pos = Position::initial();
        let mut other = 0;
        for _ in 0..40 {
            let moves = pos.legal_moves();
            pos.make(moves[below(moves.len())]);
            other += usize::from(net.evaluate(&pos) != noisy().evaluate(&pos));
        }
        assert!(other > 10, "{other}");
    }

    #[test]
    fn changing_one_move_at_a_time_matches_a_full_count() {
        let net = noisy();
        let mut below = random(8);
        // Dùng chung cho mọi ván, như trong một lần tìm.
        let mut seen = Seen::new(&net);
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
                let last = sums.clone();
                let moved = pos.board()[from];
                sums.follow(&last, &net, moved, from, to, pos.board()[to]);
                pos.make(mv);
                if regroups(moved, from, to) {
                    sums.regroup(&net, pos.board(), moved < 0, &mut seen);
                }
                assert_eq!(sums, Sums::new(&net, pos.board()));
            }
        }
    }

    #[test]
    fn both_ways_of_summing_agree() {
        let mut below = random(5);
        for most in [40, 300, 3_000, i16::MAX as usize] {
            for _ in 0..200 {
                let mut any = |most: usize| (below(2 * most + 1) as i32 - most as i32) as i16;
                let sums: [i16; HIDDEN] = std::array::from_fn(|_| any(most));
                let weights: [i16; HIDDEN] = std::array::from_fn(|_| any(OUTPUT_MOST as usize));
                assert_eq!(output(&sums, &weights), dot(&sums, &weights));
            }
        }
        for weight in [OUTPUT_MOST, -OUTPUT_MOST] {
            let (sums, weights) = ([i16::MAX; HIDDEN], [weight; HIDDEN]);
            let whole = HIDDEN as i64 * i64::from(QA * QA) * i64::from(weight);
            assert_eq!(output(&sums, &weights), whole);
            assert_eq!(dot(&sums, &weights), whole);
        }
    }

    /// Máy không có AVX2 phải đi cùng nước với máy có.
    #[cfg(target_arch = "x86_64")]
    #[test]
    #[allow(unsafe_code)]
    fn both_ways_of_moving_agree() {
        if !is_x86_feature_detected!("avx2") {
            return;
        }
        let mut below = random(6);
        for turn in 0..200 {
            let [last, new, old, taken]: [[i16; HIDDEN]; 4] =
                std::array::from_fn(|_| std::array::from_fn(|_| below(8_001) as i16 - 4_000));
            let taken = (turn % 2 == 0).then_some(&taken);
            let (mut wide, mut plain) = ([0; HIDDEN], [0; HIDDEN]);
            // SAFETY: vừa kiểm tra máy có AVX2.
            unsafe { super::wide::blend(&mut wide, &last, [&new, &old], taken) };
            blend(&mut plain, &last, [&new, &old], taken);
            assert_eq!(wide, plain);
        }
    }
}
