//! Luật Cờ tướng của Dịch Trận. Không phụ thuộc đồ họa, mạng hay lưu trữ.
//!
//! ```
//! use dt_rules::{Position, Ruleset};
//!
//! let mut pos = Position::initial();
//! assert_eq!(pos.legal_moves().len(), 44);
//! pos.try_make("h2e2".parse().unwrap()).unwrap();
//! assert_eq!(pos.outcome(Ruleset::CasualV1), None);
//! pos.unmake();
//! assert_eq!(pos, Position::initial());
//! ```

mod co_up;
mod cxa;
#[cfg(test)]
mod diagrams;
mod fen;
mod handicap;
mod judge;
mod movegen;
mod outcome;
mod position;
mod types;
mod wxf;

pub use co_up::{CoUpPosition, DrawError, Drawn, co_up_attacked, co_up_moves};
pub use fen::FenError;
pub use handicap::HandicapError;
pub use outcome::{Outcome, Pace, Reason, Ruleset, Terms, UnknownRuleset, Winner};
pub use position::{IllegalMove, Position, PositionError, ReplayError};
pub use types::{Board, Color, Move, ParseMoveError, Piece, Square, parse_square};
