use std::{fmt, str::FromStr};

use crate::{
    cxa,
    judge::{Ply, in_check},
    position::Position,
    types::Color,
    wxf,
};

/// Bộ luật xét kết thúc ván.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Ruleset {
    /// Hết nước là thua, lặp ba lần hoặc 120 lượt không bắt quân là hòa.
    CasualV1,
    /// Luật WXF 2018, có phân xử chiếu dai và đuổi dai.
    Wxf2018,
    /// Luật Trung Quốc (CXA) 2020, cờ tiêu chuẩn.
    Cxa2020,
}

impl Ruleset {
    /// Mã ghi trong trường `ruleset` của giao ước.
    pub fn as_str(self) -> &'static str {
        match self {
            Ruleset::CasualV1 => "casual-v1",
            Ruleset::Wxf2018 => "wxf-2018",
            Ruleset::Cxa2020 => "cxa-2020",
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
            "wxf-2018" => Ok(Ruleset::Wxf2018),
            "cxa-2020" => Ok(Ruleset::Cxa2020),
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
    /// Lặp thế đủ số lần mà không bên nào phải đổi nước.
    Repetition,
    /// Đủ số lượt liên tiếp không bắt quân.
    NoCapture,
    /// Bên thua chiếu dai.
    PerpetualCheck,
    /// Bên thua đuổi dai, kể cả khi xen với chiếu hoặc dọa chiếu hết.
    PerpetualChase,
}

impl Reason {
    /// Chuỗi đề xuất cho trường `reason`. Giao ước v1 chưa chốt danh sách này.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Checkmate => "checkmate",
            Reason::NoMoves => "no_moves",
            Reason::Repetition => "repetition",
            Reason::NoCapture => "no_capture",
            Reason::PerpetualCheck => "perpetual_check",
            Reason::PerpetualChase => "perpetual_chase",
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
        if self.legal_moves().is_empty() {
            let reason = if self.in_check() {
                Reason::Checkmate
            } else {
                Reason::NoMoves
            };
            return Some(Outcome::loss(self.turn(), reason));
        }
        match ruleset {
            Ruleset::CasualV1 => {
                if self.repetitions() >= 3 {
                    Some(Outcome::draw(Reason::Repetition))
                } else if self.quiet_plies() >= 120 {
                    Some(Outcome::draw(Reason::NoCapture))
                } else {
                    None
                }
            }
            Ruleset::Wxf2018 => self
                .repetition_outcome(4, wxf::offender)
                .or_else(|| self.natural_limit(50)),
            // 23.5.1: chiếu dai một phía thua ngay ở lần thứ ba. 23.5.2: các
            // trường hợp khác còn được đi tiếp để đổi nước.
            Ruleset::Cxa2020 => self
                .perpetual_loss(3, perpetual_checker)
                .or_else(|| self.repetition_outcome(4, cxa::offender))
                .or_else(|| self.natural_limit(60)),
        }
    }

    /// Bên phạm luật suốt các vòng nối `times` lần xuất hiện gần nhất của thế
    /// hiện tại thì thua.
    fn perpetual_loss(
        &self,
        times: usize,
        offender: fn(&[Ply]) -> Option<Color>,
    ) -> Option<Outcome> {
        let cycles = self.plies_since_repetition(times - 1)?;
        let loser = offender(&cycles)?;
        let reason = if always_checks(&cycles, loser) {
            Reason::PerpetualCheck
        } else {
            Reason::PerpetualChase
        };
        Some(Outcome::loss(loser, reason))
    }

    /// Phân xử khi thế hiện tại đã xuất hiện ít nhất `times` lần: có bên phạm
    /// luật suốt thì thua, không thì hòa. Nếu vòng cuối mới bắt đầu phạm luật
    /// thì chưa xử, để một nước nhàn đi trước không xóa được lỗi.
    fn repetition_outcome(
        &self,
        times: usize,
        offender: fn(&[Ply]) -> Option<Color>,
    ) -> Option<Outcome> {
        if self.repetitions() < times {
            return None;
        }
        self.perpetual_loss(times, offender).or_else(|| {
            let last = self.plies_since_repetition(1)?;
            offender(&last)
                .is_none()
                .then(|| Outcome::draw(Reason::Repetition))
        })
    }

    /// WXF điều 8, CXA 4.2.4 và 22.2: `rounds` hiệp không bắt quân thì một bên
    /// xin hòa được, nhưng nước chiếu của chính bên xin chỉ tính tối đa 10. Máy
    /// xử hòa ngay khi có một bên đủ điều kiện.
    fn natural_limit(&self, rounds: usize) -> Option<Outcome> {
        const MAX_CHECKS: usize = 10;
        let quiet = self.quiet_plies() as usize;
        if quiet < 2 * rounds {
            return None;
        }
        let mut checks = [0; 2];
        for ply in self.last_plies(quiet) {
            checks[ply.mover as usize] += usize::from(gives_check(&ply));
        }
        let excess = checks[0].min(checks[1]).saturating_sub(MAX_CHECKS);
        (quiet / 2 >= rounds + excess).then(|| Outcome::draw(Reason::NoCapture))
    }
}

impl Outcome {
    fn draw(reason: Reason) -> Self {
        Self {
            winner: Winner::Draw,
            reason,
        }
    }

    fn loss(loser: Color, reason: Reason) -> Self {
        let winner = match loser {
            Color::Red => Winner::Black,
            Color::Black => Winner::Red,
        };
        Self { winner, reason }
    }
}

fn gives_check(ply: &Ply) -> bool {
    in_check(&ply.after, ply.mover.opposite())
}

fn always_checks(cycle: &[Ply], side: Color) -> bool {
    cycle
        .iter()
        .filter(|ply| ply.mover == side)
        .all(gives_check)
}

/// Bên chiếu dai khi bên kia không chiếu dai.
fn perpetual_checker(cycle: &[Ply]) -> Option<Color> {
    match [Color::Red, Color::Black].map(|side| always_checks(cycle, side)) {
        [true, false] => Some(Color::Red),
        [false, true] => Some(Color::Black),
        _ => None,
    }
}
