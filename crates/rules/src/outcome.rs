use std::{fmt, str::FromStr};

use crate::{position::Position, types::Color};

/// Bộ luật xét kết thúc ván. Luật chiếu dai và đuổi dai sẽ là một mã khác.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ruleset {
    /// Hết nước là thua, lặp ba lần hoặc 120 lượt không bắt quân là hòa.
    CasualV1,
}

impl Ruleset {
    /// Mã ghi trong trường `ruleset` của giao ước.
    pub fn as_str(self) -> &'static str {
        match self {
            Ruleset::CasualV1 => "casual-v1",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnknownRuleset(pub String);

impl fmt::Display for UnknownRuleset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "không hỗ trợ bộ luật {:?}", self.0)
    }
}

impl std::error::Error for UnknownRuleset {}

impl FromStr for Ruleset {
    type Err = UnknownRuleset;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "casual-v1" => Ok(Ruleset::CasualV1),
            _ => Err(UnknownRuleset(s.to_owned())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Winner {
    Red,
    Black,
    Draw,
}

impl Winner {
    pub fn as_str(self) -> &'static str {
        match self {
            Winner::Red => "red",
            Winner::Black => "black",
            Winner::Draw => "draw",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Bị chiếu và hết nước đi.
    Checkmate,
    /// Hết nước đi khi không bị chiếu.
    NoMoves,
    /// Cùng bàn và lượt xuất hiện lần thứ ba.
    Repetition,
    /// 120 lượt liên tiếp không bắt quân.
    NoCapture,
}

impl Reason {
    /// Chuỗi đề xuất cho trường `reason`. Giao ước v1 chưa chốt danh sách này.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Checkmate => "checkmate",
            Reason::NoMoves => "no_moves",
            Reason::Repetition => "repetition",
            Reason::NoCapture => "no_capture",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Outcome {
    pub winner: Winner,
    pub reason: Reason,
}

impl Position {
    /// Kết quả ván tại thế hiện tại theo lịch sử đã đi, `None` khi còn đi tiếp.
    pub fn outcome(&self, ruleset: Ruleset) -> Option<Outcome> {
        let Ruleset::CasualV1 = ruleset;
        if self.legal_moves().is_empty() {
            let winner = match self.turn() {
                Color::Red => Winner::Black,
                Color::Black => Winner::Red,
            };
            let reason = if self.in_check() {
                Reason::Checkmate
            } else {
                Reason::NoMoves
            };
            return Some(Outcome { winner, reason });
        }
        let reason = if self.repetitions() >= 3 {
            Reason::Repetition
        } else if self.quiet_plies() >= 120 {
            Reason::NoCapture
        } else {
            return None;
        };
        Some(Outcome {
            winner: Winner::Draw,
            reason,
        })
    }
}
