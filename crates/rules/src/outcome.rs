use std::{fmt, str::FromStr};

use crate::{
    cxa,
    judge::{Ply, in_check},
    position::Position,
    types::{Color, Piece},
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

/// Loại thời gian của ván, vì luật Trung Quốc 2020 có điều riêng cho cờ nhanh.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pace {
    Standard,
    /// CXA 27.2: mỗi bên không quá 15 phút, gồm cả cờ chớp.
    Rapid,
}

/// Mọi điều quyết định cách xử một ván, cố định từ lúc tạo ván.
///
/// Host lấy từ ván đã lưu rồi truyền cho Engine, để hai bên xử giống hệt nhau.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Terms {
    pub ruleset: Ruleset,
    pub pace: Pace,
    /// Bản cài luật, trong khoảng 1..=[`Terms::EDITION`].
    pub edition: u32,
}

impl Terms {
    /// Bản cài luật cho ván mới. Khi đổi cách xử của một `ruleset` thì tăng số này và
    /// giữ cách cũ trong [`Position::outcome_under`], để ván cũ phát lại không đổi.
    /// Bản 2 thêm `early_repetition` và `no_winning_chance`.
    pub const EDITION: u32 = 2;

    /// Luật của ván mới.
    pub fn new(ruleset: Ruleset, pace: Pace) -> Self {
        Self {
            ruleset,
            pace,
            edition: Self::EDITION,
        }
    }

    pub fn is_supported(self) -> bool {
        (1..=Self::EDITION).contains(&self.edition)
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
    /// CXA 4.3: thế lặp quá sớm mà Đỏ không đổi nước.
    EarlyRepetition,
    /// Không bên nào còn quân có thể tấn công.
    NoWinningChance,
}

impl Reason {
    /// Chuỗi của trường `reason` trong giao ước v1.
    pub fn as_str(self) -> &'static str {
        match self {
            Reason::Checkmate => "checkmate",
            Reason::NoMoves => "no_moves",
            Reason::Repetition => "repetition",
            Reason::NoCapture => "no_capture",
            Reason::PerpetualCheck => "perpetual_check",
            Reason::PerpetualChase => "perpetual_chase",
            Reason::EarlyRepetition => "early_repetition",
            Reason::NoWinningChance => "no_winning_chance",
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
    /// Ván cờ nhanh dùng [`Position::outcome_at`].
    pub fn outcome(&self, ruleset: Ruleset) -> Option<Outcome> {
        self.outcome_at(ruleset, Pace::Standard)
    }

    /// Như [`Position::outcome_at`], đúng theo bản cài luật lúc tạo ván.
    pub fn outcome_under(&self, terms: Terms) -> Option<Outcome> {
        let end = self.outcome_at(terms.ruleset, terms.pace)?;
        match end.reason {
            Reason::EarlyRepetition if terms.edition < 2 => Some(Outcome::draw(Reason::Repetition)),
            Reason::NoWinningChance if terms.edition < 2 => None,
            _ => Some(end),
        }
    }

    /// Như [`Position::outcome`], theo loại thời gian của ván.
    pub fn outcome_at(&self, ruleset: Ruleset, pace: Pace) -> Option<Outcome> {
        if !self.has_legal_move() {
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
                .or_else(|| self.long_attack(wxf::offender))
                .or_else(|| self.natural_limit(50, 10))
                .or_else(|| self.no_winning_chance()),
            // 23.5.1: chiếu dai một phía thua ngay ở lần thứ ba. 23.5.2: các
            // trường hợp khác còn được đi tiếp để đổi nước.
            Ruleset::Cxa2020 => self
                .perpetual_loss(3, perpetual_checker)
                .or_else(|| {
                    let outcome = self.repetition_outcome(4, cxa::offender)?;
                    let early = outcome.reason == Reason::Repetition
                        && self.ply() <= Self::EARLY_PLIES
                        && self.from_opening();
                    Some(if early {
                        Outcome::loss(Color::Red, Reason::EarlyRepetition)
                    } else {
                        outcome
                    })
                })
                .or_else(|| self.long_attack(cxa::offender))
                .or_else(|| match pace {
                    Pace::Standard => self.natural_limit(60, 10),
                    // 29.1.1
                    Pace::Rapid => self.natural_limit(50, 8),
                })
                .or_else(|| self.no_winning_chance()),
        }
    }

    /// WXF 3.2.A, CXA 4.2.2. Sách để trọng tài nhận định, máy chỉ xử khi chắc chắn:
    /// hai bên chỉ còn Tướng, Sĩ, Tượng thì không ai chiếu được hay hết nước đi.
    fn no_winning_chance(&self) -> Option<Outcome> {
        let attacks = |&cell: &i8| {
            matches!(
                Piece::from_cell(cell),
                Some((
                    Piece::Horse | Piece::Chariot | Piece::Cannon | Piece::Soldier,
                    _
                ))
            )
        };
        (!self.board().iter().any(attacks)).then(|| Outcome::draw(Reason::NoWinningChance))
    }

    /// Bên phải đổi nước nếu hai bên cứ đi mãi vòng nối lần xuất hiện trước của thế này với lần này.
    /// Trống khi không ai phạm, khi thế chưa lặp, và ở luật thường, nơi lặp là hòa. Để engine thấy trước
    /// phán quyết ngay từ vòng đầu, thay vì đợi thế lặp đủ số lần.
    pub fn loop_offender(&self, ruleset: Ruleset) -> Option<Color> {
        let offender = match ruleset {
            Ruleset::CasualV1 => return None,
            Ruleset::Wxf2018 => wxf::offender,
            Ruleset::Cxa2020 => cxa::offender,
        };
        offender(&self.plies_since_repetition(1)?)
    }

    /// Bên phạm luật suốt các vòng nối `times` lần xuất hiện gần nhất của thế
    /// hiện tại thì thua.
    fn perpetual_loss(
        &self,
        times: usize,
        offender: fn(&[Ply]) -> Option<Color>,
    ) -> Option<Outcome> {
        let cycles = self.plies_since_repetition(times - 1)?;
        Some(Outcome::perpetual(&cycles, offender(&cycles)?))
    }

    /// WXF 17.3.G.IV, CXA 23.4 và 23.5.2.3: một bên tấn công lặp đi lặp lại chín
    /// hiệp trên ba điểm trở lên thì bị xét dù thế chưa lặp đủ, và thua nếu hai
    /// hiệp sau vẫn không có nước nhàn. Chỉ xử thua, vì nếu không ai phạm thì
    /// phải có người yêu cầu trọng tài mới xét hòa.
    fn long_attack(&self, offender: fn(&[Ply]) -> Option<Color>) -> Option<Outcome> {
        const ROUNDS: usize = 9;
        const GRACE: usize = 2;
        const PLIES: usize = 2 * (ROUNDS + GRACE);
        if (self.quiet_plies() as usize) < PLIES {
            return None;
        }
        let targets: Vec<u8> = self
            .moves()
            .skip(self.ply() - PLIES)
            .map(|mv| mv.to())
            .collect();
        // Số lượt chẵn nên bên đi đầu đoạn này cũng là bên đang đến lượt.
        let circles = |side: Color| {
            let first = usize::from(side != self.turn());
            let own: Vec<u8> = targets[first..]
                .iter()
                .copied()
                .step_by(2)
                .take(ROUNDS)
                .collect();
            circles_points(&own)
        };
        if !circles(Color::Red) && !circles(Color::Black) {
            return None;
        }
        let plies = self.last_plies(PLIES);
        let loser = offender(&plies)?;
        circles(loser).then(|| Outcome::perpetual(&plies, loser))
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
    /// xin hòa được, nhưng nước chiếu của chính bên xin chỉ tính tối đa
    /// `max_checks`. Máy xử hòa ngay khi có một bên đủ điều kiện.
    fn natural_limit(&self, rounds: usize, max_checks: usize) -> Option<Outcome> {
        let quiet = self.quiet_plies() as usize;
        if quiet < 2 * rounds {
            return None;
        }
        let mut checks = [0; 2];
        for ply in self.last_plies(quiet) {
            checks[ply.mover as usize] += usize::from(gives_check(&ply));
        }
        let excess = checks[0].min(checks[1]).saturating_sub(max_checks);
        (quiet / 2 >= rounds + excess).then(|| Outcome::draw(Reason::NoCapture))
    }
}

impl Outcome {
    pub(crate) fn draw(reason: Reason) -> Self {
        Self {
            winner: Winner::Draw,
            reason,
        }
    }

    pub(crate) fn loss(loser: Color, reason: Reason) -> Self {
        let winner = match loser {
            Color::Red => Winner::Black,
            Color::Black => Winner::Red,
        };
        Self { winner, reason }
    }

    /// `loser` phạm luật suốt `plies`.
    fn perpetual(plies: &[Ply], loser: Color) -> Self {
        let reason = if always_checks(plies, loser) {
            Reason::PerpetualCheck
        } else {
            Reason::PerpetualChase
        };
        Self::loss(loser, reason)
    }
}

/// Đi vòng quanh ít nhất ba ô, ô nào cũng quay lại. Một đợt tấn công đang tiến
/// triển thì luôn có ô chỉ tới một lần.
fn circles_points(targets: &[u8]) -> bool {
    let visits = |sq| targets.iter().filter(|&&to| to == sq).count();
    let mut points = targets.to_vec();
    points.sort_unstable();
    points.dedup();
    points.len() >= 3 && points.iter().all(|&sq| visits(sq) >= 2)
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
