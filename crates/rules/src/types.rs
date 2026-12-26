use std::{fmt, str::FromStr};

/// 90 ô theo giao ước v1: hàng từ trên xuống khi Đỏ ở dưới, 0 trống,
/// dương Đỏ, âm Đen, trị tuyệt đối theo [`Piece`].
pub type Board = [i8; 90];

/// Chỉ số ô 0..90. a9 = 0, a0 = 81, i0 = 89.
pub type Square = u8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Color {
    Red,
    Black,
}

impl Color {
    pub fn opposite(self) -> Self {
        match self {
            Color::Red => Color::Black,
            Color::Black => Color::Red,
        }
    }

    /// Dấu của quân trên [`Board`].
    pub fn sign(self) -> i8 {
        match self {
            Color::Red => 1,
            Color::Black => -1,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Color::Red => "red",
            Color::Black => "black",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i8)]
pub enum Piece {
    General = 1,
    Advisor = 2,
    Elephant = 3,
    Horse = 4,
    Chariot = 5,
    Cannon = 6,
    Soldier = 7,
}

impl Piece {
    /// Tách giá trị một ô thành quân và màu. `None` khi ô trống hoặc sai mã.
    pub fn from_cell(cell: i8) -> Option<(Piece, Color)> {
        let piece = match cell.unsigned_abs() {
            1 => Piece::General,
            2 => Piece::Advisor,
            3 => Piece::Elephant,
            4 => Piece::Horse,
            5 => Piece::Chariot,
            6 => Piece::Cannon,
            7 => Piece::Soldier,
            _ => return None,
        };
        let color = if cell > 0 { Color::Red } else { Color::Black };
        Some((piece, color))
    }
}

/// Một nước đi, viết và đọc dạng `h2e2`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Move {
    from: Square,
    to: Square,
}

impl Move {
    /// `None` khi một ô nằm ngoài bàn.
    pub fn new(from: Square, to: Square) -> Option<Self> {
        (from < 90 && to < 90).then_some(Self { from, to })
    }

    pub(crate) fn from_index(from: usize, to: usize) -> Self {
        debug_assert!(from < 90 && to < 90);
        Self {
            from: from as Square,
            to: to as Square,
        }
    }

    pub fn from(self) -> Square {
        self.from
    }

    pub fn to(self) -> Square {
        self.to
    }
}

impl fmt::Display for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for sq in [self.from, self.to] {
            write!(f, "{}{}", (b'a' + sq % 9) as char, 9 - sq / 9)?;
        }
        Ok(())
    }
}

impl fmt::Debug for Move {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ParseMoveError;

impl fmt::Display for ParseMoveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("nước đi phải có dạng h2e2, cột a-i và hàng 0-9")
    }
}

impl std::error::Error for ParseMoveError {}

impl FromStr for Move {
    type Err = ParseMoveError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let &[f1, r1, f2, r2] = s.as_bytes() else {
            return Err(ParseMoveError);
        };
        let square = |file: u8, rank: u8| match (file, rank) {
            (b'a'..=b'i', b'0'..=b'9') => Ok((b'9' - rank) * 9 + file - b'a'),
            _ => Err(ParseMoveError),
        };
        Ok(Self {
            from: square(f1, r1)?,
            to: square(f2, r2)?,
        })
    }
}
