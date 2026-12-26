//! Host cục bộ của Dịch Trận: luật, đồng hồ, quyền, rev và giao dịch.
#![forbid(unsafe_code)]

mod actor;
mod clock;
mod game;

pub use clock::{Clock, ClockError, SavedClock, TimeControl, REASON_TIMEOUT};

pub use actor::MatchActor;
pub use game::{
    Event, HostError, Journal, JournalEntry, MatchHost, MemoryJournal, RecordedReceipt, Seat,
};
