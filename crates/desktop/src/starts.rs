//! Draft setup belongs to the client; Host remains the source of legal positions.
use dt_host::Start;
use dt_protocol::{Board, Move, Side, Square};
use dt_rules::{Color, Position};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Standard,
    Pieces,
    Moves,
    Fen,
}

#[derive(Clone, Debug)]
pub struct StartDraft {
    pub mode: Mode,
    pub giver: Side,
    pub first: Option<Side>,
    pub pieces: String,
    pub moves: String,
    pub move_count: usize,
    pub fen: String,
}

pub struct BoardDraft {
    pub board: Board,
    pub removed: Vec<Square>,
    pub selectable: Vec<Square>,
    pub legal: Vec<Move>,
    pub entered: usize,
    pub turn: Side,
}
impl Default for StartDraft {
    fn default() -> Self {
        Self {
            mode: Mode::Standard,
            giver: Side::Red,
            first: None,
            pieces: String::new(),
            moves: String::new(),
            move_count: 2,
            fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w".into(),
        }
    }
}

fn fields(s: &str) -> Vec<&str> {
    s.split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .collect()
}
fn wire_move(m: dt_rules::Move) -> Move {
    Move::new(
        Square::from_index(m.from()).expect("square"),
        Square::from_index(m.to()).expect("square"),
    )
    .expect("legal move")
}
fn red_start_moves(board: &[i8; 90], earlier: &[Move]) -> Result<Vec<Move>, String> {
    let pos = Position::from_board(*board, Color::Red).map_err(|e| e.to_string())?;
    Ok(pos
        .legal_moves()
        .into_iter()
        .map(wire_move)
        .filter(|m| {
            board[m.to().index()] == 0
                && m.to().index() >= 45
                && !earlier.iter().any(|old| old.to() == m.from())
        })
        .collect())
}

impl StartDraft {
    pub fn label(&self) -> &'static str {
        match self.mode {
            Mode::Standard => "Khai cuộc chuẩn",
            Mode::Pieces => "Chấp quân",
            Mode::Moves => "Chấp nước",
            Mode::Fen => "Cờ thế · FEN",
        }
    }

    pub fn field(&self) -> &str {
        match self.mode {
            Mode::Standard => "",
            Mode::Pieces => &self.pieces,
            Mode::Moves => &self.moves,
            Mode::Fen => &self.fen,
        }
    }

    pub fn field_mut(&mut self) -> Option<&mut String> {
        match self.mode {
            Mode::Standard => None,
            Mode::Pieces => Some(&mut self.pieces),
            Mode::Moves => Some(&mut self.moves),
            Mode::Fen => Some(&mut self.fen),
        }
    }

    pub fn set_giver(&mut self, giver: Side) {
        if self.giver != giver {
            self.pieces.clear();
            self.giver = giver;
        }
    }

    pub fn set_move_count(&mut self, count: usize) {
        self.move_count = count;
        self.moves = fields(&self.moves)
            .into_iter()
            .take(count)
            .collect::<Vec<_>>()
            .join(" ");
    }

    pub fn append(&mut self, s: &str) {
        if let Some(value) = self.field_mut() {
            for c in s.chars() {
                if value.len() >= 256 {
                    break;
                }
                if c.is_ascii_graphic() || c == ' ' {
                    value.push(c);
                } else if c.is_ascii_whitespace() {
                    value.push(' ');
                }
            }
        }
    }

    fn parsed_moves(&self) -> Result<Vec<Move>, String> {
        fields(&self.moves)
            .into_iter()
            .map(|s| s.parse::<Move>().map_err(|_| format!("Nước sai dạng: {s}")))
            .collect()
    }

    /// Render the incomplete draft without treating it as a live Host match.
    /// A completed 2/3-move draft is also checked through B's own Start API.
    pub fn board_draft(&self) -> Result<BoardDraft, String> {
        let mut board = *Position::initial().board();
        let mut removed = Vec::new();
        let mut selectable = Vec::new();
        let mut legal = Vec::new();
        let mut entered = 0;
        let mut turn = Side::Red;
        match self.mode {
            Mode::Standard => {}
            Mode::Fen => {
                let pos = Position::from_fen(&self.fen).map_err(|e| e.to_string())?;
                board = *pos.board();
                turn = if pos.turn() == Color::Red {
                    Side::Red
                } else {
                    Side::Black
                };
            }
            Mode::Pieces => {
                turn = self.first.unwrap_or(self.giver);
                let sign = if self.giver == Side::Red { 1 } else { -1 };
                for (idx, &cell) in board.iter().enumerate() {
                    if cell * sign > 1 {
                        selectable.push(Square::from_index(idx as u8).expect("square"));
                    }
                }
                for s in fields(&self.pieces) {
                    let sq = Square::from_index(
                        dt_rules::parse_square(s).ok_or_else(|| format!("Sai ô {s}"))?,
                    )
                    .expect("square");
                    if !selectable.contains(&sq) || removed.contains(&sq) {
                        return Err(format!("Không thể chấp ô {s}"));
                    }
                    board[sq.index()] = 0;
                    removed.push(sq);
                }
                entered = removed.len();
            }
            Mode::Moves => {
                let moves = self.parsed_moves()?;
                if moves.len() > self.move_count {
                    return Err("Quá số nước chấp".into());
                }
                for (idx, &m) in moves.iter().enumerate() {
                    if !red_start_moves(&board, &moves[..idx])?.contains(&m) {
                        return Err(format!("Nước chấp không hợp lệ: {}", String::from(m)));
                    }
                    board[m.to().index()] = board[m.from().index()];
                    board[m.from().index()] = 0;
                }
                entered = moves.len();
                if entered == self.move_count {
                    let rules_moves = moves
                        .iter()
                        .map(|m| {
                            dt_rules::Move::new(m.from().index() as u8, m.to().index() as u8)
                                .expect("move")
                        })
                        .collect::<Vec<_>>();
                    let pos = Position::with_move_odds(&rules_moves).map_err(|e| e.to_string())?;
                    board = *pos.board();
                    turn = Side::Black;
                } else {
                    legal = red_start_moves(&board, &moves)?;
                    selectable = legal.iter().map(|m| m.from()).collect();
                }
            }
        }
        Ok(BoardDraft {
            board: board.to_vec().try_into().expect("board"),
            removed,
            selectable,
            legal,
            entered,
            turn,
        })
    }

    pub fn toggle_piece(&mut self, sq: Square) -> Result<(), String> {
        if self.mode != Mode::Pieces {
            return Err("Không ở chế độ chấp quân".into());
        }
        let board = self.board_draft()?;
        if !board.selectable.contains(&sq) {
            return Err("Chỉ bỏ quân của bên chấp, không bỏ Tướng.".into());
        }
        let mut picked = board.removed;
        if let Some(i) = picked.iter().position(|&s| s == sq) {
            picked.remove(i);
        } else {
            picked.push(sq);
        }
        self.pieces = picked
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(" ");
        Ok(())
    }

    pub fn push_move(&mut self, m: Move) -> Result<(), String> {
        if self.mode != Mode::Moves || !self.board_draft()?.legal.contains(&m) {
            return Err("Nước chấp không hợp lệ.".into());
        }
        let previous = self.moves.clone();
        if !self.moves.trim().is_empty() {
            self.moves.push(' ');
        }
        self.moves.push_str(&String::from(m));
        if let Err(err) = self.board_draft() {
            self.moves = previous;
            return Err(err);
        }
        Ok(())
    }

    pub fn pop_move(&mut self) {
        let mut moves = fields(&self.moves);
        moves.pop();
        self.moves = moves.join(" ");
    }

    pub fn start(&self) -> Result<Option<Start>, String> {
        Ok(match self.mode {
            Mode::Standard => None,
            Mode::Pieces => Some(Start::PieceOdds {
                giver: self.giver,
                remove: fields(&self.pieces)
                    .into_iter()
                    .map(ToOwned::to_owned)
                    .collect(),
                first: self.first,
            }),
            Mode::Moves => {
                let moves = self.parsed_moves()?;
                if moves.len() != self.move_count {
                    return Err(format!("Chọn đủ {} nước chấp", self.move_count));
                }
                Some(Start::MoveOdds { moves })
            }
            Mode::Fen => Some(Start::Fen {
                fen: self.fen.trim().to_owned(),
            }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn board_piece_toggle_and_partial_move_edit() {
        let mut draft = StartDraft {
            mode: Mode::Pieces,
            ..StartDraft::default()
        };
        let b0 = Square::from_index(82).unwrap();
        let e0 = Square::from_index(85).unwrap();
        assert!(draft.toggle_piece(e0).is_err());
        draft.toggle_piece(b0).unwrap();
        assert_eq!(draft.board_draft().unwrap().board.cells()[82], 0);
        draft.toggle_piece(b0).unwrap();
        assert_eq!(draft.board_draft().unwrap().board.cells()[82], 4);
        draft.mode = Mode::Moves;
        assert!(draft.start().is_err());
        draft.push_move("h2e2".parse().unwrap()).unwrap();
        assert!(draft.start().is_err());
        assert_eq!(draft.board_draft().unwrap().entered, 1);
        assert!(draft.push_move("e2f2".parse().unwrap()).is_err());
        assert!(draft.push_move("c3c6".parse().unwrap()).is_err());
        draft.push_move("h0g2".parse().unwrap()).unwrap();
        let done = draft.board_draft().unwrap();
        assert_eq!(done.turn, Side::Black);
        assert!(done.legal.is_empty());
        assert!(draft.start().is_ok());
        draft.pop_move();
        assert_eq!(draft.board_draft().unwrap().turn, Side::Red);
    }
}
