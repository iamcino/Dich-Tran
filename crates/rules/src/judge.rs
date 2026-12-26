//! Phân xử thế lặp: ghi tính chất từng nước trong vòng lặp rồi so hai bên.

use crate::{
    movegen::{general_attacked, on_own_side, pseudo_moves},
    types::{Board, Color, Move, Piece},
};

/// Tập quân, mỗi bit là một quân đánh số theo ô đứng ở đầu vòng lặp.
pub(crate) type Pieces = u128;

pub(crate) fn find_general(board: &Board, color: Color) -> usize {
    let cell = Piece::General as i8 * color.sign();
    board
        .iter()
        .position(|&c| c == cell)
        .expect("thế cờ luôn có đủ hai Tướng")
}

pub(crate) fn in_check(board: &Board, color: Color) -> bool {
    general_attacked(board, find_general(board, color), color)
}

pub(crate) fn play(board: &Board, mv: Move) -> Board {
    let mut next = *board;
    next[usize::from(mv.to())] = next[usize::from(mv.from())];
    next[usize::from(mv.from())] = 0;
    next
}

/// Nước hợp lệ của `color`, kèm bàn sau khi đi.
pub(crate) fn legal(board: &Board, color: Color) -> Vec<(Move, Board)> {
    let mut out = Vec::new();
    pseudo_moves(board, color, |mv| {
        let next = play(board, mv);
        // Bắt Tướng không phải một nước đi, chỉ gặp khi xét lượt giả định.
        if board[usize::from(mv.to())].unsigned_abs() != Piece::General as u8
            && !in_check(&next, color)
        {
            out.push((mv, next));
        }
    });
    out
}

pub(crate) fn captures(board: &Board, color: Color) -> Vec<(Move, Board)> {
    let mut all = legal(board, color);
    all.retain(|(mv, _)| board[usize::from(mv.to())] != 0);
    all
}

/// Các nước `color` có thể dùng để bắt lại ở ô `square`.
pub(crate) fn recaptures(board: &Board, color: Color, square: usize) -> Vec<(Move, Board)> {
    let mut all = captures(board, color);
    all.retain(|(mv, _)| usize::from(mv.to()) == square);
    all
}

pub(crate) fn piece_at(board: &Board, square: usize) -> Piece {
    Piece::from_cell(board[square]).expect("ô có quân").0
}

/// Tốt chưa qua sông.
pub(crate) fn home_soldier(board: &Board, square: usize) -> bool {
    matches!(Piece::from_cell(board[square]), Some((Piece::Soldier, color)) if on_own_side(square, color))
}

/// Một nước trong vòng lặp, với bàn trước và sau.
pub(crate) struct Ply {
    pub mover: Color,
    pub mv: Move,
    pub before: Board,
    pub after: Board,
    /// Quân đang đứng ở mỗi ô sau nước này, theo số thứ tự đầu vòng.
    pub ids: [u8; 90],
}

pub(crate) fn plies(start: &Board, first: Color, moves: &[Move]) -> Vec<Ply> {
    let mut before = *start;
    let mut mover = first;
    let mut ids = std::array::from_fn(|sq| sq as u8);
    moves
        .iter()
        .map(|&mv| {
            let after = play(&before, mv);
            ids[usize::from(mv.to())] = ids[usize::from(mv.from())];
            let ply = Ply {
                mover,
                mv,
                before,
                after,
                ids,
            };
            before = after;
            mover = mover.opposite();
            ply
        })
        .collect()
}

/// Các quân có di chuyển trong vòng lặp.
pub(crate) fn cycle_pieces(cycle: &[Ply]) -> Pieces {
    cycle
        .iter()
        .fold(0, |set, ply| set | ply.piece(ply.mv.to()))
}

impl Ply {
    /// Bit của quân đang đứng ở `square` sau nước này.
    pub fn piece(&self, square: u8) -> Pieces {
        1 << self.ids[usize::from(square)]
    }

    /// Ô trước nước này của quân bên đi đang đứng ở `square`.
    pub fn origin(&self, square: usize) -> usize {
        if square == usize::from(self.mv.to()) {
            usize::from(self.mv.from())
        } else {
            square
        }
    }
}

/// Bên `color` có nước hợp lệ từ ô này sang ô kia không.
pub(crate) fn plays(board: &Board, color: Color, from: usize, to: usize) -> bool {
    recaptures(board, color, to)
        .iter()
        .any(|(mv, _)| usize::from(mv.from()) == from)
}

/// Nhấc quân ở `square` ra thì Tướng cùng bên bị chiếu.
pub(crate) fn is_pinned(board: &Board, color: Color, square: usize) -> bool {
    if piece_at(board, square) == Piece::General {
        return false;
    }
    let mut without = *board;
    without[square] = 0;
    in_check(&without, color)
}
