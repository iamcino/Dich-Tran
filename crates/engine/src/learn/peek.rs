//! Lấy mẫu những thế mà cách tìm thật sự đem đi chấm, để mạng được học đúng loại thế nó phải chấm.

use std::cell::RefCell;

use super::games::{Sample, random};

struct Peek {
    /// Trung bình cứ chừng này lần chấm thì giữ một thế.
    every: usize,
    below: Box<dyn FnMut(usize) -> usize>,
    seen: Vec<Sample>,
}

thread_local! {
    static PEEK: RefCell<Option<Peek>> = const { RefCell::new(None) };
}

/// Bắt đầu lấy mẫu ở luồng này.
pub fn peek(every: usize, seed: u64) {
    let below = Box::new(random(seed));
    let seen = Vec::new();
    PEEK.set(Some(Peek { every, below, seen }));
}

/// Các thế đã giữ từ lần hỏi trước, kèm điểm tĩnh nhìn từ bên đến lượt.
pub fn peeked() -> Vec<Sample> {
    PEEK.with_borrow_mut(|peek| peek.as_mut().map(|p| std::mem::take(&mut p.seen)))
        .unwrap_or_default()
}

pub(crate) fn note(board: &[i8; 90], red_to_move: bool, score: i32) {
    PEEK.with_borrow_mut(|peek| {
        if let Some(peek) = peek
            && (peek.below)(peek.every) == 0
        {
            peek.seen.push(Sample {
                board: *board,
                red_to_move,
                score: score.clamp(-3_000, 3_000) as i16,
                result: 1,
            });
        }
    });
}
