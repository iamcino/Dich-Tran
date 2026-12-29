//! Đánh vừa sức người chơi.
//!
//! Bản này vẫn là engine đầy đủ, chỉ nghĩ ít hơn và thỉnh thoảng lơ là như người: có nước chỉ nhìn
//! một tới vài lượt rồi đi luôn. Nước lơ là vẫn phải có lý và không mất quá một mức cho phép, nên
//! máy không bao giờ cho không quân hay tự dâng ván đang thắng; nó chỉ để lại cơ hội mà người chơi
//! tìm ra được.
//!
//! Sức tính bằng điểm luyện tập tại máy này. Các mốc đo bằng tự đấu, 400 điểm là chừng 10 thắng 1
//! thua, và không phải Elo thi đấu.

use std::time::Duration;

use dt_rules::{Position, Terms};

use crate::search::{CancelToken, Finish, Limits, MATE_BOUND, Options, Report, Searcher};

/// Một mức sức, từ [`Strength::LEAST`] tới [`Strength::FULL`].
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct Strength(u16);

/// Cách đánh ở một mức sức.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Manner {
    pub nodes: u64,
    /// Phần nghìn số nước đi lơ là.
    pub lapse: u32,
    /// Nước lơ là nhìn nhiều nhất chừng này phần trăm lượt, ít nhất một lượt.
    pub glance: u32,
    /// Phần nghìn số nước lơ là có tính hết chuỗi đổi quân. Người mới thì hay quên.
    pub trades: u32,
    /// Phần nghìn số nước lơ là đi theo ý thích, không tính lượt nào. Chỉ có ở mức cho người mới.
    pub whim: u32,
    /// Nước lơ là mất nhiều nhất chừng này điểm.
    pub slack: i32,
}

impl Manner {
    /// Cách đánh theo nấc `x`, tính bằng phần trăm nấc. Từ nấc 4, mỗi nấc nghĩ gấp đôi nấc dưới và
    /// bớt lơ là. Bốn nấc đầu dành cho người mới biết đi quân.
    pub fn at(x: u32) -> Self {
        let (x, low) = (x.saturating_sub(LOW), LOW.saturating_sub(x));
        let whole = 64u64 << (x / 100).min(20);
        Self {
            nodes: whole + whole * u64::from(x % 100) / 100,
            lapse: 700u32.saturating_sub(x * 6 / 10) + low * 5 / 8,
            glance: 100 + x / 3,
            trades: (x * 5 / 3).min(1000),
            whim: low * 2,
            slack: (500 - x as i32 * 3 / 10).max(100) + low as i32,
        }
    }
}

const LOW: u32 = 400;

/// Điểm sức ở nấc 0, 200, 400, …
const KNOTS: [u16; 11] = [0, 590, 930, 1310, 1770, 2130, 2400, 2680, 2890, 3080, 3250];
const STEP: u32 = 200;

impl Strength {
    pub const LEAST: Self = Self(KNOTS[0]);
    /// Từ đây trở lên là engine dùng hết sức.
    pub const FULL: Self = Self(KNOTS[KNOTS.len() - 1]);

    /// Mức Dễ và Vừa của các bản trước.
    pub const OLD_EASY: Self = Self(1_000);
    pub const OLD_MEDIUM: Self = Self(1_650);

    pub fn new(points: i32) -> Self {
        Self(points.clamp(i32::from(Self::LEAST.0), i32::from(Self::FULL.0)) as u16)
    }

    pub fn points(self) -> i32 {
        i32::from(self.0)
    }

    /// Cách đánh ở mức này, hoặc `None` khi dùng hết sức.
    pub fn manner(self) -> Option<Manner> {
        let above = KNOTS.iter().position(|&knot| knot > self.0)?;
        let low = above.saturating_sub(1);
        let (from, to) = (u32::from(KNOTS[low]), u32::from(KNOTS[above]));
        let part = u32::from(self.0).saturating_sub(from) * STEP / (to - from).max(1);
        Some(Manner::at(low as u32 * STEP + part))
    }
}

/// Điểm luyện tập của một người trước máy, tính từ các ván đã xong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    points: f64,
    games: u32,
    /// Số ván liền nhau cùng thắng (dương) hoặc cùng thua (âm).
    streak: i32,
}

impl Default for Rating {
    fn default() -> Self {
        Self::from_points(START)
    }
}

impl Rating {
    /// Điểm ban đầu, khi chưa có ván nào.
    pub fn from_points(points: i32) -> Self {
        Self {
            points: f64::from(points),
            games: 0,
            streak: 0,
        }
    }

    pub fn points(self) -> i32 {
        self.points.round() as i32
    }

    pub fn games(self) -> u32 {
        self.games
    }

    /// Điểm sau một ván với máy ở mức `rival`. `half` là số nửa điểm người chơi được: 0, 1 hoặc 2.
    ///
    /// Những ván đầu đổi nhiều để mau tìm đúng sức. Về sau đổi chậm, trừ khi thắng hay thua liền
    /// nhiều ván hơn hẳn mức bình thường.
    #[must_use]
    pub fn after(self, rival: Strength, half: u32) -> Self {
        let expected = share(self.points - f64::from(rival.points()));
        let streak = match half {
            2 => self.streak.max(0) + 1,
            0 => self.streak.min(0) - 1,
            _ => 0,
        };
        // Chuỗi thắng hay thua khó xảy ra nếu điểm đang đúng, thì điểm đang sai xa.
        let likely = if streak > 0 { expected } else { 1.0 - expected };
        let hurry = match likely.powi(streak.abs()) {
            ..0.03 => 4.0,
            ..0.1 => 2.0,
            _ => 1.0,
        };
        let step = STEADY * hurry + QUICK / f64::from(self.games + 1);
        let change = step * (f64::from(half) / 2.0 - expected);
        let most = f64::from(Strength::FULL.points()) + 300.0;
        Self {
            points: (self.points + change.clamp(-LEAP, LEAP))
                .clamp(f64::from(Strength::LEAST.points()) - 300.0, most),
            games: self.games + 1,
            streak,
        }
    }
}

const START: i32 = 800;
/// Độ nhạy khi đã quen: thắng một ván ngang sức thì được nửa chừng này điểm.
const STEADY: f64 = 48.0;
/// Phần thêm của ván đầu, chia dần theo số ván.
const QUICK: f64 = 900.0;
/// Một ván đổi nhiều nhất chừng này điểm.
const LEAP: f64 = 250.0;

/// Phần điểm mong đợi khi hơn đối thủ `gap` điểm.
fn share(gap: f64) -> f64 {
    1.0 / (1.0 + 10f64.powf(-gap / 400.0))
}

/// Sức máy để người có `rating` được chừng `wanted` phần trăm số điểm.
pub fn rival(rating: Rating, wanted: u32) -> Strength {
    let part = f64::from(wanted.clamp(1, 99)) / 100.0;
    Strength::new((rating.points - 400.0 * (part / (1.0 - part)).log10()).round() as i32)
}

/// Một nước ở thế `pos`. `luck` quyết định có lơ là hay không, nên đi lại thì vẫn ra nước cũ.
#[allow(clippy::too_many_arguments)]
pub fn choose(
    searcher: &mut Searcher,
    glancer: &mut Searcher,
    pos: &Position,
    terms: Terms,
    manner: Manner,
    time: Option<Duration>,
    options: Options,
    luck: u64,
    cancel: &CancelToken,
    on_depth: impl FnMut(&Report),
) -> Finish {
    let limits = Limits {
        nodes: manner.nodes,
        time,
        ..Limits::default()
    };
    let finish = searcher.search(pos, terms, limits, options, cancel, on_depth);
    let Finish::Best { mv, report } = finish else {
        return finish;
    };
    if luck % 1000 >= u64::from(manner.lapse) || report.value.abs() >= MATE_BOUND {
        return Finish::Best { mv, report };
    }
    let depth = 1 + (luck / 1_000 % u64::from(manner.glance)) as u32 / 100;
    let glance = Options {
        quiescence: luck / 1_000_000 % 1_000 < u64::from(manner.trades),
        ..Options::FIRST
    };
    let look = Limits {
        depth,
        nodes: 20_000,
        time,
        threads: 1,
    };
    let natural = if luck / 1_000_000_000 % 1_000 < u64::from(manner.whim) {
        let moves = pos.legal_moves();
        moves[(luck % 9_973) as usize % moves.len()]
    } else {
        match glancer.search(pos, terms, look, glance, cancel, |_| {}) {
            Finish::Best { mv, .. } => mv,
            _ => return Finish::Best { mv, report },
        }
    };
    if natural == mv {
        return Finish::Best { mv, report };
    }
    let check = Limits {
        nodes: manner.nodes.max(2_000),
        ..limits
    };
    match glancer.search_move(pos, terms, natural, check, options, cancel, |_| {}) {
        Finish::Best { report: after, .. } if after.value >= report.value - manner.slack => {
            Finish::Best {
                mv: natural,
                report: Report {
                    pv: vec![natural],
                    ..after
                },
            }
        }
        Finish::Cancelled => Finish::Cancelled,
        _ => Finish::Best { mv, report },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_the_player() {
        // Người chơi thắng đúng theo sức 1.300: máy phải tự về mức để họ được 60%.
        let mut rating = Rating::default();
        let mut seed = 7u64;
        let (mut got, mut games) = (0, 0);
        for game in 0..400 {
            let machine = rival(rating, 60);
            seed = seed.wrapping_mul(0x5851_f42d_4c95_7f2d).wrapping_add(11);
            let won = ((seed >> 40) % 1000) as f64 / 1000.0;
            let half = 2 * u32::from(won < share(1300.0 - f64::from(machine.points())));
            rating = rating.after(machine, half);
            if game >= 50 {
                (got, games) = (got + half, games + 2);
            }
        }
        let percent = got * 100 / games;
        assert!((55..=65).contains(&percent), "{percent}%");
        assert!((1150..=1450).contains(&rating.points()), "{rating:?}");
        assert_eq!(rating.games(), 400);
    }

    #[test]
    fn grows_with_strength() {
        let manners: Vec<_> = (0..=Strength::FULL.points())
            .step_by(20)
            .map_while(|points| Strength::new(points).manner())
            .collect();
        assert!(manners.len() > 20);
        for pair in manners.windows(2) {
            assert!(pair[0].nodes <= pair[1].nodes);
            assert!(pair[0].lapse >= pair[1].lapse && pair[0].slack >= pair[1].slack);
            assert!(
                pair[0].whim >= pair[1].whim
                    && pair[0].glance <= pair[1].glance
                    && pair[0].trades <= pair[1].trades
            );
        }
        assert_eq!(Strength::FULL.manner(), None);
        assert_eq!(Strength::new(i32::MAX), Strength::FULL);
        assert_eq!(Strength::new(-5), Strength::LEAST);
    }
}
