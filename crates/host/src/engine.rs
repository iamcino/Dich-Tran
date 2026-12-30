//! Ghế máy: danh tính do Host cấp, việc tìm nước và giới hạn của nó.

use std::{
    num::{NonZeroU16, NonZeroU64},
    time::{Duration, Instant},
};

use dt_engine::{
    gentle::{Manner, Rating, Scale, Strength},
    CancelToken, EngineJob, Level, Model,
};
use dt_protocol::{EngineRequest, ErrorCode, Id, Limits, Side, Status};
use dt_rules::{Pace, Terms};
use serde::{Deserialize, Serialize};

use crate::{
    clock::{opposite, SavedClock},
    game::{Game, Setup},
    host::HostError,
};

/// Danh tính của ghế máy. Chỉ Host dùng được, người chơi không đăng ký được.
pub const ENGINE_ID: &str = "cino-engine";

/// Ghế do máy cầm, cố định từ lúc tạo ván.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineSeat {
    pub side: Side,
    pub level: Level,
}

/// Ghế máy như ghi trong tệp ván: thêm sức mà máy dùng trong ván đó.
///
/// Sức chốt lúc tạo ván và không đổi giữa ván. Ván tạo từ trước khi có cách chỉnh thì không ghi
/// sức, và máy vẫn đánh ở đúng mức cũ.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Chair {
    pub side: Side,
    pub level: Level,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength: Option<Strength>,
}

impl Chair {
    /// Ghế cho ván mới, với sức hợp người chơi có `rating`.
    pub fn new(scale: Scale, seat: EngineSeat, rating: Rating) -> Self {
        Self {
            strength: Some(scale.machine(seat.level, rating)),
            ..Self::fixed(seat)
        }
    }

    /// Ghế không chỉnh sức, như khi giải thế.
    pub fn fixed(seat: EngineSeat) -> Self {
        Self {
            side: seat.side,
            level: seat.level,
            strength: None,
        }
    }

    pub fn seat(self) -> EngineSeat {
        EngineSeat {
            side: self.side,
            level: self.level,
        }
    }

    /// Sức để tính điểm người chơi. Ván cũ thì lấy sức đo được của mức cũ.
    pub fn strength(self, scale: Scale) -> Strength {
        self.strength.unwrap_or(match self.level {
            Level::Easy => scale.old_easy,
            Level::Medium | Level::Auto => scale.old_medium,
            Level::Hard | Level::Master => scale.full(),
        })
    }

    /// Cách nương tay, hoặc `None` khi máy dùng hết sức hoặc là ván cũ.
    pub fn manner(self, scale: Scale) -> Option<Manner> {
        self.strength.and_then(|strength| scale.manner(strength))
    }

    /// Máy đang dùng hết sức.
    pub fn full(self, scale: Scale) -> bool {
        match self.strength {
            Some(_) => self.manner(scale).is_none(),
            None => matches!(self.level, Level::Hard | Level::Master),
        }
    }

    /// Mức có giới hạn thời gian hợp với sức đang dùng. Máy đang nương tay thì nghĩ nhiều nhất hai
    /// giây, vì số nút mới quyết định sức của nó.
    pub fn pace(self, scale: Scale) -> Level {
        match (self.strength, self.full(scale)) {
            (Some(_), true) => Level::Master,
            (Some(_), false) => Level::Medium,
            (None, _) => self.level,
        }
    }
}

/// Bối cảnh luật thật của ván, đi kèm snapshot v1 khi giao cho engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RuleContext {
    /// `standard` hoặc `rapid`.
    pub pace: &'static str,
    /// Bản cài luật lúc tạo ván.
    pub rule_edition: u32,
}

impl From<Terms> for RuleContext {
    fn from(terms: Terms) -> Self {
        Self {
            pace: match terms.pace {
                Pace::Standard => "standard",
                Pace::Rapid => "rapid",
            },
            rule_edition: terms.edition,
        }
    }
}

pub(crate) fn identity() -> Id {
    Id::try_from(ENGINE_ID.to_owned()).expect("danh tính cố định hợp lệ")
}

pub(crate) fn holder(setup: &Setup, side: Side) -> &Id {
    match side {
        Side::Red => &setup.red,
        Side::Black => &setup.black,
    }
}

/// Đặt danh tính của máy vào ghế của nó và bảo đảm ghế kia là người.
pub(crate) fn seat(mut setup: Setup, engine: Option<EngineSeat>) -> Result<Setup, String> {
    take_seat([&mut setup.red, &mut setup.black], engine)?;
    Ok(setup)
}

/// Như [`seat`], với danh tính ghế Đỏ rồi ghế Đen.
pub(crate) fn take_seat(seats: [&mut Id; 2], engine: Option<EngineSeat>) -> Result<(), String> {
    for (side, holder) in [Side::Red, Side::Black].into_iter().zip(seats) {
        if engine.is_some_and(|engine| engine.side == side) {
            *holder = identity();
        } else if holder.as_str() == ENGINE_ID {
            return Err(format!("danh tính {ENGINE_ID:?} chỉ dành cho ghế máy"));
        }
    }
    Ok(())
}

/// Bên mà `who` được xin gợi ý: ghế của chính mình, khi không có người khác ngồi đối diện.
pub(crate) fn own_side(game: &Game, who: &Id, engine: Option<EngineSeat>) -> Option<Side> {
    let turn = game.turn();
    let own = if game.holds(who, turn) {
        turn
    } else {
        opposite(turn)
    };
    let alone =
        game.holds(who, opposite(own)) || engine.is_some_and(|seat| seat.side == opposite(own));
    (game.holds(who, own) && alone).then_some(own)
}

/// Ván đang chạy và đến lượt `side`.
pub(crate) fn ready(game: &Game, side: Side) -> Result<(), HostError> {
    may_think(game.status(), game.turn(), side)
}

/// Như [`ready`], cho cả ván cờ úp.
pub(crate) fn may_think(status: Status, turn: Side, side: Side) -> Result<(), HostError> {
    let refused = match status {
        Status::Paused => ErrorCode::Paused,
        Status::Finished => ErrorCode::Finished,
        Status::Active if turn != side => ErrorCode::WrongTurn,
        Status::Active => return Ok(()),
    };
    Err(HostError::Refused(refused))
}

/// Yêu cầu tìm cho bên đang đến lượt, theo mức chơi và số giờ còn lại.
pub(crate) fn job(
    game: &Game,
    level: Level,
    model: &Model,
    threads: NonZeroU16,
    now: Instant,
) -> Result<EngineJob, HostError> {
    let state = game.snapshot();
    let limits = level.limits();
    let most = limits.time.unwrap_or(Duration::from_secs(5));
    let time = time_for(most, game.saved_clock(now));
    let time_ms = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
    let one = NonZeroU64::MIN;
    Ok(EngineJob {
        request: EngineRequest::Search {
            search_id: search_id()?,
            match_id: state.match_id.clone(),
            rev: state.rev,
            state: Box::new(state),
            limits: Limits {
                time_ms: NonZeroU64::new(time_ms).unwrap_or(one),
                nodes: NonZeroU64::new(limits.nodes).unwrap_or(one),
                threads,
            },
            model: Id::try_from(model.id().to_owned()).expect("mã model hợp lệ"),
        },
        terms: game.terms(),
        model: model.clone(),
        cunning: false,
        manner: None,
        cancel: CancelToken::default(),
    })
}

/// Số luồng cho ghế máy. Máy dùng hết sức (`full`) thì nghĩ hết giờ, nên thêm luồng là mạnh hơn.
/// Máy nương tay phải ra cùng nước trên mọi máy tính, nên luôn một luồng.
///
/// Trên máy người chơi thì chỉ bản Windows dùng nhiều nhân. Máy chủ web đặt [`SERVER_CORES`].
pub(crate) fn threads(full: bool) -> NonZeroU16 {
    if !full {
        return NonZeroU16::MIN;
    }
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    match std::env::var(SERVER_CORES)
        .ok()
        .and_then(|n| n.parse().ok())
    {
        Some(most) => half_of_cores(cores, most),
        None if cfg!(windows) => share_of_cores(cores),
        None => NonZeroU16::MIN,
    }
}

/// Biến môi trường do `web-full/gateway.mjs` đặt: ghế máy được dùng nhiều nhất chừng này nhân.
const SERVER_CORES: &str = "DT_ENGINE_CORES";

/// Máy chủ còn phải trả lời nhiều người cùng lúc, nên một ván không dùng quá nửa số nhân.
fn half_of_cores(cores: usize, most: usize) -> NonZeroU16 {
    let used = (cores / 2).min(most).min(8);
    NonZeroU16::new(used as u16).unwrap_or(NonZeroU16::MIN)
}

/// Luôn chừa ít nhất một nhân cho phần còn lại của máy. Máy nhiều nhân thường đếm gấp đôi số nhân
/// thật, nên chỉ dùng một nửa.
fn share_of_cores(cores: usize) -> NonZeroU16 {
    let used = match cores {
        0..=4 => cores.saturating_sub(1),
        _ => (cores / 2).min(8),
    };
    NonZeroU16::new(used as u16).unwrap_or(NonZeroU16::MIN)
}

/// Bản engine ngồi ghế máy. Ván cũ ở mức Dễ và Vừa giữ engine gốc như lúc tạo. Gợi ý không qua
/// đây, nên luôn dùng bản của ván.
pub(crate) fn opponent(chair: Chair, model: &Model) -> Model {
    match chair.strength.is_some() || chair.full(Scale::COMMON) {
        true => model.clone(),
        false => Model::default(),
    }
}

/// Thời gian nghĩ một nước: nhiều nhất `most`, và không quá phần giờ còn lại.
pub(crate) fn time_for(most: Duration, clock: Option<SavedClock>) -> Duration {
    clock.map_or(most, |clock| most.min(share_of_clock(clock)))
}

/// Phần giờ dùng cho một nước, chừa lại đủ cho khoảng ba mươi nước nữa.
fn share_of_clock(clock: SavedClock) -> Duration {
    let left = match clock.turn {
        Side::Red => clock.red_ms,
        Side::Black => clock.black_ms,
    };
    let bonus = u64::from(clock.control.increment_s) * 1000;
    Duration::from_millis((left / 30 + bonus * 3 / 4).min(left / 3))
}

/// Mã này cũng là `request_id` của nước máy đi, nên không được trùng cả sau khi mở lại tệp.
pub(crate) fn search_id() -> Result<Id, HostError> {
    fresh_id("search")
}

/// Mã mới, không trùng cả sau khi mở lại tệp.
pub(crate) fn fresh_id(kind: &str) -> Result<Id, HostError> {
    let random = getrandom::u64().map_err(|e| HostError::Random(e.to_string()))?;
    Ok(Id::try_from(format!("{kind}-{random:016x}")).expect("mã sinh ra luôn hợp lệ"))
}

/// Các lần tìm đang chờ của một ván. Bỏ một lần tìm là hủy nó.
#[derive(Default)]
pub(crate) struct Searches {
    play: Option<Search>,
    hint: Option<Search>,
}

struct Search {
    request: EngineRequest,
    cancel: CancelToken,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

impl Search {
    fn new(job: &EngineJob) -> Self {
        Self {
            request: job.request.clone(),
            cancel: job.cancel.clone(),
        }
    }
}

impl Searches {
    pub fn play(&mut self, job: &EngineJob) {
        self.play = Some(Search::new(job));
    }

    pub fn hint(&mut self, job: &EngineJob) {
        self.hint = Some(Search::new(job));
    }

    /// Lần tìm được phép ghi nước. Gợi ý không bao giờ ở đây.
    pub fn playing(&self) -> Option<&EngineRequest> {
        self.play.as_ref().map(|search| &search.request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::TimeControl;

    #[test]
    fn leaves_a_core_for_the_rest_of_the_machine() {
        let used = [0, 1, 2, 3, 4, 6, 8, 16, 64].map(|n| share_of_cores(n).get());
        assert_eq!(used, [1, 1, 1, 2, 3, 3, 4, 8, 8]);
        assert_eq!(threads(false).get(), 1);
        let used = [0, 1, 2, 3, 4, 8, 64].map(|n| half_of_cores(n, 8).get());
        assert_eq!(used, [1, 1, 1, 1, 2, 4, 8]);
        assert_eq!(half_of_cores(16, 3).get(), 3);
        assert_eq!(half_of_cores(16, 0).get(), 1);
    }

    #[test]
    fn never_spends_more_than_the_clock_allows() {
        for (control, left, most) in [
            (TimeControl::BLITZ, 300_000, 12_250),
            (TimeControl::BLITZ, 3_000, 1_000),
            (TimeControl::BLITZ, 2, 0),
            (TimeControl::STANDARD, 3_600_000, 142_500),
        ] {
            let clock = SavedClock {
                control,
                red_ms: 1,
                black_ms: left,
                turn: Side::Black,
            };
            assert_eq!(share_of_clock(clock), Duration::from_millis(most));
        }
    }
}
