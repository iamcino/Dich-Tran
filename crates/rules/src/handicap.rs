//! Thế bắt đầu của cờ chấp. Từ thế này trở đi ván theo đúng bộ luật đã chọn.

use std::fmt;

use crate::{
    movegen::on_own_side,
    position::Position,
    types::{Color, Move, Piece, Square},
};

impl Position {
    /// Chấp quân: bỏ các quân của `giver` ở `squares` khỏi khai cuộc, `first` đi trước.
    pub fn with_piece_odds(
        giver: Color,
        squares: &[Square],
        first: Color,
    ) -> Result<Self, HandicapError> {
        if squares.is_empty() {
            return Err(HandicapError::NoPieces);
        }
        let mut board = *Self::initial().board();
        for &sq in squares {
            let cell = board
                .get_mut(usize::from(sq))
                .ok_or(HandicapError::NotRemovable(sq))?;
            match Piece::from_cell(*cell) {
                Some((piece, color)) if color == giver && piece != Piece::General => *cell = 0,
                _ => return Err(HandicapError::NotRemovable(sq)),
            }
        }
        Ok(Self::from_board(board, first).expect("bớt quân khỏi khai cuộc vẫn hợp lệ"))
    }

    /// Chấp hai hoặc ba nước: Đỏ là bên được chấp, đi liền `moves` rồi đến lượt Đen.
    /// Chấp một nước chính là khai cuộc chuẩn với bên được chấp cầm Đỏ.
    ///
    /// Các nước chấp phải của những quân khác nhau, không bắt quân và không qua sông.
    pub fn with_move_odds(moves: &[Move]) -> Result<Self, HandicapError> {
        if !(2..=3).contains(&moves.len()) {
            return Err(HandicapError::MoveCount(moves.len()));
        }
        let mut board = *Self::initial().board();
        for (i, &mv) in moves.iter().enumerate() {
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            let legal = Self::from_board(board, Color::Red).is_ok_and(|pos| pos.is_legal(mv));
            let moved_before = moves[..i].iter().any(|earlier| earlier.to() == mv.from());
            if !legal || moved_before || board[to] != 0 || !on_own_side(to, Color::Red) {
                return Err(HandicapError::Move(mv));
            }
            board[to] = board[from];
            board[from] = 0;
        }
        Ok(Self::from_board(board, Color::Black).expect("nước chấp không làm lộ Tướng Đỏ"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandicapError {
    NoPieces,
    /// Ô trống, quân của bên kia, Tướng, hoặc ô ghi hai lần.
    NotRemovable(Square),
    /// Số nước chấp không phải hai hoặc ba.
    MoveCount(usize),
    /// Nước sai luật, bắt quân, qua sông, hoặc của quân đã đi.
    Move(Move),
}

impl fmt::Display for HandicapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoPieces => f.write_str("chưa chọn quân chấp"),
            Self::NotRemovable(sq) => write!(f, "không chấp được quân ở ô {sq}"),
            Self::MoveCount(n) => write!(f, "chỉ chấp được 2 hoặc 3 nước, không phải {n}"),
            Self::Move(mv) => write!(
                f,
                "nước chấp {mv} không được phép: phải đúng luật, không bắt quân, không qua sông, mỗi quân một nước"
            ),
        }
    }
}

impl std::error::Error for HandicapError {}
