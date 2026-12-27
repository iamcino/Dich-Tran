use std::fmt;

use crate::{
    position::{Position, PositionError},
    types::{Board, Color},
};

/// Chữ của quân theo mã 1..=7 của giao ước.
const LETTERS: [u8; 7] = *b"kabnrcp";

impl Position {
    /// Đọc thế cờ dạng FEN, lịch sử rỗng.
    ///
    /// Mã và Tượng nhận cả `N`, `B` lẫn `H`, `E` của WXF. Lượt Đỏ là `w` hoặc `r`,
    /// bắt buộc phải ghi. Các trường sau lượt được bỏ qua: số lượt không bắt quân
    /// luôn đếm lại từ thế này.
    pub fn from_fen(fen: &str) -> Result<Self, FenError> {
        let mut fields = fen.split_whitespace();
        let board = parse_board(fields.next().unwrap_or_default())?;
        let turn = match fields.next() {
            Some("w" | "r") => Color::Red,
            Some("b") => Color::Black,
            _ => return Err(FenError::Turn),
        };
        Self::from_board(board, turn).map_err(FenError::Position)
    }

    /// Thế hiện tại dạng FEN đủ sáu trường, dùng chữ `N`, `B` và lượt `w`, `b`.
    pub fn fen(&self) -> String {
        let mut fen = String::with_capacity(80);
        for (i, row) in self.board().chunks(9).enumerate() {
            if i > 0 {
                fen.push('/');
            }
            let mut empty = 0;
            for &cell in row {
                if cell == 0 {
                    empty += 1;
                    continue;
                }
                push_count(&mut fen, &mut empty);
                let letter = char::from(LETTERS[usize::from(cell.unsigned_abs()) - 1]);
                fen.push(if cell > 0 {
                    letter.to_ascii_uppercase()
                } else {
                    letter
                });
            }
            push_count(&mut fen, &mut empty);
        }
        let black_to_move = self.turn() == Color::Black;
        // Số hiệp tăng sau mỗi lượt của Đen, kể cả khi Đen đi trước.
        let black_started = black_to_move == self.ply().is_multiple_of(2);
        let round = (self.ply() + usize::from(black_started)) / 2 + 1;
        let turn = if black_to_move { 'b' } else { 'w' };
        fen + &format!(" {turn} - - {} {round}", self.quiet_plies())
    }
}

fn push_count(fen: &mut String, empty: &mut u8) {
    if *empty > 0 {
        fen.push(char::from(b'0' + *empty));
        *empty = 0;
    }
}

fn parse_board(text: &str) -> Result<Board, FenError> {
    let mut board = [0; 90];
    let mut rows = 0;
    for row in text.split('/') {
        if rows == 10 {
            return Err(FenError::Shape);
        }
        let mut col = 0;
        for ch in row.chars() {
            if let Some(empty @ 1..=9) = ch.to_digit(10) {
                col += empty as usize;
            } else {
                let cell = parse_piece(ch).ok_or(FenError::Letter(ch))?;
                if col >= 9 {
                    return Err(FenError::Shape);
                }
                board[rows * 9 + col] = cell;
                col += 1;
            }
        }
        if col != 9 {
            return Err(FenError::Shape);
        }
        rows += 1;
    }
    if rows != 10 {
        return Err(FenError::Shape);
    }
    Ok(board)
}

fn parse_piece(ch: char) -> Option<i8> {
    let letter = match ch.to_ascii_lowercase() {
        'h' => 'n',
        'e' => 'b',
        other => other,
    };
    let index = LETTERS.iter().position(|&l| char::from(l) == letter)?;
    let cell = index as i8 + 1;
    Some(if ch.is_ascii_uppercase() { cell } else { -cell })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FenError {
    /// Không đủ 10 hàng, hoặc có hàng không đủ 9 cột.
    Shape,
    Letter(char),
    /// Thiếu lượt đi, hoặc lượt không phải `w`, `r`, `b`.
    Turn,
    Position(PositionError),
}

impl fmt::Display for FenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Shape => f.write_str("FEN phải có 10 hàng, mỗi hàng 9 cột"),
            Self::Letter(ch) => write!(f, "FEN có ký hiệu lạ {ch:?}"),
            Self::Turn => f.write_str("FEN phải ghi lượt đi là w, r hoặc b"),
            Self::Position(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for FenError {}
