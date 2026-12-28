//! Cờ úp, bộ luật `co-up-v1`.
//!
//! Ở đây không có bốc thăm: nơi gọi đưa danh tính quân vừa lật hoặc vừa ăn vào
//! [`CoUpPosition::try_make`]. Danh tính quân còn úp không tồn tại ở đâu cả.

use std::fmt;

use crate::{
    movegen::{general_attacked_roaming, piece_moves},
    outcome::{Outcome, Reason},
    position::INITIAL,
    types::{Board, Color, Move, Piece},
};

/// Mã ô của quân úp, dương là Đỏ, âm là Đen.
const DARK: i8 = 8;

/// Số Sĩ, Tượng, Mã, Xe, Pháo, Tốt của mỗi bên lúc đầu ván.
const POOL: [u8; 6] = [2, 2, 2, 2, 2, 5];

/// Danh tính các quân úp mà một nước đi làm lộ, có dấu theo màu quân.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drawn {
    /// Quân vừa đi lật ra thành quân này.
    pub revealed: Option<i8>,
    /// Quân úp vừa bị ăn là quân này.
    pub captured: Option<i8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawError {
    IllegalMove(Move),
    /// Thiếu hoặc thừa danh tính so với số quân úp mà nước đi làm lộ.
    Mismatch,
    /// Quân này không còn trong số quân chưa lộ của bên đó.
    NotInPool,
}

impl fmt::Display for DrawError {
    // Không ghi tên quân, vì lỗi có thể ra tới nhật ký chương trình.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IllegalMove(mv) => write!(f, "nước không hợp lệ: {mv}"),
            Self::Mismatch => f.write_str("danh tính quân úp không khớp nước đi"),
            Self::NotInPool => f.write_str("quân bốc ra không còn trong túi"),
        }
    }
}

impl std::error::Error for DrawError {}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Step {
    mv: Move,
    before: Board,
    pools: [[u8; 6]; 2],
    quiet_plies: u32,
    /// Nước này có chiếu Tướng đối phương không.
    checks: bool,
}

/// Bàn cờ úp, bên đến lượt và lịch sử từ khai cuộc. Đỏ luôn đi trước.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoUpPosition {
    board: Board,
    turn: Color,
    pools: [[u8; 6]; 2],
    quiet_plies: u32,
    history: Vec<Step>,
}

impl CoUpPosition {
    pub fn initial() -> Self {
        Self {
            board: INITIAL.map(|cell| match cell.abs() {
                0 | 1 => cell,
                _ => DARK * cell.signum(),
            }),
            turn: Color::Red,
            pools: [POOL; 2],
            quiet_plies: 0,
            history: Vec::new(),
        }
    }

    /// 90 ô như [`Board`], thêm ±8 là quân úp.
    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn turn(&self) -> Color {
        self.turn
    }

    pub fn ply(&self) -> usize {
        self.history.len()
    }

    /// Số quân chưa lộ của một bên theo thứ tự Sĩ, Tượng, Mã, Xe, Pháo, Tốt.
    ///
    /// Đã trừ quân úp bị ăn, nên đây là bí mật của Host và không được gửi cho người chơi.
    pub fn pool(&self, color: Color) -> [u8; 6] {
        self.pools[color as usize]
    }

    /// Nước này có làm lật quân vừa đi không, và có ăn một quân úp không.
    pub fn uncovers(&self, mv: Move) -> (bool, bool) {
        let dark = |sq: u8| self.board[usize::from(sq)].abs() == DARK;
        (dark(mv.from()), dark(mv.to()))
    }

    pub fn in_check(&self) -> bool {
        attacked(&self.board, self.turn)
    }

    /// Mọi nước hợp lệ. Chỉ phụ thuộc bàn cờ công khai, nên gửi được cho mọi người xem.
    pub fn legal_moves(&self) -> Vec<Move> {
        let mut moves = Vec::with_capacity(64);
        for (from, &home) in INITIAL.iter().enumerate() {
            let cell = self.board[from];
            if cell.signum() != self.turn.sign() {
                continue;
            }
            // Quân úp chưa từng đi nên luôn ở ô gốc, và đi như quân gốc của ô đó.
            let dark = cell.abs() == DARK;
            let kind = if dark { home } else { cell };
            let (piece, _) = Piece::from_cell(kind).expect("ô có quân");
            piece_moves(&self.board, from, piece, self.turn, !dark, &mut |mv| {
                moves.push(mv)
            });
        }
        // Quân vừa lật là quân gì không ảnh hưởng tới an toàn của Tướng mình.
        moves.retain(|&mv| !attacked(&moved(&self.board, mv, None), self.turn));
        moves
    }

    pub fn is_legal(&self, mv: Move) -> bool {
        self.legal_moves().contains(&mv)
    }

    /// Đi một nước với danh tính đã bốc. Khi lỗi, thế cờ giữ nguyên.
    pub fn try_make(&mut self, mv: Move, drawn: Drawn) -> Result<(), DrawError> {
        if !self.is_legal(mv) {
            return Err(DrawError::IllegalMove(mv));
        }
        if self.uncovers(mv) != (drawn.revealed.is_some(), drawn.captured.is_some()) {
            return Err(DrawError::Mismatch);
        }
        let mut pools = self.pools;
        for (piece, color) in [
            (drawn.revealed, self.turn),
            (drawn.captured, self.turn.opposite()),
        ] {
            if let Some(piece) = piece {
                take(
                    &mut pools[color as usize],
                    i16::from(piece) * i16::from(color.sign()),
                )?;
            }
        }
        let board = moved(&self.board, mv, drawn.revealed);
        let captures = self.board[usize::from(mv.to())] != 0;
        self.history.push(Step {
            mv,
            before: self.board,
            pools: self.pools,
            quiet_plies: self.quiet_plies,
            checks: attacked(&board, self.turn.opposite()),
        });
        self.board = board;
        self.pools = pools;
        self.quiet_plies = if captures { 0 } else { self.quiet_plies + 1 };
        self.turn = self.turn.opposite();
        Ok(())
    }

    /// Hoàn tác nước gần nhất và trả nước đó. Quân đã lộ trở lại túi, nên Host
    /// không được dùng để hoãn nước đã làm lộ quân.
    pub fn unmake(&mut self) -> Option<Move> {
        let step = self.history.pop()?;
        self.board = step.before;
        self.pools = step.pools;
        self.quiet_plies = step.quiet_plies;
        self.turn = self.turn.opposite();
        Some(step.mv)
    }

    /// Kết quả tại thế hiện tại, `None` khi còn đi tiếp. Chỉ xét điều mọi người đều thấy.
    pub fn outcome(&self) -> Option<Outcome> {
        if self.legal_moves().is_empty() {
            let reason = if self.in_check() {
                Reason::Checkmate
            } else {
                Reason::NoMoves
            };
            return Some(Outcome::loss(self.turn, reason));
        }
        // Sĩ và Tượng đi được khắp bàn nên vẫn chiếu được, chỉ hai Tướng mới chắc chắn hòa.
        if self.board.iter().all(|cell| cell.abs() <= 1) {
            return Some(Outcome::draw(Reason::NoWinningChance));
        }
        // Lần thứ ba thế này xuất hiện, với cùng bên đến lượt.
        let ply = self.ply();
        let first = (0..ply)
            .rev()
            .take(self.quiet_plies as usize)
            .filter(|i| (ply - i).is_multiple_of(2) && self.history[*i].before == self.board)
            .nth(1);
        if let Some(first) = first {
            let always = |side: usize| {
                self.history[first + side..]
                    .iter()
                    .step_by(2)
                    .all(|s| s.checks)
            };
            // Số lượt chẵn, nên nước đầu vòng là của bên đang đến lượt.
            let checker = match (always(0), always(1)) {
                (true, false) => Some(self.turn),
                (false, true) => Some(self.turn.opposite()),
                _ => None,
            };
            return Some(match checker {
                Some(side) => Outcome::loss(side, Reason::PerpetualCheck),
                None => Outcome::draw(Reason::Repetition),
            });
        }
        (self.quiet_plies >= 120).then(|| Outcome::draw(Reason::NoCapture))
    }
}

/// Nước đúng cách đi trên bàn cờ úp `board`, chưa loại nước để Tướng bị chiếu. Quân úp đi như quân
/// gốc của ô nó đứng. Mã lạ ngoài ±8 chỉ là quân cản và quân bị ăn được.
///
/// Dành cho nơi tìm nước trên nhiều thế giả định. Ván thật thì dùng [`CoUpPosition`].
pub fn co_up_moves(board: &Board, color: Color, mut emit: impl FnMut(Move)) {
    for (from, &home) in INITIAL.iter().enumerate() {
        let cell = board[from] * color.sign();
        if cell <= 0 || cell > DARK {
            continue;
        }
        let dark = cell == DARK;
        let kind = if dark { home } else { board[from] };
        if let Some((piece, _)) = Piece::from_cell(kind) {
            piece_moves(board, from, piece, color, !dark, &mut emit);
        }
    }
}

/// Tướng `color` đứng ở `general` có đang bị chiếu trên bàn cờ úp không.
pub fn co_up_attacked(board: &Board, general: usize, color: Color) -> bool {
    general_attacked_roaming(board, general, color)
}

/// Bàn sau một nước. Quân đi thành `revealed` nếu nó vừa lật.
fn moved(board: &Board, mv: Move, revealed: Option<i8>) -> Board {
    let mut next = *board;
    let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
    next[to] = revealed.unwrap_or(next[from]);
    next[from] = 0;
    next
}

fn attacked(board: &Board, color: Color) -> bool {
    let general = board
        .iter()
        .position(|&cell| cell == Piece::General as i8 * color.sign())
        .expect("không ai ăn được Tướng");
    general_attacked_roaming(board, general, color)
}

/// Bỏ một quân khỏi túi. `piece` là mã không dấu, sai màu thì thành số âm.
fn take(pool: &mut [u8; 6], piece: i16) -> Result<(), DrawError> {
    let count = usize::try_from(piece - Piece::Advisor as i16)
        .ok()
        .and_then(|kind| pool.get_mut(kind))
        .ok_or(DrawError::NotInPool)?;
    *count = count.checked_sub(1).ok_or(DrawError::NotInPool)?;
    Ok(())
}
