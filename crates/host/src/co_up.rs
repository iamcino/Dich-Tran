//! Ván cờ úp. Nhật ký ở đây có danh tính quân úp đã bị ăn, nên không kiểu nào giữ nó
//! được đưa ra ngoài crate. Người chơi chỉ nhận [`CoUpState`] đã lọc.

use std::{
    sync::mpsc::{self, Receiver, SyncSender},
    time::Instant,
};

use dt_engine::{co_up::Job, gentle::Scale, CancelToken};
use dt_protocol::{
    co_up::{CoUpCapture, CoUpPly, CoUpRuleset, CoUpSnapshot, CoUpViewMeta, Viewer},
    Action, EndReason, ErrorCode, Id, Side, Status, Winner,
};
use dt_rules::{CoUpPosition, Color, Drawn};
use serde::{Deserialize, Serialize};

use crate::{
    clock::{Clock, SavedClock, TimeControl},
    engine::{self, Chair, EngineSeat},
    game::{self, rules_move, side, tick, winner_over, wire_move, Change, Event},
    host::{HostError, SUBSCRIBER_BACKLOG},
};

/// Bản cài luật cờ úp ghi cùng ván mới, xem `game::EDITION`.
pub(crate) const EDITION: u32 = 1;

/// Nguồn số ngẫu nhiên 64 bit để bốc quân.
pub(crate) type Dice = Box<dyn FnMut() -> Result<u64, String> + Send>;

/// Nguồn ngẫu nhiên của hệ điều hành.
pub(crate) fn system_dice() -> Dice {
    Box::new(|| getrandom::u64().map_err(|e| e.to_string()))
}

/// Cách bày một ván cờ úp, cố định từ lúc tạo. Chưa có cờ chấp hay cờ thế.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoUpSetup {
    /// Danh tính giữ mỗi ghế. Hai người chung một máy có thể dùng chung một danh tính.
    pub red: Id,
    pub black: Id,
    pub ruleset: CoUpRuleset,
    /// `None` là ván không tính giờ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<TimeControl>,
    #[serde(default)]
    pub allow_undo: bool,
}

impl CoUpSetup {
    fn holds(&self, who: &Id, side: Side) -> bool {
        match side {
            Side::Red => *who == self.red,
            Side::Black => *who == self.black,
        }
    }

    /// Góc nhìn mà `who` thật sự được nhận. `asked` chỉ là yêu cầu: xin góc nhìn của
    /// ghế mình không giữ thì nhận bản công khai.
    pub(crate) fn viewer(&self, who: &Id, asked: Option<Viewer>) -> Viewer {
        let red = self.holds(who, Side::Red);
        let black = self.holds(who, Side::Black);
        match asked {
            Some(Viewer::Red) if red => Viewer::Red,
            Some(Viewer::Black) if black => Viewer::Black,
            None if red && !black => Viewer::Red,
            None if black && !red => Viewer::Black,
            _ => Viewer::Public,
        }
    }
}

/// Ván cờ úp như một người xem được thấy.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CoUpState {
    pub snapshot: CoUpSnapshot,
    pub setup: CoUpSetup,
    /// Ghế máy, nếu ván có máy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineSeat>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub clock: Option<SavedClock>,
}

/// Một dòng trong danh sách ván cờ úp đã lưu.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CoUpSummary {
    pub match_id: Id,
    pub setup: CoUpSetup,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineSeat>,
    pub status: Status,
    pub ply: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub winner: Option<Winner>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

/// Một dòng nhật ký bí mật: thay đổi như ván thường, thêm các quân đã bốc.
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Record {
    #[serde(flatten)]
    event: Event,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revealed: Option<i8>,
    /// Quân úp bị ăn. Quân đã lật bị ăn thì suy ra từ bàn, không ghi ở đây.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    captured_dark: Option<i8>,
}

impl Record {
    fn drawn(&self) -> Drawn {
        Drawn {
            revealed: self.revealed,
            captured: self.captured_dark,
        }
    }
}

/// Trạng thái một ván cờ úp. Không tự bốc quân, không đọc giờ hệ thống, không ghi đĩa.
#[derive(Clone)]
pub(crate) struct Game {
    id: Id,
    setup: CoUpSetup,
    pos: CoUpPosition,
    /// Các nước đã đi với đủ danh tính quân bị ăn.
    truth: Vec<CoUpPly>,
    rev: u64,
    status: Status,
    result: Option<(Winner, EndReason)>,
    clock: Option<Clock>,
}

impl Game {
    pub fn new(id: Id, setup: CoUpSetup) -> Self {
        let clock = setup.control.map(|c| Clock::new(c, Side::Red));
        Self {
            id,
            setup,
            pos: CoUpPosition::initial(),
            truth: Vec::new(),
            rev: 0,
            status: Status::Active,
            result: None,
            clock,
        }
    }

    /// Dựng lại ván từ nhật ký, dùng đúng các quân đã bốc. Đồng hồ đọc lên đang dừng.
    pub fn replay(
        id: Id,
        setup: CoUpSetup,
        edition: u32,
        records: &[Record],
    ) -> Result<Self, String> {
        if edition != EDITION {
            return Err(format!("không có bản cài luật cờ úp {edition}"));
        }
        let mut game = Self::new(id, setup);
        for record in records {
            let event = &record.event;
            let was = game.status;
            game.change(event.change, record.drawn())
                .map_err(|e| format!("rev {}: {e}", event.rev))?;
            if event.rev != game.rev {
                return Err(format!("nhật ký thiếu rev {}", game.rev));
            }
            game.clock = game::replay_clock(game.clock, event, was, game.turn())?;
        }
        Ok(game)
    }

    fn turn(&self) -> Side {
        side(self.pos.turn())
    }

    pub fn start_clock(&mut self, now: Instant) {
        if let Some(clock) = &mut self.clock {
            clock.start(now).expect("đồng hồ mới còn đủ giờ");
        }
    }

    pub fn status(&self) -> Status {
        self.status
    }

    pub fn deadline(&self) -> Option<Instant> {
        self.clock?.deadline()
    }

    pub fn timed_out(&self, now: Instant) -> Option<Side> {
        match self.status {
            Status::Active => self.clock?.timed_out(now),
            _ => None,
        }
    }

    pub fn permits(&self, who: &Id, action: &Action) -> bool {
        let seated = self.setup.holds(who, Side::Red) || self.setup.holds(who, Side::Black);
        seated && (*action != Action::Undo {} || self.setup.allow_undo)
    }

    pub fn decide(&self, who: &Id, action: &Action) -> Result<Change, ErrorCode> {
        let change = game::decide(
            self.status,
            self.turn(),
            |side| self.setup.holds(who, side),
            self.truth.len(),
            action,
            |mv| self.pos.is_legal(rules_move(mv)),
        )?;
        if let Change::Undo { plies } = change {
            // Không thể làm người chơi quên quân đã thấy.
            let mut undone = self.truth.iter().rev().take(plies as usize);
            if undone.any(|p| p.revealed.is_some() || p.captured.is_some_and(|c| c.was_dark)) {
                return Err(ErrorCode::Forbidden);
            }
        }
        Ok(change)
    }

    /// Bốc danh tính cho các quân úp mà `change` làm lộ, đều trên số quân chưa lộ.
    pub fn draw(&self, change: Change, dice: &mut Dice) -> Result<Drawn, String> {
        let Change::Move { mv } = change else {
            return Ok(Drawn::default());
        };
        let (reveals, captures) = self.pos.uncovers(rules_move(mv));
        let mover = self.pos.turn();
        let mut pick = |wanted: bool, color: Color| {
            wanted
                .then(|| pick(self.pos.pool(color), dice).map(|piece| piece * color.sign()))
                .transpose()
        };
        Ok(Drawn {
            revealed: pick(reveals, mover)?,
            captured: pick(captures, mover.opposite())?,
        })
    }

    /// Như `apply` của ván thường, thêm các quân đã bốc. Gọi trên bản sao.
    pub fn apply(&mut self, change: Change, drawn: Drawn, now: Instant) -> Result<(), String> {
        self.change(change, drawn)?;
        let turn = self.turn();
        let finished = self.status == Status::Finished;
        match &mut self.clock {
            Some(clock) => tick(clock, change, turn, finished, now),
            None => Ok(()),
        }
    }

    fn change(&mut self, change: Change, drawn: Drawn) -> Result<(), String> {
        let allowed = match change {
            Change::Resume => self.status == Status::Paused,
            Change::Resign { .. } => self.status != Status::Finished,
            // Giao ước chưa mở thỏa thuận hòa cho cờ úp.
            Change::OfferDraw { .. } | Change::AnswerDraw { .. } => false,
            _ => self.status == Status::Active,
        };
        if !allowed || (!matches!(change, Change::Move { .. }) && drawn != Drawn::default()) {
            return Err(format!("không thể {change:?} khi ván {:?}", self.status));
        }
        match change {
            Change::Move { mv } => {
                let target = self.pos.board()[mv.to().index()];
                let (_, was_dark) = self.pos.uncovers(rules_move(mv));
                self.pos
                    .try_make(rules_move(mv), drawn)
                    .map_err(|e| e.to_string())?;
                self.truth.push(CoUpPly {
                    mv,
                    revealed: drawn.revealed,
                    captured: (target != 0).then_some(CoUpCapture {
                        was_dark,
                        piece: drawn.captured.or(Some(target)),
                    }),
                });
                if let Some(end) = self.pos.outcome() {
                    let winner = match end.winner {
                        dt_rules::Winner::Red => Winner::Red,
                        dt_rules::Winner::Black => Winner::Black,
                        dt_rules::Winner::Draw => Winner::Draw,
                    };
                    let reason = EndReason::parse(end.reason.as_str())
                        .ok_or("giao ước chưa có lý do kết thúc này")?;
                    self.finish(winner, reason);
                }
            }
            Change::Undo { plies } => {
                for _ in 0..plies {
                    self.pos.unmake().ok_or("không còn nước để hoãn")?;
                    self.truth.pop();
                }
            }
            Change::Pause => self.status = Status::Paused,
            Change::Resume => self.status = Status::Active,
            Change::Resign { side } => self.finish(winner_over(side), EndReason::Resign),
            Change::Timeout { side } => self.finish(winner_over(side), EndReason::Timeout),
            Change::OfferDraw { .. } | Change::AnswerDraw { .. } => unreachable!("đã chặn ở trên"),
        }
        self.rev += 1;
        Ok(())
    }

    fn finish(&mut self, winner: Winner, reason: EndReason) {
        self.status = Status::Finished;
        self.result = Some((winner, reason));
    }

    /// Ảnh trạng thái đã lọc cho `viewer`.
    pub fn snapshot(&self, viewer: Viewer) -> Result<CoUpSnapshot, String> {
        let mut legal = Vec::new();
        if self.status == Status::Active {
            let mut moves = self.pos.legal_moves();
            // Xếp theo cột rồi hàng như ván thường.
            moves.sort_by_key(|mv| [mv.from(), mv.to()].map(|sq| (sq % 9, 9 - sq / 9)));
            legal.extend(moves.into_iter().map(wire_move));
        }
        let (winner, reason) = self.result.unzip();
        let meta = CoUpViewMeta {
            match_id: self.id.clone(),
            rev: self.rev,
            status: self.status,
            legal,
            check: self.pos.in_check(),
            winner,
            reason,
        };
        CoUpSnapshot::project(meta, viewer, &self.truth).map_err(Into::into)
    }
}

/// Chọn đều một quân trong túi, trả mã không dấu từ 2 đến 7.
fn pick(pool: [u8; 6], dice: &mut Dice) -> Result<i8, String> {
    let total: u64 = pool.iter().copied().map(u64::from).sum();
    if total == 0 {
        return Err("túi quân đã hết".into());
    }
    // Bỏ phần lẻ ở cuối dải để mọi quân có xác suất đúng bằng nhau.
    let limit = u64::MAX - u64::MAX % total;
    let mut left = loop {
        let roll = dice()?;
        if roll < limit {
            break roll % total;
        }
    };
    for (piece, count) in (2i8..).zip(pool) {
        match left.checked_sub(count.into()) {
            Some(rest) => left = rest,
            None => return Ok(piece),
        }
    }
    unreachable!("left luôn nhỏ hơn tổng số quân")
}

/// Lần tìm đang chờ. Bỏ nó là hủy việc tìm.
struct Search {
    id: Id,
    rev: u64,
    cancel: CancelToken,
}

impl Drop for Search {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

/// Một ván đang mở cùng nhật ký bí mật và những người theo dõi.
pub(crate) struct Table {
    pub game: Game,
    pub engine: Option<Chair>,
    search: Option<Search>,
    records: Vec<Record>,
    subscribers: Vec<(Viewer, SyncSender<CoUpState>)>,
}

impl Table {
    pub fn new(game: Game, engine: Option<Chair>, records: Vec<Record>) -> Self {
        Self {
            game,
            engine,
            search: None,
            records,
            subscribers: Vec::new(),
        }
    }

    pub fn rev(&self) -> u64 {
        self.records.len() as u64
    }

    pub fn viewer(&self, who: &Id, asked: Option<Viewer>) -> Viewer {
        self.game.setup.viewer(who, asked)
    }

    pub fn state(&self, viewer: Viewer, now: Instant) -> Result<CoUpState, String> {
        Ok(CoUpState {
            snapshot: self.game.snapshot(viewer)?,
            setup: self.game.setup.clone(),
            engine: self.engine.map(Chair::seat),
            clock: self.game.clock.map(|clock| clock.save(now)),
        })
    }

    /// Ván và dòng nhật ký sau `change`. Chưa đổi gì ở đây cho đến [`Table::accept`].
    pub fn next(
        &self,
        change: Change,
        drawn: Drawn,
        by: Option<Id>,
        now: Instant,
        at_ms: i64,
    ) -> Result<(Game, Record), String> {
        let mut game = self.game.clone();
        game.apply(change, drawn, now)?;
        let record = Record {
            event: Event {
                rev: game.rev,
                by,
                change,
                clock: game.clock.map(|clock| clock.save(now)),
                at_ms,
            },
            revealed: drawn.revealed,
            captured_dark: drawn.captured,
        };
        Ok((game, record))
    }

    /// Nhận kết quả đã ghi xuống đĩa rồi báo cho từng người theo góc nhìn của họ.
    pub fn accept(&mut self, game: Game, record: Record, now: Instant) {
        self.game = game;
        self.search = None;
        self.records.push(record);
        let mut subscribers = std::mem::take(&mut self.subscribers);
        subscribers.retain(|(viewer, tx)| {
            self.state(*viewer, now)
                .is_ok_and(|state| tx.try_send(state).is_ok())
        });
        self.subscribers = subscribers;
    }

    /// Việc tìm nước cho ghế máy, do `who` ngồi đối diện xin. Máy chỉ nhận góc nhìn của ghế nó:
    /// quân úp của cả hai bên và quân úp của mình đã bị ăn đều không có danh tính.
    pub fn think(&mut self, who: &Id, now: Instant) -> Result<Job, HostError> {
        let game = &self.game;
        let seated = game.setup.holds(who, Side::Red) || game.setup.holds(who, Side::Black);
        let seat = self
            .engine
            .filter(|_| seated && who.as_str() != engine::ENGINE_ID)
            .ok_or(HostError::Refused(ErrorCode::Forbidden))?;
        engine::may_think(game.status, game.turn(), seat.side)?;
        let viewer = match seat.side {
            Side::Red => Viewer::Red,
            Side::Black => Viewer::Black,
        };
        let scale = Scale::CO_UP;
        let mut limits = Job::limits(seat.pace(scale));
        let clock = game.clock.map(|clock| clock.save(now));
        limits.time = limits.time.map(|most| engine::time_for(most, clock));
        let manner = seat.manner(scale);
        limits.threads = engine::threads(manner.is_none()).get().into();
        let job = Job {
            search_id: engine::search_id()?,
            match_id: game.id.clone(),
            rev: game.rev,
            state: Box::new(game.snapshot(viewer).map_err(HostError::Corrupt)?),
            limits,
            manner,
            cunning: seat.strength.is_some(),
            cancel: CancelToken::default(),
        };
        self.search = Some(Search {
            id: job.search_id.clone(),
            rev: job.rev,
            cancel: job.cancel.clone(),
        });
        Ok(job)
    }

    /// Sự kiện có phải câu trả lời cho lần tìm đang chờ không.
    pub fn awaits(&self, search_id: &Id, rev: u64) -> bool {
        self.game.status == Status::Active
            && self
                .search
                .as_ref()
                .is_some_and(|s| s.id == *search_id && s.rev == rev && rev == self.game.rev)
    }

    /// Bỏ lần tìm đang chờ, để không ai trả lời lại bằng mã cũ.
    pub fn forget_search(&mut self) {
        self.search = None;
    }

    pub fn subscribe(
        &mut self,
        viewer: Viewer,
        after_rev: u64,
        now: Instant,
    ) -> Result<Receiver<CoUpState>, String> {
        let (tx, rx) = mpsc::sync_channel(SUBSCRIBER_BACKLOG);
        if self.game.rev > after_rev {
            let _ = tx.try_send(self.state(viewer, now)?);
        }
        self.subscribers.push((viewer, tx));
        Ok(rx)
    }
}

#[cfg(test)]
mod tests;
