//! Engine tự học: xem lại mọi ván đã xong, tự đấu, luyện mạng, rồi chỉ thay mạng khi bản mới thắng bản cũ rõ ràng.
//!
//! Chạy hoàn toàn trên máy, không mạng. Cùng hạt giống và cấu hình thì ra cùng dữ liệu và mạng.

mod arena;
mod fit;
mod games;
mod puzzles;
mod round;
mod store;

pub use arena::{Match, Verdict, compare};
pub use fit::{Fit, Recipe, fit};
pub use games::{Played, Sample, opening, random, self_play, start};
pub use round::{LearnError, Learner, Outcome, Plan, Step};
pub use store::{Manifest, ModelStore};

/// Điểm vật chất và vị trí của quân `cell` ở ô `sq`, dương nghiêng Đỏ. Mạng học phần chênh so với
/// tổng các điểm này.
pub fn cell_value(cell: i8, sq: usize) -> i32 {
    crate::eval::cell_score(cell, sq)
}

#[cfg(feature = "peek")]
mod peek;
#[cfg(feature = "peek")]
pub(crate) use peek::note;
#[cfg(feature = "peek")]
pub use peek::{peek, peeked};
