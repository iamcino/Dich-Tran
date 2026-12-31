//! Việc tìm nước cho một ghế trong ván cờ úp, chạy trên luồng của [`crate::Engine`].

use std::time::{Duration, Instant};

use dt_protocol::{EngineEvent, Id, Move, Score, Side, Status, co_up::CoUpSnapshot};
use dt_rules::Color;

use super::{Best, Player, View, WIN};
use crate::{
    CancelToken, JobError, Level, Limits,
    gentle::Manner,
    service::{luck, wire_move},
};

/// Mã `model` trong kết quả của engine cờ úp.
pub const MODEL: &str = "co-up-2";

/// Một yêu cầu tìm. `state` là đúng những gì ghế đó được thấy, nên engine không biết gì hơn một
/// người chơi ngồi chỗ ấy.
#[derive(Clone, Debug)]
pub struct Job {
    pub search_id: Id,
    pub match_id: Id,
    pub rev: u64,
    pub state: Box<CoUpSnapshot>,
    pub limits: Limits,
    /// Đánh vừa sức người chơi. `None` là dùng hết giới hạn.
    pub manner: Option<Manner>,
    /// Đang dùng hết sức với người, nên được gài bẫy.
    pub cunning: bool,
    /// Host giữ một bản để dừng tìm ngay khi ván đổi.
    pub cancel: CancelToken,
}

impl Job {
    /// Giới hạn cho một nước ở mức này, không tính đồng hồ của ván.
    pub fn limits(level: Level) -> Limits {
        let (nodes, ms) = match level {
            Level::Easy => (300, 1_000),
            Level::Medium | Level::Auto => (10_000, 2_000),
            Level::Hard | Level::Master => (u64::MAX, 5_000),
        };
        Limits {
            nodes,
            time: Some(Duration::from_millis(ms)),
            ..Limits::default()
        }
    }
}

/// Yêu cầu đã kiểm tra.
pub(crate) struct Task {
    pub job: Job,
    view: View,
}

impl Task {
    pub fn new(job: Job) -> Result<Self, JobError> {
        let bad = |e: &str| JobError::BadRequest(e.to_owned());
        let state = &job.state;
        state.validate().map_err(bad)?;
        if state.match_id != job.match_id || state.rev != job.rev {
            return Err(bad("không khớp với snapshot"));
        }
        if state.status != Status::Active {
            return Err(bad("ván không đang chạy"));
        }
        let view = View::from_snapshot(state).ok_or_else(|| bad("bàn cờ không khớp lịch sử"))?;
        let turn = match state.turn {
            Side::Red => Color::Red,
            Side::Black => Color::Black,
        };
        if view.turn() != turn {
            return Err(bad("lượt đi không khớp lịch sử"));
        }
        Ok(Self { job, view })
    }

    pub fn run(self, player: &mut Player, emit: &mut dyn FnMut(EngineEvent)) {
        let started = Instant::now();
        let Job {
            search_id,
            match_id,
            rev,
            limits,
            manner,
            cunning,
            cancel,
            ..
        } = self.job;
        let red = i32::from(self.view.turn().sign());
        let model = Id::try_from(MODEL.to_owned()).expect("mã cố định hợp lệ");
        let elapsed = || u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        let line = |best: &Best| -> Vec<Move> { vec![wire_move(best.mv)] };
        let on_depth = |best: &Best| {
            emit(EngineEvent::Info {
                search_id: search_id.clone(),
                match_id: match_id.clone(),
                rev,
                score: score(best.value, red),
                pv: line(best),
                depth: best.depth,
                nodes: best.nodes,
                elapsed_ms: elapsed(),
                model: model.clone(),
            });
        };
        let view = &self.view;
        let best = match (manner, cunning) {
            (Some(manner), _) => {
                let luck = luck(&match_id, view.plies());
                player.gentle(view, manner, limits, luck, &cancel, on_depth)
            }
            (None, true) => player.cunning(view, limits, luck(&match_id, 0), &cancel, on_depth),
            (None, false) => player.searcher.search(view, limits, &cancel, on_depth),
        };
        let Some(best) = best else {
            emit(EngineEvent::Cancelled { search_id });
            return;
        };
        emit(EngineEvent::Best {
            mv: Some(wire_move(best.mv)),
            reason: None,
            score: score(best.value, red),
            pv: line(&best),
            depth: best.depth,
            nodes: best.nodes,
            elapsed_ms: elapsed(),
            search_id,
            match_id,
            rev,
            model,
        });
    }
}

/// Điểm theo giao ước: dương nghiêng Đỏ.
fn score(value: i32, red: i32) -> Score {
    match WIN - value.abs() {
        plies @ ..1_000 => Score::Mate(plies * value.signum() * red),
        _ => Score::Cp(value * red),
    }
}
