//! Engine cờ úp, bộ luật `co-up-v1`.
//!
//! Engine ngồi một ghế và chỉ thấy đúng những gì ghế đó được thấy: [`View`] dựng từ ảnh trạng thái
//! đã lọc cho ghế. Quân chưa lật được tính theo xác suất từ số quân còn chưa rõ.

pub mod arena;
mod eval;
mod job;
pub mod net;
mod play;
mod search;
mod view;

pub use eval::Weights;
pub(crate) use job::Task;
pub use job::{Job, MODEL};
pub use play::Player;
pub use search::{Best, Knobs, Searcher, WIN, change};
pub use view::View;
