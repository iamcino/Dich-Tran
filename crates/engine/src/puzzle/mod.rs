//! Giải thế: kho thế, bộ giải, bằng chứng và phần đánh giá lượt giải.
//!
//! Chiều phụ thuộc là điều giữ cho engine không chép đáp án:
//!
//! - [`Forcer`] và [`Graph`] chỉ nhận thế cờ. [`assess`] chỉ nhận `AnalysisJob` của giao ước.
//! - Lời giải nằm ở [`PuzzleSolution`], tệp riêng. Chỉ [`verify`], [`grade`] và
//!   [`Library::study`] đọc nó.
//! - [`verify_win`] và [`verify_hold`] chỉ hỏi `dt-rules`, không gọi bộ giải nào.

mod assess;
mod catalog;
mod digest;
mod force;
mod guided;
mod hold;
mod library;
mod pack;
mod proof;
mod rate;
mod titles;

pub(crate) use assess::replay;
pub use assess::*;
pub(crate) use catalog::rules_move;
pub use catalog::*;
pub use digest::digest;
pub(crate) use digest::sha256_hex;
pub use force::{Force, Forcer};
pub use guided::Guide;
pub use hold::{Graph, Worth};
pub use library::{Library, Study};
pub use pack::{BookPuzzle, Packed};
pub use proof::{
    AGAIN, HoldTable, ProofError, WinNode, WinSummary, needs_ruling, verify_by_playing,
    verify_hold, verify_win,
};
pub use rate::rate;

use std::time::Instant;

use crate::CancelToken;

/// Ngân sách của một việc giải: số nút, hạn chót nếu có, và cờ hủy.
///
/// Khi hạn chót không chạm tới thì cùng đầu vào luôn cho cùng kết luận.
#[derive(Debug)]
pub struct Work {
    left: u64,
    used: u64,
    deadline: Option<Instant>,
    cancel: CancelToken,
    stopped: bool,
}

impl Work {
    pub fn new(nodes: u64, cancel: CancelToken) -> Self {
        Self {
            left: nodes,
            used: 0,
            deadline: None,
            cancel,
            stopped: false,
        }
    }

    pub fn until(mut self, deadline: Instant) -> Self {
        self.deadline = Some(deadline);
        self
    }

    pub fn used(&self) -> u64 {
        self.used
    }

    /// Đã hết ngân sách hoặc bị hủy.
    pub fn stopped(&self) -> bool {
        self.stopped
    }

    /// Ghi một nút. `false` khi phải dừng, và từ đó luôn là `false`.
    fn step(&mut self) -> bool {
        let late = self.used.is_multiple_of(256)
            && self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline);
        if self.stopped || self.left == 0 || late || self.cancel.is_cancelled() {
            self.stopped = true;
            return false;
        }
        self.left -= 1;
        self.used += 1;
        true
    }
}
