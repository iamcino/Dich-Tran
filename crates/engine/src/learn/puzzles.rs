//! Học từ thế cờ mà chính engine đã giải.

use dt_protocol::Id;
use dt_rules::{Color, Position};

use super::Sample;
use crate::puzzle::{Packed, Proof, WinNode};

/// Thế sách ghi Đỏ thắng mà chưa bản nào giải được. Chỉ có thế cờ, không có lời giải của sách.
pub(super) const OPEN: &str = include_str!("../../puzzles/book-open.txt");
const BOOK: &str = include_str!("../../puzzles/book-solved.txt");
const MINED: &str = include_str!("../../puzzles/self-play.txt");
/// Điểm của thế đã chứng minh thắng, bằng mức cao nhất của dữ liệu tự đấu.
const WON: i16 = 3_000;
/// Mỗi thế góp nhiều nhất chừng này mẫu, để một cây thắng lớn không lấn các thế khác.
const MOST: usize = 200;

/// Mẫu từ mọi thế đã giải trong chương trình.
pub(super) fn bundled_samples() -> Vec<Sample> {
    let book = BOOK.lines().filter_map(|line| line.rsplit('\t').next());
    book.chain(MINED.lines()).flat_map(proof_samples).collect()
}

/// Mẫu từ một dòng của [`Packed`]: mọi thế trong cây thắng đều đã biết chắc kết quả.
pub(super) fn proof_samples(line: &str) -> Vec<Sample> {
    let read = || {
        let packed = Packed::parse(line)?;
        let pos = Position::from_fen(&format!("{} w - - 0 1", packed.board)).ok()?;
        let id = Id::try_from("hoc".to_owned()).ok()?;
        let Proof::Win { lines, .. } = packed.solution(&id, &id)?.proof else {
            return None;
        };
        Some((pos, lines))
    };
    let mut samples = Vec::new();
    if let Some((mut pos, lines)) = read() {
        for tree in &lines {
            collect(&mut pos, tree, &mut samples);
        }
    }
    samples
}

fn collect(pos: &mut Position, node: &WinNode, samples: &mut Vec<Sample>) {
    let Some(mv) = node.mv.parse().ok().filter(|&mv| pos.is_legal(mv)) else {
        return;
    };
    let calm = pos.board()[usize::from(mv.to())] == 0;
    if calm {
        add(pos, WON, samples);
    }
    pos.make(mv);
    if !node.replies.is_empty() {
        add(pos, -WON, samples);
    }
    for (reply, next) in &node.replies {
        if samples.len() >= MOST {
            break;
        }
        if let Some(reply) = reply.parse().ok().filter(|&mv| pos.is_legal(mv)) {
            pos.make(reply);
            collect(pos, next, samples);
            pos.unmake();
        }
    }
    pos.unmake();
}

/// Như ván tự đấu, thế đang bị chiếu thì điểm tĩnh không nói lên gì.
fn add(pos: &Position, score: i16, samples: &mut Vec<Sample>) {
    if !pos.in_check() {
        samples.push(Sample {
            board: *pos.board(),
            red_to_move: pos.turn() == Color::Red,
            score,
            result: if score > 0 { 2 } else { 0 },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Trong cây thắng của Đỏ, Đỏ đến lượt là thắng và Đen đến lượt là thua.
    #[test]
    fn proven_puzzles_teach_their_result() {
        let samples = bundled_samples();
        assert!(samples.len() > 10_000, "{}", samples.len());
        for sample in &samples {
            assert_eq!(sample.result, if sample.red_to_move { 2 } else { 0 });
            assert_eq!(sample.score > 0, sample.red_to_move);
        }
        for line in MINED.lines().take(20) {
            assert!(proof_samples(line).len() <= MOST + 1);
        }
        assert!(proof_samples("hỏng").is_empty());
    }

    /// Thế nào đã giải thì không còn trong danh sách cần giải.
    #[test]
    fn open_puzzles_are_not_solved_ones() {
        for line in BOOK.lines() {
            let board = Packed::parse(line.rsplit('\t').next().unwrap())
                .unwrap()
                .board;
            assert!(!OPEN.contains(board), "{board}");
        }
        assert!(OPEN.lines().all(|fen| Position::from_fen(fen).is_ok()));
    }
}
