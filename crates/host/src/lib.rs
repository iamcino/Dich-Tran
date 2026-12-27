//! Phần Host của Dịch Trận: nhận lệnh, kiểm luật, tính giờ và lưu ván.
#![forbid(unsafe_code)]

mod clock;
mod game;
mod host;

pub use clock::{Clock, ClockError, SavedClock, TimeControl, REASON_TIMEOUT};
pub use game::{Change, Event, Setup, REASON_AGREEMENT, REASON_RESIGN};
pub use host::{Host, HostError, MatchState, Summary};
