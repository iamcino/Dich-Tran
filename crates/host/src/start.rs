use dt_protocol::{Board, Move, Side};
use dt_rules::{parse_square, Position};
use serde::{Deserialize, Serialize};

use crate::game::{color, rules_move, side, Setup};

/// Cách bày thế bắt đầu khác khai cuộc chuẩn.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Start {
    /// Chấp quân: `giver` bỏ các quân đứng ở `remove`, viết dạng `b0`.
    PieceOdds {
        giver: Side,
        remove: Vec<String>,
        /// Bỏ trống thì bên chấp đi trước, theo lệ thường.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        first: Option<Side>,
    },
    /// Chấp hai hoặc ba nước: Đỏ được chấp và đi liền các nước này, rồi đến Đen.
    MoveOdds { moves: Vec<Move> },
    /// Cờ thế, ghi bằng FEN.
    Fen { fen: String },
}

impl Start {
    fn position(&self) -> Result<Position, String> {
        match self {
            Start::PieceOdds {
                giver,
                remove,
                first,
            } => {
                let squares = remove
                    .iter()
                    .map(|sq| parse_square(sq).ok_or_else(|| format!("không có ô {sq:?}")))
                    .collect::<Result<Vec<_>, _>>()?;
                Position::with_piece_odds(color(*giver), &squares, color(first.unwrap_or(*giver)))
                    .map_err(|e| e.to_string())
            }
            Start::MoveOdds { moves } => {
                let moves: Vec<_> = moves.iter().copied().map(rules_move).collect();
                Position::with_move_odds(&moves).map_err(|e| e.to_string())
            }
            Start::Fen { fen } => Position::from_fen(fen).map_err(|e| e.to_string()),
        }
    }
}

impl Setup {
    /// Đặt thế bắt đầu vào `initial_board` và `initial_turn`, nên ván lưu và phát lại
    /// như mọi thế tự chọn. Lỗi khi hai trường này đã có sẵn.
    pub fn starting_from(mut self, start: &Start) -> Result<Self, String> {
        if self.initial_board.is_some() || self.initial_turn.is_some() {
            return Err("đã có thế bắt đầu".into());
        }
        let pos = start.position()?;
        let board = Board::try_from(pos.board().to_vec()).expect("bàn của luật luôn hợp lệ");
        self.initial_board = Some(board);
        self.initial_turn = Some(side(pos.turn()));
        Ok(self)
    }
}
