//! Đánh giá tĩnh: vật chất cộng vị trí. Không biết chiếu hết hay hòa, phần đó thuộc
//! về tìm kiếm.

use dt_rules::{Piece, Position};

/// Tăng khi đổi bất kỳ số nào trong tệp này, để kết quả đo cũ không bị so nhầm.
pub const EVAL_VERSION: u32 = 1;

/// Giá quân theo [`Piece`], phần tử 0 bỏ trống.
pub(crate) const VALUE: [i32; 8] = [0, 0, 200, 200, 430, 950, 460, 90];

/// Nửa trái bàn (cột a đến e) nhìn từ phía của quân: hàng đầu là hàng cuối bên địch.
/// Nửa phải là ảnh gương.
type Half = [[i32; 5]; 10];

#[rustfmt::skip]
const GENERAL: Half = [
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0,   0,   0],
    [0, 0, 0, -45, -40],
    [0, 0, 0, -25, -20],
    [0, 0, 0,   0,  10],
];
#[rustfmt::skip]
const ADVISOR: Half = [
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0,  0,  0],
    [0, 0, 0, -8,  0],
    [0, 0, 0,  0, 12],
    [0, 0, 0,  2,  0],
];
#[rustfmt::skip]
const ELEPHANT: Half = [
    [  0, 0, 0, 0,  0],
    [  0, 0, 0, 0,  0],
    [  0, 0, 0, 0,  0],
    [  0, 0, 0, 0,  0],
    [  0, 0, 0, 0,  0],
    [  0, 0, 2, 0,  0],
    [  0, 0, 0, 0,  0],
    [-10, 0, 0, 0, 14],
    [  0, 0, 0, 0,  0],
    [  0, 0, 2, 0,  0],
];
#[rustfmt::skip]
const HORSE: Half = [
    [-15,  0, 10,  5, -5],
    [  0, 15, 45, 25, 10],
    [ 10, 25, 30, 40, 30],
    [ 12, 40, 30, 42, 35],
    [  8, 25, 35, 40, 45],
    [  5, 20, 32, 35, 38],
    [  2, 10, 20, 18, 22],
    [ -5,  5, 15, 12,  8],
    [-15, -5,  2,  2,-35],
    [-25,-15, -8,-12,-20],
];
#[rustfmt::skip]
const CHARIOT: Half = [
    [ 10, 12, 10, 22, 22],
    [ 12, 22, 18, 32, 42],
    [ 10, 14, 12, 25, 25],
    [ 12, 22, 20, 28, 28],
    [ 12, 18, 18, 26, 26],
    [ 10, 20, 18, 25, 25],
    [  2, 12,  8, 20, 20],
    [ -5, 10,  5, 18, 15],
    [-10, 10,  5, 18,  0],
    [-25, 10,  0, 15,  0],
];
#[rustfmt::skip]
const CANNON: Half = [
    [ 14, 12,  2, -8,-12],
    [  8,  8,  2, -8,-10],
    [  6,  6,  0, -8,-10],
    [  0, 10,  8,  8, 18],
    [  0,  6,  4,  6, 20],
    [ -2,  4,  8,  6, 20],
    [  0,  2,  6,  4, 14],
    [  2,  4, 12, 10, 22],
    [  0,  4,  6,  8,  8],
    [  0,  0,  4,  8,  6],
];
#[rustfmt::skip]
const SOLDIER: Half = [
    [ 10, 15, 25, 35, 40],
    [ 80,110,140,170,180],
    [ 75,105,130,155,160],
    [ 65, 95,115,125,130],
    [ 45, 70, 80, 90, 95],
    [ 12,  0, 25,  0, 28],
    [  0,  0,  5,  0, 10],
    [  0,  0,  0,  0,  0],
    [  0,  0,  0,  0,  0],
    [  0,  0,  0,  0,  0],
];

/// Điểm của từng mã quân tại từng ô, dương nghiêng Đỏ. Chỉ số đầu là mã quân cộng 7.
static SCORES: [[i32; 90]; 15] = {
    let tables = [GENERAL, ADVISOR, ELEPHANT, HORSE, CHARIOT, CANNON, SOLDIER];
    let mut scores = [[0; 90]; 15];
    let mut piece = 1;
    while piece <= 7 {
        let mut sq = 0;
        while sq < 90 {
            let (row, col) = (sq / 9, sq % 9);
            let half = if col > 4 { 8 - col } else { col };
            let table = &tables[piece - 1];
            scores[7 + piece][sq] = VALUE[piece] + table[row][half];
            scores[7 - piece][sq] = -(VALUE[piece] + table[9 - row][half]);
            sq += 1;
        }
        piece += 1;
    }
    scores
};

/// Điểm của mã quân `cell` đứng ở `sq`, dương nghiêng Đỏ. Ô trống là 0.
pub(crate) fn cell_score(cell: i8, sq: usize) -> i32 {
    SCORES[(cell + 7) as usize][sq]
}

pub(crate) fn can_attack(cell: i8) -> bool {
    cell.unsigned_abs() >= Piece::Horse as u8
}

/// Điểm tĩnh nhìn từ bên đến lượt, tính lại từ đầu. Tìm kiếm giữ số này theo từng nước.
pub fn evaluate(pos: &Position) -> i32 {
    let red: i32 = pos
        .board()
        .iter()
        .enumerate()
        .map(|(sq, &cell)| cell_score(cell, sq))
        .sum();
    red * i32::from(pos.turn().sign())
}
