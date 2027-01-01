use std::fmt;

use crate::{
    judge::{Ply, plies},
    movegen::{
        general_attacked, general_attacked_by, guarded, in_palace, may_check, moves_from,
        on_own_side, piece_moves,
    },
    types::{Board, Color, Move, Piece, Square},
};

#[rustfmt::skip]
pub(crate) const INITIAL: Board = [
    -5,-4,-3,-2,-1,-2,-3,-4,-5,
     0, 0, 0, 0, 0, 0, 0, 0, 0,
     0,-6, 0, 0, 0, 0, 0,-6, 0,
    -7, 0,-7, 0,-7, 0,-7, 0,-7,
     0, 0, 0, 0, 0, 0, 0, 0, 0,
     0, 0, 0, 0, 0, 0, 0, 0, 0,
     7, 0, 7, 0, 7, 0, 7, 0, 7,
     0, 6, 0, 0, 0, 0, 0, 6, 0,
     0, 0, 0, 0, 0, 0, 0, 0, 0,
     5, 4, 3, 2, 1, 2, 3, 4, 5,
];

/// Khóa Zobrist cố định theo mã nguồn, giống nhau giữa các lần chạy và các máy.
const ZOBRIST: [[u64; 90]; 14] = {
    let mut keys = [[0; 90]; 14];
    let mut i = 0;
    while i < 14 * 90 {
        keys[i / 90][i % 90] = splitmix64(i as u64 + 1);
        i += 1;
    }
    keys
};
const BLACK_TO_MOVE: u64 = splitmix64(0);

const fn splitmix64(seed: u64) -> u64 {
    let mut z = seed.wrapping_add(1).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn cell_key(cell: i8, sq: usize) -> u64 {
    match cell {
        0 => 0,
        1.. => ZOBRIST[cell as usize - 1][sq],
        _ => ZOBRIST[6 + cell.unsigned_abs() as usize][sq],
    }
}

/// Điều cần để hoàn tác một nước.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Undo {
    mv: Move,
    captured: i8,
    key: u64,
    quiet_plies: u32,
}

/// Bàn cờ, bên đến lượt và lịch sử nước đi từ thế gốc.
///
/// So sánh bằng `==` gồm cả lịch sử. Để so riêng bàn và lượt, dùng [`Position::key`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Position {
    board: Board,
    turn: Color,
    generals: [Square; 2],
    /// Các ô có quân Đỏ và các ô có quân Đen.
    sides: [u128; 2],
    key: u64,
    quiet_plies: u32,
    history: Vec<Undo>,
}

impl Position {
    /// Số lượt của 25 hiệp đầu. Trong đoạn này luật Trung Quốc không cho hòa vì lặp
    /// thế hay vì đề nghị (CXA 4.3), nếu ván [bắt đầu từ khai cuộc](Self::from_opening).
    pub const EARLY_PLIES: usize = 50;

    /// Khai cuộc chuẩn, Đỏ đi trước.
    pub fn initial() -> Self {
        Self::from_board(INITIAL, Color::Red).expect("khai cuộc hợp lệ")
    }

    /// Dựng thế tự chọn, lịch sử rỗng. Từ chối thế sai luật.
    pub fn from_board(board: Board, turn: Color) -> Result<Self, PositionError> {
        let generals = validate(&board, turn)?;
        let mut key = if turn == Color::Black {
            BLACK_TO_MOVE
        } else {
            0
        };
        let mut sides = [0; 2];
        for (sq, &cell) in board.iter().enumerate() {
            key ^= cell_key(cell, sq);
            if cell != 0 {
                sides[usize::from(cell < 0)] |= 1 << sq;
            }
        }
        Ok(Self {
            sides,
            board,
            turn,
            generals,
            key,
            quiet_plies: 0,
            history: Vec::new(),
        })
    }

    /// Dựng lại ván từ thế gốc và `history` của giao ước, kiểm tra từng nước.
    pub fn replay(board: Board, turn: Color, moves: &[Move]) -> Result<Self, ReplayError> {
        let mut pos = Self::from_board(board, turn).map_err(ReplayError::Position)?;
        for (ply, &mv) in moves.iter().enumerate() {
            pos.try_make(mv)
                .map_err(|_| ReplayError::Move { ply, mv })?;
        }
        Ok(pos)
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    /// Số lượt đã đi từ thế gốc.
    pub fn ply(&self) -> usize {
        self.history.len()
    }

    /// Thế gốc có phải khai cuộc không, kể cả khai cuộc cờ chấp: ít nhất một bên còn
    /// đủ 16 quân đứng nguyên chỗ. Cờ thế là giữa ván, không biết đã qua bao nhiêu hiệp.
    pub fn from_opening(&self) -> bool {
        let mut start = self.clone();
        while start.unmake().is_some() {}
        [Color::Red, Color::Black].into_iter().any(|side| {
            INITIAL
                .iter()
                .zip(&start.board)
                .all(|(&cell, &now)| cell * side.sign() <= 0 || now == cell)
        })
    }

    /// Các nước đã đi từ thế gốc.
    pub fn moves(&self) -> impl ExactSizeIterator<Item = Move> + '_ {
        self.history.iter().map(|undo| undo.mv)
    }

    /// Khóa 64 bit của bàn và lượt. Không gồm lịch sử, nên hai thế cùng khóa
    /// vẫn có thể khác nhau về số lần lặp và số lượt không bắt quân.
    pub fn key(&self) -> u64 {
        self.key
    }

    /// Số lượt liên tiếp gần nhất không bắt quân.
    pub fn quiet_plies(&self) -> u32 {
        self.quiet_plies
    }

    /// Thế hiện tại đã xuất hiện bao nhiêu lần trong ván, kể cả lần này.
    pub fn repetitions(&self) -> usize {
        // Trước lần bắt quân gần nhất bàn có nhiều quân hơn nên không thể trùng.
        let reversible = self.quiet_plies as usize;
        1 + self
            .history
            .iter()
            .rev()
            .take(reversible)
            .filter(|undo| undo.key == self.key)
            .count()
    }

    /// Các nước từ lần thứ `back` về trước mà thế hiện tại xuất hiện đến nay.
    /// `None` khi thế chưa lặp đủ `back` lần.
    pub(crate) fn plies_since_repetition(&self, back: usize) -> Option<Vec<Ply>> {
        let distance = self
            .history
            .iter()
            .rev()
            .take(self.quiet_plies as usize)
            .enumerate()
            .filter(|(_, undo)| undo.key == self.key)
            .map(|(i, _)| i + 1)
            .nth(back.checked_sub(1)?)?;
        Some(self.last_plies(distance))
    }

    /// `count` nước gần nhất, kèm bàn trước và sau từng nước.
    pub(crate) fn last_plies(&self, count: usize) -> Vec<Ply> {
        let mut start = self.clone();
        for _ in 0..count {
            start.unmake();
        }
        let moves: Vec<Move> = self.moves().skip(start.ply()).collect();
        plies(&start.board, start.turn, &moves)
    }

    /// Bên đến lượt có đang bị chiếu không.
    pub fn in_check(&self) -> bool {
        let [own, enemy] = [self.own(), self.sides[self.turn.opposite() as usize]];
        let general = self.general(self.turn);
        let check = general_attacked_by(&self.board, enemy, own | enemy, general, self.turn);
        debug_assert_eq!(check, general_attacked(&self.board, general, self.turn));
        check
    }

    /// Như [`Position::in_check`], nhanh hơn khi đã có nước trước: bên vừa được đi thì trước đó
    /// không thể đang chiếu, nên chỉ nước chạm vùng quanh Tướng mới có thể chiếu.
    pub fn checked_by_last(&self) -> bool {
        let general = self.general(self.turn);
        let may = self
            .history
            .last()
            .is_none_or(|undo| may_check(general, undo.mv.from().into(), undo.mv.to().into()));
        let check = may && self.in_check();
        debug_assert_eq!(check, self.in_check());
        check
    }

    /// `mv` của bên đến lượt có thể chiếu Tướng kia không, khi Tướng kia đang không bị chiếu.
    /// `false` là chắc chắn không, `true` thì phải đi rồi hỏi [`Position::checked_by_last`].
    pub fn might_check(&self, mv: Move) -> bool {
        let general = self.general(self.turn.opposite());
        may_check(general, mv.from().into(), mv.to().into())
    }

    /// Mọi nước hợp lệ theo cách đi của quân. Thứ tự cố định theo ô đi.
    ///
    /// Không xét ván đã hòa hay tạm dừng, xem [`Position::outcome`].
    pub fn legal_moves(&self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(64);
        self.legal_moves_into(&mut moves);
        moves
    }

    /// Như [`Position::legal_moves`], ghi vào bộ đệm có sẵn sau khi xóa nội dung cũ.
    pub fn legal_moves_into(&self, moves: &mut Vec<Move>) {
        self.legal_moves_given(self.in_check(), moves);
    }

    /// Như [`Position::legal_moves_into`] khi đã biết kết quả của [`Position::in_check`].
    pub fn legal_moves_given(&self, check: bool, moves: &mut Vec<Move>) {
        moves.clear();
        moves_from(&self.board, self.own(), self.turn, |mv| moves.push(mv));
        self.retain_safe(check, moves);
    }

    /// Chỉ các nước bắt quân của [`Position::legal_moves`], cùng thứ tự.
    pub fn captures_into(&self, moves: &mut Vec<Move>) {
        self.captures_given(self.in_check(), moves);
    }

    /// Như [`Position::captures_into`] khi đã biết kết quả của [`Position::in_check`].
    pub fn captures_given(&self, check: bool, moves: &mut Vec<Move>) {
        moves.clear();
        moves_from(&self.board, self.own(), self.turn, |mv| {
            if self.board[usize::from(mv.to())] != 0 {
                moves.push(mv);
            }
        });
        self.retain_safe(check, moves);
    }

    /// Bên đến lượt còn nước đi không. Dừng ở nước hợp lệ đầu tiên.
    pub fn has_legal_move(&self) -> bool {
        let mut own = self.own();
        while own != 0 {
            let from = own.trailing_zeros() as usize;
            own &= own - 1;
            let mut found = false;
            if let Some((piece, color)) = Piece::from_cell(self.board[from]) {
                piece_moves(&self.board, from, piece, color, false, &mut |mv| {
                    found = found || self.keeps_general_safe(mv);
                });
            }
            if found {
                return true;
            }
        }
        false
    }

    pub fn is_legal(&self, mv: Move) -> bool {
        let from = usize::from(mv.from());
        let Some((piece, color)) = Piece::from_cell(self.board[from]) else {
            return false;
        };
        let mut found = false;
        if color == self.turn {
            piece_moves(&self.board, from, piece, color, false, &mut |candidate| {
                found |= candidate == mv;
            });
        }
        found && self.keeps_general_safe(mv)
    }

    /// Khóa của thế sau nước `mv`, chưa cần đi, để engine nạp trước chỗ nhớ của thế đó.
    pub fn key_after(&self, mv: Move) -> u64 {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let (moved, captured) = (self.board[from], self.board[to]);
        self.key
            ^ cell_key(moved, from)
            ^ cell_key(moved, to)
            ^ cell_key(captured, to)
            ^ BLACK_TO_MOVE
    }

    /// Đi một nước sau khi kiểm tra hợp lệ. Khi lỗi, thế cờ giữ nguyên.
    pub fn try_make(&mut self, mv: Move) -> Result<(), IllegalMove> {
        if !self.is_legal(mv) {
            return Err(IllegalMove(mv));
        }
        self.make(mv);
        Ok(())
    }

    /// Đi một nước lấy từ [`Position::legal_moves`] của chính thế này, không kiểm tra lại.
    /// Nước từ bên ngoài phải qua [`Position::try_make`].
    pub fn make(&mut self, mv: Move) {
        debug_assert!(self.is_legal(mv), "nước không hợp lệ: {mv}");
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let moved = self.board[from];
        let captured = self.board[to];
        self.history.push(Undo {
            mv,
            captured,
            key: self.key,
            quiet_plies: self.quiet_plies,
        });

        self.key = self.key_after(mv);
        self.board[from] = 0;
        self.board[to] = moved;
        self.quiet_plies = if captured == 0 {
            self.quiet_plies + 1
        } else {
            0
        };
        if moved.unsigned_abs() == Piece::General as u8 {
            self.generals[self.turn as usize] = mv.to();
        }
        self.sides[self.turn as usize] ^= 1 << from | 1 << to;
        self.sides[self.turn.opposite() as usize] &= !(1 << to);
        self.turn = self.turn.opposite();
    }

    /// Nhường lượt, chỉ để engine thử xem thế có tốt đến mức bỏ một nước vẫn hơn không.
    /// Không phải nước của luật cờ. Hoàn tác bằng [`Position::unmake`].
    ///
    /// Đếm lặp thế và đếm lượt không bắt quân bắt đầu lại từ đây. Không được gọi khi đang
    /// bị chiếu.
    pub fn pass(&mut self) {
        debug_assert!(!self.in_check());
        let general = self.general(self.turn);
        // Tướng "đi" tại chỗ, nên hoàn tác trả đúng bàn cũ.
        self.history.push(Undo {
            mv: Move::from_index(general, general),
            captured: self.board[general],
            key: self.key,
            quiet_plies: self.quiet_plies,
        });
        self.key ^= BLACK_TO_MOVE;
        self.quiet_plies = 0;
        self.turn = self.turn.opposite();
    }

    /// Hoàn tác nước gần nhất và trả nước đó. `None` khi đang ở thế gốc.
    pub fn unmake(&mut self) -> Option<Move> {
        let Undo {
            mv,
            captured,
            key,
            quiet_plies,
        } = self.history.pop()?;
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let moved = self.board[to];
        self.board[from] = moved;
        self.board[to] = captured;
        self.key = key;
        self.quiet_plies = quiet_plies;
        self.turn = self.turn.opposite();
        if moved.unsigned_abs() == Piece::General as u8 {
            self.generals[self.turn as usize] = mv.from();
        }
        // Nhường lượt được ghi là Tướng đi tại chỗ, không đổi ô nào.
        if from != to {
            self.sides[self.turn as usize] ^= 1 << from | 1 << to;
            if captured != 0 {
                self.sides[self.turn.opposite() as usize] |= 1 << to;
            }
        }
        Some(mv)
    }

    /// Bỏ các nước để Tướng nhà bị chiếu. Chỉ thử những nước có thể gây ra điều đó.
    fn retain_safe(&self, check: bool, moves: &mut Vec<Move>) {
        let general = self.general(self.turn);
        debug_assert_eq!(check, self.in_check());
        let guarded = if check {
            u128::MAX
        } else {
            let theirs = self.sides[self.turn.opposite() as usize];
            guarded(&self.board, theirs, general, self.turn) | 1 << general
        };
        moves.retain(|&mv| {
            let touched = 1u128 << mv.from() | 1 << mv.to();
            touched & guarded == 0 || self.keeps_general_safe(mv)
        });
    }

    /// Mọi ô có quân của `color`, mỗi ô một bit theo số ô.
    pub fn cells_of(&self, color: Color) -> u128 {
        self.sides[color as usize]
    }

    fn own(&self) -> u128 {
        self.sides[self.turn as usize]
    }

    fn general(&self, color: Color) -> usize {
        usize::from(self.generals[color as usize])
    }

    /// Sau nước `mv` thì Tướng nhà có an toàn không. Chưa phải đi nước đó.
    fn keeps_general_safe(&self, mv: Move) -> bool {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let enemy = self.sides[self.turn.opposite() as usize] & !(1 << to);
        let own = self.own() & !(1 << from) | 1 << to;
        let general = self.general(self.turn);
        let general = if general == from { to } else { general };
        let safe = !general_attacked_by(&self.board, enemy, own | enemy, general, self.turn);
        #[cfg(debug_assertions)]
        {
            let mut board = self.board;
            board[to] = board[from];
            board[from] = 0;
            assert_eq!(safe, !general_attacked(&board, general, self.turn));
        }
        safe
    }
}

/// Kiểm tra thế cờ và trả vị trí Tướng Đỏ, Tướng Đen.
fn validate(board: &Board, turn: Color) -> Result<[Square; 2], PositionError> {
    let mut generals = [None; 2];
    let mut counts = [[0u8; 8]; 2];
    for (sq, &cell) in board.iter().enumerate() {
        if cell == 0 {
            continue;
        }
        let square = sq as Square;
        let (piece, color) = Piece::from_cell(cell).ok_or(PositionError::UnknownPiece(square))?;
        if !can_stand(piece, color, sq) {
            return Err(PositionError::Misplaced(square));
        }
        let count = &mut counts[color as usize][piece as usize];
        *count += 1;
        let limit = match piece {
            Piece::General => 1,
            Piece::Soldier => 5,
            _ => 2,
        };
        if *count > limit {
            return Err(PositionError::TooMany(piece, color));
        }
        if piece == Piece::General {
            generals[color as usize] = Some(square);
        }
    }
    let red = generals[0].ok_or(PositionError::MissingGeneral(Color::Red))?;
    let black = generals[1].ok_or(PositionError::MissingGeneral(Color::Black))?;
    let waiting = turn.opposite();
    let general = [red, black][waiting as usize];
    if general_attacked(board, usize::from(general), waiting) {
        return Err(PositionError::WaitingSideInCheck);
    }
    Ok([red, black])
}

/// Quân có thể đứng ở ô này theo cách đi của nó từ khai cuộc không.
fn can_stand(piece: Piece, color: Color, sq: usize) -> bool {
    // Nhìn từ phía của quân: hàng 0 là hàng cuối bên mình.
    let col = sq % 9;
    let row = match color {
        Color::Red => 9 - sq / 9,
        Color::Black => sq / 9,
    };
    match piece {
        Piece::General => in_palace(sq, color),
        Piece::Advisor => in_palace(sq, color) && (row + col) % 2 == 1,
        Piece::Elephant => matches!((row, col), (0 | 4, 2 | 6) | (2, 0 | 4 | 8)),
        Piece::Soldier => row >= 3 && (!on_own_side(sq, color) || col.is_multiple_of(2)),
        Piece::Horse | Piece::Chariot | Piece::Cannon => true,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionError {
    UnknownPiece(Square),
    /// Quân đứng ở ô mà nó không thể đi tới.
    Misplaced(Square),
    TooMany(Piece, Color),
    MissingGeneral(Color),
    /// Bên vừa đi đang bị chiếu hoặc hai Tướng lộ mặt.
    WaitingSideInCheck,
}

impl fmt::Display for PositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownPiece(sq) => write!(f, "mã quân không hợp lệ ở ô {sq}"),
            Self::Misplaced(sq) => write!(f, "quân không thể đứng ở ô {sq}"),
            Self::TooMany(piece, color) => write!(f, "thừa quân {piece:?} của {}", color.as_str()),
            Self::MissingGeneral(color) => write!(f, "thiếu Tướng của {}", color.as_str()),
            Self::WaitingSideInCheck => f.write_str("bên không đến lượt đang bị chiếu"),
        }
    }
}

impl std::error::Error for PositionError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IllegalMove(pub Move);

impl fmt::Display for IllegalMove {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "nước không hợp lệ: {}", self.0)
    }
}

impl std::error::Error for IllegalMove {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReplayError {
    Position(PositionError),
    /// `ply` đếm từ 0.
    Move {
        ply: usize,
        mv: Move,
    },
}

impl fmt::Display for ReplayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Position(error) => error.fmt(f),
            Self::Move { ply, mv } => write!(f, "nước không hợp lệ ở lượt {ply}: {mv}"),
        }
    }
}

impl std::error::Error for ReplayError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Outcome, Reason, Ruleset, Winner};

    /// Hết nước phải được xét trước hòa 120 lượt.
    #[test]
    fn no_moves_beats_the_quiet_draw() {
        let mut board = [0; 90];
        board[4] = -1; // e9
        board[9] = 5; // a8
        board[17] = 5; // i8, giữ hàng 8
        board[84] = 1; // d0
        let mut pos = Position::from_board(board, Color::Red).unwrap();
        pos.quiet_plies = 119;
        pos.try_make("a8a9".parse().unwrap()).unwrap();
        assert_eq!(pos.quiet_plies(), 120);
        assert_eq!(
            pos.outcome(Ruleset::CasualV1),
            Some(Outcome {
                winner: Winner::Red,
                reason: Reason::Checkmate
            })
        );
    }
}
