//! Điểm tĩnh của cờ úp: giá quân và chỗ đứng của quân đã lật, giá trung bình của quân chưa lật.

use dt_rules::Color;

use super::view::{BLUR, DARK, View};
use crate::eval::cell_score;

#[derive(Clone, Copy, Debug)]
pub struct Weights {
    /// Giá Sĩ và Tượng khi đi được khắp bàn.
    pub advisor: i32,
    pub elephant: i32,
    /// Giá trung bình các quân chưa lật được tính bao nhiêu phần trăm.
    pub dark: i32,
    /// Điểm cho bên đến lượt.
    pub tempo: i32,
    /// Cộng vào giá Mã, Xe, Pháo, Tốt của cờ thường.
    pub horse: i32,
    pub chariot: i32,
    pub cannon: i32,
    pub soldier: i32,
}

pub(super) static WEIGHTS: Weights = Weights {
    advisor: 230,
    elephant: 230,
    dark: 60,
    tempo: 20,
    horse: 0,
    chariot: 0,
    cannon: 0,
    soldier: 0,
};

impl Weights {
    /// Điểm của quân đã rõ `cell` ở `sq`, dương nghiêng Đỏ. Quân úp tính riêng.
    pub fn cell(&self, cell: i8, sq: usize) -> i32 {
        let sign = i32::from(cell.signum());
        let spread = |value: i32| {
            // Đứng gần giữa bàn thì đi được nhiều chỗ hơn.
            let edge = (sq % 9).min(8 - sq % 9) + (sq / 9).min(9 - sq / 9);
            sign * (value + edge as i32 * 4)
        };
        match cell.abs() {
            0 => 0,
            2 => spread(self.advisor),
            3 => spread(self.elephant),
            DARK | BLUR => 0,
            1 => cell_score(cell, sq),
            piece => cell_score(cell, sq) + sign * self.extra(piece),
        }
    }

    fn extra(&self, piece: i8) -> i32 {
        match piece {
            4 => self.horse,
            5 => self.chariot,
            6 => self.cannon,
            _ => self.soldier,
        }
    }

    /// Giá trung bình của một quân chưa rõ, theo số quân chưa rõ của bên đó.
    pub fn mean(&self, unseen: &[u8; 6]) -> i32 {
        let values = [
            self.advisor,
            self.elephant,
            450 + self.horse,
            970 + self.chariot,
            465 + self.cannon,
            120 + self.soldier,
        ];
        let count: i32 = unseen.iter().map(|&n| i32::from(n)).sum();
        let total: i32 = unseen
            .iter()
            .zip(values)
            .map(|(&n, v)| i32::from(n) * v)
            .sum();
        total / count.max(1)
    }

    pub fn evaluate(&self, view: &View) -> i32 {
        let mut dark = [0; 2];
        let mut blur = [0; 2];
        for &cell in &view.board {
            match cell {
                DARK => dark[0] += 1,
                -8 => dark[1] += 1,
                BLUR => blur[0] += 1,
                -9 => blur[1] += 1,
                _ => {}
            }
        }
        let side = |i: usize| {
            let mean = self.mean(&view.unseen[i]);
            mean * dark[i] * self.dark / 100 + mean * blur[i]
        };
        let red = view.score + side(0) - side(1);
        self.tempo + if view.turn == Color::Red { red } else { -red }
    }
}
