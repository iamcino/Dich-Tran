//! Những thế đã biết chắc là thắng: mọi thế tới lượt bên thắng trong các cây lời giải của kho Giải
//! thế. Cách tìm gặp một thế như vậy ở đâu trong nhánh là biết ngay ván đã thắng và còn mấy nước,
//! nên tự nó dắt ván về phía các thế đó.
//!
//! Mỗi thế được nhớ dưới bốn dạng: nguyên bản, soi gương trái phải, và hai dạng đó khi đổi màu.

use std::sync::OnceLock;

use dt_rules::{Board, Color, Position};

use crate::{
    plan::mirrored,
    puzzle::{BookPuzzle, Packed, WinNode},
};

const BOOK: &str = include_str!("../puzzles/book-solved.txt");
const MINED: &str = include_str!("../puzzles/self-play.txt");

/// Bảng băm mở. Tám bit thấp của khóa nhường chỗ cho số nước còn lại, 0 là ô trống.
pub struct Known {
    spots: Vec<u64>,
    count: usize,
}

impl Known {
    /// Kho kèm engine, dựng một lần khi dùng tới.
    pub fn bundled() -> &'static Self {
        static KNOWN: OnceLock<Known> = OnceLock::new();
        KNOWN.get_or_init(|| {
            let book = BOOK.lines().filter_map(BookPuzzle::parse).map(|p| p.packed);
            let mined = MINED.lines().filter_map(Packed::parse);
            let mut known = Self {
                spots: vec![0; 1 << 12],
                count: 0,
            };
            for packed in book.chain(mined) {
                let fen = format!("{} w - - 0 1", packed.board);
                let (Ok(mut pos), Some(trees)) = (Position::from_fen(&fen), packed.win_trees())
                else {
                    continue;
                };
                for tree in &trees {
                    known.learn(&mut pos, tree);
                }
            }
            known
        })
    }

    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Bên đang đến lượt ở thế mang khóa này thắng trong nhiều nhất chừng này nước của mình.
    pub fn moves(&self, key: u64) -> Option<u32> {
        let spot = self.spots[self.place(key)];
        (spot != 0).then_some((spot & 0xff) as u32)
    }

    fn place(&self, key: u64) -> usize {
        let mask = self.spots.len() - 1;
        let mut at = (key >> 20) as usize & mask;
        while self.spots[at] != 0 && self.spots[at] >> 8 != key >> 8 {
            at = (at + 1) & mask;
        }
        at
    }

    fn put(&mut self, key: u64, moves: u32) {
        if 2 * self.count >= self.spots.len() {
            let wider = vec![0; 2 * self.spots.len()];
            for spot in std::mem::replace(&mut self.spots, wider) {
                if spot != 0 {
                    let at = self.place(spot);
                    self.spots[at] = spot;
                }
            }
        }
        let at = self.place(key);
        let old = self.spots[at];
        self.count += usize::from(old == 0);
        if old == 0 || (old & 0xff) as u32 > moves {
            self.spots[at] = key >> 8 << 8 | u64::from(moves.clamp(1, 255));
        }
    }

    /// Ghi thế hiện tại và mọi thế sau đó trong cây. Trả về số nước dài nhất còn lại.
    fn learn(&mut self, pos: &mut Position, node: &WinNode) -> u32 {
        let Ok(mv) = node.mv.parse() else { return 0 };
        if let Some(moves) = self.moves(pos.key()) {
            // Đã có, thường là do hai nhánh của cây gặp nhau.
            return moves;
        }
        let keys = four_keys(pos.board(), pos.turn());
        if pos.try_make(mv).is_err() {
            return 0;
        }
        let mut longest = 0;
        for (reply, next) in &node.replies {
            if let Ok(reply) = reply.parse()
                && pos.try_make(reply).is_ok()
            {
                longest = longest.max(self.learn(pos, next));
                pos.unmake();
            }
        }
        pos.unmake();
        for key in keys {
            self.put(key, longest + 1);
        }
        longest + 1
    }
}

/// Khóa của thế này, của thế soi gương, và của hai thế đó khi đổi màu.
fn four_keys(board: &Board, turn: Color) -> Vec<u64> {
    let swapped: Board = std::array::from_fn(|sq| -board[(9 - sq / 9) * 9 + sq % 9]);
    let other = match turn {
        Color::Red => Color::Black,
        Color::Black => Color::Red,
    };
    let forms = [
        (*board, turn),
        (mirrored(board), turn),
        (swapped, other),
        (mirrored(&swapped), other),
    ];
    let forms = forms.into_iter();
    forms
        .filter_map(|(board, turn)| Some(Position::from_board(board, turn).ok()?.key()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_wins_are_known_in_all_four_forms() {
        let known = Known::bundled();
        let packed = Packed::parse(MINED.lines().next().unwrap()).unwrap();
        let fen = format!("{} w - - 0 1", packed.board);
        let pos = Position::from_fen(&fen).unwrap();
        let keys = four_keys(pos.board(), pos.turn());
        assert_eq!(keys.len(), 4);
        for key in keys {
            assert_eq!(known.moves(key), Some(packed.shortest));
        }
        assert_eq!(known.moves(Position::initial().key()), None);
        assert!(known.len() > 4_000);
    }
}
