//! Phần Host của Dịch Trận. Hiện chỉ có đồng hồ cho cờ tiêu chuẩn, cờ nhanh và cờ chớp.
#![forbid(unsafe_code)]

mod clock;

pub use clock::{Clock, ClockError, SavedClock, TimeControl, REASON_TIMEOUT};
