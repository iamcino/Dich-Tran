//! Phần Host của Dịch Trận: nhận lệnh, kiểm luật, tính giờ và lưu ván.
#![forbid(unsafe_code)]

mod clock;
mod co_up;
mod engine;
mod game;
mod host;
mod profile;
mod puzzle;
mod review;
mod start;
mod upgrade;

pub use clock::{Clock, ClockError, SavedClock, TimeControl, REASON_TIMEOUT};
pub use co_up::{CoUpSetup, CoUpState, CoUpSummary};
pub use engine::{EngineSeat, RuleContext, ENGINE_ID};
pub use game::{Change, Event, Setup, REASON_AGREEMENT, REASON_RESIGN};
pub use host::{Host, HostError, MatchState, Summary};
pub use puzzle::{Assessment, AttemptReply, AttemptSummary};
pub use start::Start;
pub use upgrade::{AutoUpgrade, UpgradeEvent};
