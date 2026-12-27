#![allow(dead_code)]

use dt_rules::{Move, Position};

pub fn game(fen: &str, moves: &[&str]) -> Position {
    let mut pos = Position::from_fen(fen).unwrap_or_else(|e| panic!("{fen}: {e}"));
    for mv in moves {
        pos.try_make(mv.parse().unwrap())
            .unwrap_or_else(|e| panic!("{fen}: {e}"));
    }
    pos
}

/// Số ngẫu nhiên có hạt cố định.
pub struct Rng(pub u64);

impl Rng {
    pub fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Thế ít quân, dựng bằng cách rải ngẫu nhiên rồi để luật loại thế sai.
pub fn small_positions() -> Vec<(String, Position)> {
    let mut out: Vec<(String, Position)> = [
        "3k5/9/9/9/9/9/9/9/9/R3K4 w",
        "4k4/R8/1R7/9/9/9/9/9/9/3K5 w",
        "3aka3/9/9/9/9/9/9/4C4/9/4K1R2 w",
        "4k4/4P4/9/9/9/9/9/9/9/3K5 b",
        "3k5/3P5/9/9/9/9/9/9/9/4K4 b",
    ]
    .iter()
    .map(|fen| (fen.to_string(), game(fen, &[])))
    .collect();
    let mut rng = Rng(0x0dd5_eed5);
    while out.len() < 40 {
        let mut board = [0i8; 90];
        let palace = [3, 4, 5, 12, 13, 14, 21, 22, 23];
        board[palace[rng.below(9)]] = -1;
        board[89 - palace[rng.below(9)]] = 1;
        for _ in 0..3 + rng.below(4) {
            let sq = rng.below(90);
            let cell = 2 + rng.below(6) as i8;
            if board[sq] == 0 {
                board[sq] = if rng.below(2) == 0 { cell } else { -cell };
            }
        }
        let turn = [dt_rules::Color::Red, dt_rules::Color::Black][rng.below(2)];
        if let Ok(pos) = Position::from_board(board, turn)
            && pos.has_legal_move()
        {
            out.push((pos.fen(), pos));
        }
    }
    out
}

/// Ván có đúng `plies` lượt không bắt quân mà chưa lặp thế lần nào.
pub fn quiet_game(plies: usize) -> Position {
    let mut pos = game("3k5/9/9/9/9/4p4/9/9/8R/4K4 w", &[]);
    for _ in 0..plies {
        let next: Option<Move> = pos.legal_moves().into_iter().rev().find(|&mv| {
            let quiet = pos.board()[usize::from(mv.to())] == 0;
            let mut after = pos.clone();
            after.make(mv);
            quiet && after.repetitions() == 1 && !after.in_check() && after.has_legal_move()
        });
        pos.make(next.expect("còn nước yên tĩnh"));
    }
    pos
}
