use std::time::Instant;

use dt_protocol::{
    Action, Board, DrawAction, DrawOffer, ErrorCode, Id, Move, Ruleset, Side, Snapshot, Square,
    Status, Winner, V1,
};
use dt_rules::{Color, Outcome, Pace, Position, Reason};
use serde::{Deserialize, Serialize};

use crate::clock::{opposite, Clock, SavedClock, TimeControl, REASON_TIMEOUT};

/// Giá trị của trường `reason` khi một bên nhận thua.
pub const REASON_RESIGN: &str = "resign";

/// Giá trị của trường `reason` khi hai bên đồng ý hòa.
pub const REASON_AGREEMENT: &str = "agreement";

/// Bản cài luật dùng cho ván mới, lưu cùng ván. Khi đổi cách xử của một `ruleset` thì
/// tăng số này và giữ cách cũ trong [`Game::outcome`], để ván cũ phát lại không đổi.
pub(crate) const EDITION: u32 = 2;

/// Cách bày một ván, cố định từ lúc tạo.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    /// Danh tính giữ mỗi ghế. Hai người chung một máy có thể dùng chung một danh tính.
    pub red: Id,
    pub black: Id,
    pub ruleset: Ruleset,
    /// `None` là ván không tính giờ.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub control: Option<TimeControl>,
    #[serde(default)]
    pub allow_undo: bool,
    /// Thế tự chọn, phải có đủ cả bàn và lượt. Bỏ trống là khai cuộc chuẩn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_board: Option<Board>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub initial_turn: Option<Side>,
}

/// Thay đổi đã được chấp nhận. Chạy lại lần lượt từ thế gốc thì ra đúng ván.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Change {
    Move {
        #[serde(rename = "move")]
        mv: Move,
    },
    Pause,
    Resume,
    /// Bên `side` nhận thua.
    Resign {
        side: Side,
    },
    /// Hoãn `plies` lượt gần nhất.
    Undo {
        plies: u32,
    },
    /// Bên `side` hết giờ.
    Timeout {
        side: Side,
    },
    /// Bên `side` đề nghị hòa.
    OfferDraw {
        side: Side,
    },
    /// Bên `side` trả lời lời đề nghị đang chờ.
    AnswerDraw {
        side: Side,
        accept: bool,
    },
}

/// Một dòng nhật ký. `rev` là rev của ván ngay sau thay đổi này.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub rev: u64,
    /// Người ra lệnh. Không có khi Host tự ghi, như lúc hết giờ hoặc mở lại ván.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<Id>,
    #[serde(flatten)]
    pub change: Change,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clock: Option<SavedClock>,
    /// Giờ hệ thống, tính bằng mili giây từ 1970. Chỉ để hiển thị.
    pub at_ms: i64,
}

/// Trạng thái một ván. Không đọc giờ hệ thống và không ghi đĩa.
#[derive(Clone, Debug)]
pub(crate) struct Game {
    id: Id,
    setup: Setup,
    rules: dt_rules::Ruleset,
    pos: Position,
    rev: u64,
    status: Status,
    result: Option<(Winner, String)>,
    clock: Option<Clock>,
    edition: u32,
    draw_offer: Option<DrawOffer>,
    /// Số lần Đỏ và Đen đã đề nghị hòa.
    offers: [u32; 2],
    last_offer: Option<Side>,
}

impl Game {
    /// Ván mới tại rev 0. Đồng hồ còn dừng, xem [`Game::start_clock`].
    pub fn new(id: Id, setup: Setup) -> Result<Self, String> {
        Self::with_edition(id, setup, EDITION)
    }

    fn with_edition(id: Id, mut setup: Setup, edition: u32) -> Result<Self, String> {
        if !(1..=EDITION).contains(&edition) {
            return Err(format!("không có bản cài luật {edition}"));
        }
        let pos = match (&setup.initial_board, setup.initial_turn) {
            (None, None) => Position::initial(),
            (Some(board), Some(turn)) => {
                let cells = board.cells().try_into().expect("Board luôn có 90 ô");
                Position::from_board(cells, color(turn)).map_err(|e| e.to_string())?
            }
            _ => return Err("thế tự chọn phải có cả bàn và lượt".into()),
        };
        let rules = rules(setup.ruleset)?;
        // WXF 4.3, CXA 5.7: đi rồi thì không được đi lại.
        setup.allow_undo &= rules == dt_rules::Ruleset::CasualV1;
        let clock = setup.control.map(|c| Clock::new(c, side(pos.turn())));
        let game = Self {
            id,
            setup,
            rules,
            pos,
            rev: 0,
            status: Status::Active,
            result: None,
            clock,
            edition,
            draw_offer: None,
            offers: [0; 2],
            last_offer: None,
        };
        if game.outcome().is_some() {
            return Err("thế tự chọn đã kết thúc".into());
        }
        Ok(game)
    }

    /// Dựng lại ván từ nhật ký. Đồng hồ đọc lên luôn đang dừng.
    pub fn replay(id: Id, setup: Setup, edition: u32, events: &[Event]) -> Result<Self, String> {
        let mut game = Self::with_edition(id, setup, edition)?;
        for event in events {
            let was = game.status;
            game.change(event.change)
                .map_err(|e| format!("rev {}: {e}", event.rev))?;
            if event.rev != game.rev {
                return Err(format!("nhật ký thiếu rev {}", game.rev));
            }
            game.clock = replay_clock(game.clock, event, was, side(game.pos.turn()))?;
        }
        Ok(game)
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Lời đề nghị hòa đang chờ trả lời.
    pub fn draw_offer(&self) -> Option<DrawOffer> {
        self.draw_offer
    }

    /// Kết quả theo luật tại thế hiện tại, đúng như bản cài luật lúc tạo ván.
    fn outcome(&self) -> Option<Outcome> {
        let end = self.pos.outcome_at(self.rules, pace(&self.setup))?;
        match end.reason {
            Reason::EarlyRepetition if self.edition < 2 => Some(Outcome {
                winner: dt_rules::Winner::Draw,
                reason: Reason::Repetition,
            }),
            Reason::NoWinningChance if self.edition < 2 => None,
            _ => Some(end),
        }
    }

    pub fn start_clock(&mut self, now: Instant) {
        if let Some(clock) = &mut self.clock {
            clock.start(now).expect("đồng hồ mới còn đủ giờ");
        }
    }

    pub fn saved_clock(&self, now: Instant) -> Option<SavedClock> {
        self.clock.map(|clock| clock.save(now))
    }

    /// Lúc Host phải xử thua vì hết giờ. `None` khi đồng hồ không chạy.
    pub fn deadline(&self) -> Option<Instant> {
        self.clock?.deadline()
    }

    /// Bên đã hết giờ khi ván còn đang chạy.
    pub fn timed_out(&self, now: Instant) -> Option<Side> {
        match self.status {
            Status::Active => self.clock?.timed_out(now),
            _ => None,
        }
    }

    pub fn seated(&self, who: &Id) -> bool {
        *who == self.setup.red || *who == self.setup.black
    }

    fn holds(&self, who: &Id, side: Side) -> bool {
        match side {
            Side::Red => *who == self.setup.red,
            Side::Black => *who == self.setup.black,
        }
    }

    /// Người này có được ra lệnh này trong ván không, chưa xét trạng thái ván.
    pub fn permits(&self, who: &Id, action: &Action) -> bool {
        // Chỉ trọng tài được dừng đồng hồ (WXF 6.4, CXA 22.2). Một người giữ cả
        // hai ghế thì tự làm trọng tài.
        let clock_must_run = self.rules != dt_rules::Ruleset::CasualV1
            && self.clock.is_some()
            && self.setup.red != self.setup.black;
        self.seated(who)
            && match action {
                Action::Undo {} => self.setup.allow_undo,
                Action::Pause {} => !clock_must_run,
                _ => true,
            }
    }

    /// Đổi lệnh của người có quyền thành thay đổi, hoặc nêu lý do từ chối.
    pub fn decide(&self, who: &Id, action: &Action) -> Result<Change, ErrorCode> {
        decide(
            self.status,
            side(self.pos.turn()),
            |side| self.holds(who, side),
            self.pos.ply(),
            action,
            |mv| self.pos.is_legal(rules_move(mv)),
        )
    }

    /// Như [`Game::decide`], cho hai lệnh về hòa.
    pub fn decide_draw(&self, who: &Id, action: &DrawAction) -> Result<Change, ErrorCode> {
        match self.status {
            Status::Active => {}
            Status::Paused => return Err(ErrorCode::Paused),
            Status::Finished => return Err(ErrorCode::Finished),
        }
        let turn = side(self.pos.turn());
        match (action, self.draw_offer) {
            (DrawAction::OfferDraw {}, None) => {
                // Người giữ cả hai ghế đề nghị thay bên đang đến lượt.
                let own = if self.holds(who, turn) {
                    turn
                } else {
                    opposite(turn)
                };
                match self.rules {
                    dt_rules::Ruleset::CasualV1 => {}
                    dt_rules::Ruleset::Wxf2018 => {
                        // WXF 17.3.H: chỉ đề nghị sau khi đi xong nước của mình. Người giữ cả
                        // hai ghế thì giao ước coi là bên đang đến lượt, nên không xét.
                        let both = self.holds(who, opposite(own));
                        if !both && (own == turn || self.pos.ply() == 0) {
                            return Err(ErrorCode::WrongTurn);
                        }
                        // WXF 13.5: bị từ chối thì không được đề nghị liên tiếp.
                        if self.last_offer == Some(own) {
                            return Err(ErrorCode::Forbidden);
                        }
                    }
                    dt_rules::Ruleset::Cxa2020 => {
                        // CXA 4.3: 25 hiệp đầu không được đề nghị hòa.
                        if self.pos.ply() < Position::EARLY_PLIES && self.pos.from_opening() {
                            return Err(ErrorCode::Forbidden);
                        }
                        // CXA 22.1: chỉ đề nghị trong giờ của mình.
                        if own != turn {
                            return Err(ErrorCode::WrongTurn);
                        }
                        // CXA 22.1 và 8.1.3: hơn đối phương hai lần đề nghị là phạm lỗi.
                        if self.offers[own as usize] > self.offers[opposite(own) as usize] {
                            return Err(ErrorCode::Forbidden);
                        }
                    }
                }
                Ok(Change::OfferDraw { side: own })
            }
            (DrawAction::AnswerDraw { accept }, Some(offer))
                if self.holds(who, opposite(offer.offered_by)) =>
            {
                Ok(Change::AnswerDraw {
                    side: opposite(offer.offered_by),
                    accept: *accept,
                })
            }
            _ => Err(ErrorCode::Forbidden),
        }
    }

    /// Thực hiện một thay đổi tại `now`, gồm cả đồng hồ, và tăng `rev`.
    /// Khi lỗi, ván có thể đã đổi một phần, nên gọi trên bản sao.
    pub fn apply(&mut self, change: Change, now: Instant) -> Result<(), String> {
        self.change(change)?;
        let Some(clock) = &mut self.clock else {
            return Ok(());
        };
        let finished = self.status == Status::Finished;
        tick(clock, change, side(self.pos.turn()), finished, now)
    }

    /// Phần không liên quan đến giờ của [`Game::apply`], dùng chung khi dựng lại từ nhật ký.
    fn change(&mut self, change: Change) -> Result<(), String> {
        let allowed = match change {
            Change::Resume => self.status == Status::Paused,
            Change::Resign { .. } => self.status != Status::Finished,
            _ => self.status == Status::Active,
        };
        if !allowed {
            return Err(format!("không thể {change:?} khi ván {:?}", self.status));
        }
        match change {
            Change::Move { mv } => {
                let mover = side(self.pos.turn());
                self.pos
                    .try_make(rules_move(mv))
                    .map_err(|e| e.to_string())?;
                // Bên nhận đi tiếp là từ chối.
                if self.draw_offer.is_some_and(|o| o.offered_by != mover) {
                    self.draw_offer = None;
                }
                if let Some(end) = self.outcome() {
                    let winner = match end.winner {
                        dt_rules::Winner::Red => Winner::Red,
                        dt_rules::Winner::Black => Winner::Black,
                        dt_rules::Winner::Draw => Winner::Draw,
                    };
                    self.finish(winner, end.reason.as_str());
                }
            }
            Change::Undo { plies } => {
                for _ in 0..plies {
                    self.pos.unmake().ok_or("không còn nước để hoãn")?;
                }
                // Lời đề nghị gắn với thế vừa bị gỡ.
                self.draw_offer = None;
            }
            Change::Pause => self.status = Status::Paused,
            Change::Resume => self.status = Status::Active,
            Change::Resign { side } => self.finish(winner_over(side), REASON_RESIGN),
            Change::Timeout { side } => self.finish(winner_over(side), REASON_TIMEOUT),
            Change::OfferDraw { side } => {
                if self.draw_offer.is_some() {
                    return Err("đã có lời đề nghị hòa đang chờ".into());
                }
                self.offers[side as usize] += 1;
                self.last_offer = Some(side);
                self.draw_offer = Some(DrawOffer {
                    offered_by: side,
                    offer_rev: self.rev + 1,
                });
            }
            Change::AnswerDraw { side, accept } => {
                self.draw_offer
                    .take()
                    .filter(|offer| offer.offered_by != side)
                    .ok_or("không có lời đề nghị hòa để trả lời")?;
                if accept {
                    self.finish(Winner::Draw, REASON_AGREEMENT);
                }
            }
        }
        self.rev += 1;
        Ok(())
    }

    fn finish(&mut self, winner: Winner, reason: &str) {
        self.status = Status::Finished;
        self.result = Some((winner, reason.to_owned()));
        self.draw_offer = None;
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut legal = Vec::new();
        if self.status == Status::Active {
            let mut moves = self.pos.legal_moves();
            // Giao ước xếp theo chữ: cột rồi hàng.
            moves.sort_by_key(|mv| [mv.from(), mv.to()].map(|sq| (sq % 9, 9 - sq / 9)));
            legal.extend(moves.into_iter().map(wire_move));
        }
        let (winner, reason) = self.result.clone().unzip();
        Snapshot {
            v: V1,
            match_id: self.id.clone(),
            rev: self.rev,
            ply: self.pos.ply() as u32,
            status: self.status,
            turn: side(self.pos.turn()),
            board: Board::try_from(self.pos.board().to_vec()).expect("bàn của luật luôn hợp lệ"),
            history: self.pos.moves().map(wire_move).collect(),
            legal,
            check: self.pos.in_check(),
            ruleset: self.setup.ruleset,
            reason,
            winner,
            initial_board: self.setup.initial_board.clone(),
            initial_turn: self.setup.initial_turn,
        }
    }
}

/// Đổi lệnh thành thay đổi. `holds` cho biết người ra lệnh có giữ ghế đó không, và
/// người này phải giữ ít nhất một ghế.
pub(crate) fn decide(
    status: Status,
    turn: Side,
    holds: impl Fn(Side) -> bool,
    ply: usize,
    action: &Action,
    is_legal: impl FnOnce(Move) -> bool,
) -> Result<Change, ErrorCode> {
    // Người giữ cả hai ghế luôn được coi là bên đang đến lượt.
    let own = if holds(turn) { turn } else { opposite(turn) };
    match (status, action) {
        (Status::Finished, _) => Err(ErrorCode::Finished),
        (_, Action::Resign {}) => Ok(Change::Resign { side: own }),
        (Status::Paused, Action::Resume {}) => Ok(Change::Resume),
        (Status::Paused, _) => Err(ErrorCode::Paused),
        (Status::Active, Action::Resume {}) => Err(ErrorCode::Forbidden),
        (Status::Active, Action::Pause {}) => Ok(Change::Pause),
        (Status::Active, Action::Undo {}) => {
            // Lùi tới lượt gần nhất của chính người xin, kể cả nước đối phương vừa đáp.
            let plies = if own == turn && !holds(opposite(turn)) {
                2
            } else {
                1
            };
            if ply < plies as usize {
                return Err(ErrorCode::Forbidden);
            }
            Ok(Change::Undo { plies })
        }
        (Status::Active, Action::Move { mv }) => {
            if !holds(turn) {
                Err(ErrorCode::WrongTurn)
            } else if !is_legal(*mv) {
                Err(ErrorCode::IllegalMove)
            } else {
                Ok(Change::Move { mv: *mv })
            }
        }
    }
}

/// Chỉnh đồng hồ sau một thay đổi. `turn` là bên đến lượt sau thay đổi đó.
pub(crate) fn tick(
    clock: &mut Clock,
    change: Change,
    turn: Side,
    finished: bool,
    now: Instant,
) -> Result<(), String> {
    match change {
        Change::Move { .. } => clock.press(now),
        Change::Undo { .. } => clock.set_turn(turn, now),
        Change::Resume => clock.start(now),
        Change::Pause | Change::Resign { .. } => clock.stop(now),
        // Đồng hồ vẫn chạy. Nếu đồng ý hòa thì dừng ở cuối hàm.
        Change::OfferDraw { .. } | Change::AnswerDraw { .. } => Ok(()),
        Change::Timeout { .. } => {
            // `stop` từ chối đồng hồ đã hết giờ, nên chốt số giờ bằng bản ghi.
            *clock = Clock::from(clock.save(now));
            Ok(())
        }
    }
    .map_err(|e| e.to_string())?;
    if finished && clock.is_running() {
        clock.stop(now).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Đồng hồ sau `event` khi dựng lại ván. `was` là trạng thái ván trước sự kiện.
pub(crate) fn replay_clock(
    clock: Option<Clock>,
    event: &Event,
    was: Status,
    turn: Side,
) -> Result<Option<Clock>, String> {
    match (clock, event.clock) {
        (None, None) => Ok(None),
        (Some(clock), Some(next)) => {
            // Đồng hồ dựng lại không chạy, nên `now` không ảnh hưởng.
            let prev = clock.save(Instant::now());
            if next.turn != turn || !clock_fits(prev, next, event.change, was) {
                return Err(format!("rev {}: đồng hồ không hợp lệ", event.rev));
            }
            Ok(Some(Clock::from(next)))
        }
        _ => Err(format!("rev {}: thiếu hoặc thừa đồng hồ", event.rev)),
    }
}

/// Số giờ sau một thay đổi có thể có thật không: chỉ bên đang đi mất giờ, chỉ nước đi
/// được cộng giây, và lúc tạm dừng thì không ai mất giờ.
fn clock_fits(prev: SavedClock, next: SavedClock, change: Change, was: Status) -> bool {
    let left = |clock: SavedClock, side| match side {
        Side::Red => clock.red_ms,
        Side::Black => clock.black_ms,
    };
    let mover = prev.turn;
    let (before, after) = (left(prev, mover), left(next, mover));
    let mover_fits = match change {
        Change::Timeout { side } => side == mover && after == 0,
        Change::Move { .. } => {
            let bonus = u64::from(prev.control.increment_s) * 1000;
            // Còn giờ khi đi nên sau khi cộng phải hơn số giây cộng.
            after > bonus && after - bonus <= before
        }
        _ if was == Status::Paused => after == before,
        _ => after > 0 && after <= before,
    };
    mover_fits
        && prev.control == next.control
        && left(prev, opposite(mover)) == left(next, opposite(mover))
}

fn pace(setup: &Setup) -> Pace {
    match setup.control {
        Some(control) if control.is_rapid() => Pace::Rapid,
        _ => Pace::Standard,
    }
}

/// Đổi mã luật của giao ước sang bộ luật, qua chính chuỗi ghi trên dây.
/// Giao ước thêm mã mà `dt-rules` đã có thì không phải sửa ở đây.
fn rules(ruleset: Ruleset) -> Result<dt_rules::Ruleset, String> {
    let code = serde_json::to_value(ruleset).map_err(|e| e.to_string())?;
    code.as_str()
        .unwrap_or_default()
        .parse()
        .map_err(|e: dt_rules::UnknownRuleset| e.to_string())
}

pub(crate) fn rules_move(mv: Move) -> dt_rules::Move {
    dt_rules::Move::new(mv.from().index() as u8, mv.to().index() as u8)
        .expect("ô của giao ước luôn trong bàn")
}

pub(crate) fn wire_move(mv: dt_rules::Move) -> Move {
    let square = |sq| Square::from_index(sq).expect("ô của luật luôn trong bàn");
    Move::new(square(mv.from()), square(mv.to())).expect("nước đi luôn đổi ô")
}

pub(crate) fn color(side: Side) -> Color {
    match side {
        Side::Red => Color::Red,
        Side::Black => Color::Black,
    }
}

pub(crate) fn side(color: Color) -> Side {
    match color {
        Color::Red => Side::Red,
        Color::Black => Side::Black,
    }
}

pub(crate) fn winner_over(loser: Side) -> Winner {
    match loser {
        Side::Red => Winner::Black,
        Side::Black => Winner::Red,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn id(s: &str) -> Id {
        s.to_owned().try_into().unwrap()
    }

    fn mv(s: &str) -> Action {
        Action::Move {
            mv: s.parse().unwrap(),
        }
    }

    fn setup(red: &str, black: &str) -> Setup {
        Setup {
            red: id(red),
            black: id(black),
            ruleset: Ruleset::CasualV1,
            control: Some(TimeControl::BLITZ),
            allow_undo: true,
            initial_board: None,
            initial_turn: None,
        }
    }

    fn started(setup: Setup) -> (Game, Instant) {
        let t0 = Instant::now();
        let mut game = Game::new(id("DT01"), setup).unwrap();
        game.start_clock(t0);
        (game, t0)
    }

    fn act(game: &mut Game, who: &str, action: Action, now: Instant) -> Change {
        let change = game.decide(&id(who), &action).unwrap();
        game.apply(change, now).unwrap();
        change
    }

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn matches_the_contract_fixtures() {
        let states: Vec<Snapshot> =
            dt_protocol::from_slice(include_bytes!("../../../contracts/states.json")).unwrap();
        let (mut game, now) = started(setup("r", "b"));
        assert_eq!(game.snapshot(), states[0]);
        for state in &states[1..=4] {
            let last = state.history.last().unwrap();
            let who = if state.ply % 2 == 1 { "r" } else { "b" };
            act(&mut game, who, Action::Move { mv: *last }, now);
            assert_eq!(game.snapshot(), *state);
        }
        act(&mut game, "b", Action::Pause {}, now);
        // Mẫu tạm dừng vì agent mất kết nối. Tạm dừng theo lệnh thì không có lý do.
        assert_eq!(states[5].reason.as_deref(), Some("agent_offline"));
        let mut paused = states[5].clone();
        paused.reason = None;
        assert_eq!(game.snapshot(), paused);
        act(&mut game, "r", Action::Resume {}, now);
        assert_eq!(game.snapshot(), states[6]);
    }

    #[test]
    fn undo_goes_back_to_the_asking_side() {
        for (red, black, asks, plies, left) in [
            ("r", "b", "r", 2, 0),
            ("r", "b", "b", 1, 1),
            ("x", "x", "x", 1, 1),
        ] {
            let (mut game, t0) = started(setup(red, black));
            act(&mut game, red, mv("h2e2"), t0 + secs(10));
            act(&mut game, black, mv("h7e7"), t0 + secs(30));
            let change = act(&mut game, asks, Action::Undo {}, t0 + secs(31));
            assert_eq!(change, Change::Undo { plies });
            let state = game.snapshot();
            assert_eq!((state.rev, state.ply), (3, left));
            // Giờ đã dùng không được trả lại, và đồng hồ theo đúng lượt mới.
            let clock = game.saved_clock(t0 + secs(31)).unwrap();
            assert_eq!((clock.red_ms, clock.black_ms), (292_000, 283_000));
            assert_eq!(clock.turn, state.turn);
        }
        let (mut game, t0) = started(setup("r", "b"));
        let undo = |game: &Game, who| game.decide(&id(who), &Action::Undo {});
        assert_eq!(undo(&game, "r"), Err(ErrorCode::Forbidden));
        act(&mut game, "r", mv("h2e2"), t0);
        assert_eq!(undo(&game, "b"), Err(ErrorCode::Forbidden));
        assert_eq!(undo(&game, "r"), Ok(Change::Undo { plies: 1 }));
    }

    #[test]
    fn timeout_ends_the_game_and_freezes_the_clock() {
        let (mut game, t0) = started(setup("r", "b"));
        act(&mut game, "r", mv("h2e2"), t0 + secs(10));
        let end = game.deadline().unwrap();
        assert_eq!(end, t0 + secs(310));
        assert_eq!(game.timed_out(end - Duration::from_nanos(1)), None);
        let side = game.timed_out(end).unwrap();
        assert_eq!(side, Side::Black);
        game.apply(Change::Timeout { side }, end).unwrap();

        let state = game.snapshot();
        state.validate().unwrap();
        assert_eq!(state.winner, Some(Winner::Red));
        assert_eq!(state.reason.as_deref(), Some("timeout"));
        assert_eq!((game.deadline(), game.timed_out(end)), (None, None));
        let clock = game.saved_clock(end + secs(99)).unwrap();
        assert_eq!((clock.red_ms, clock.black_ms), (293_000, 0));
    }

    #[test]
    fn pause_and_resign() {
        let (mut game, t0) = started(setup("r", "b"));
        act(&mut game, "b", Action::Pause {}, t0 + secs(5));
        assert_eq!(game.decide(&id("r"), &mv("h2e2")), Err(ErrorCode::Paused));
        act(&mut game, "r", Action::Resume {}, t0 + secs(500));
        assert_eq!(game.deadline(), Some(t0 + secs(795)));
        assert_eq!(
            game.decide(&id("r"), &Action::Resume {}),
            Err(ErrorCode::Forbidden)
        );
        act(&mut game, "b", Action::Resign {}, t0 + secs(501));
        let state = game.snapshot();
        assert_eq!(state.winner, Some(Winner::Red));
        assert_eq!(state.reason.as_deref(), Some("resign"));
        assert_eq!(game.deadline(), None);
    }

    #[test]
    fn tournament_games_have_no_undo_and_no_player_pause() {
        for ruleset in Ruleset::ALL {
            for control in [None, Some(TimeControl::BLITZ)] {
                let casual = ruleset == Ruleset::CasualV1;
                let timed = control.is_some();
                let mut setup = setup("r", "b");
                setup.ruleset = ruleset;
                setup.control = control;
                let mut alone = setup.clone();
                alone.black = alone.red.clone();
                let game = Game::new(id("m"), setup).unwrap();
                assert_eq!(game.setup().allow_undo, casual);
                let permits = |action| game.permits(&id("r"), &action);
                assert_eq!(permits(Action::Undo {}), casual);
                assert_eq!(permits(Action::Pause {}), casual || !timed);
                assert!(permits(Action::Resume {}) && permits(Action::Resign {}));
                let alone = Game::new(id("m"), alone).unwrap();
                assert!(alone.permits(&id("r"), &Action::Pause {}));
                assert_eq!(alone.permits(&id("r"), &Action::Undo {}), casual);
            }
        }
    }

    /// CXA 29.1.1: cờ nhanh hòa sau 50 hiệp không bắt quân thay vì 60.
    #[test]
    fn the_clock_decides_the_rapid_limit() {
        for (control, plies) in [
            (None, 120),
            (Some(TimeControl::STANDARD), 120),
            (Some(TimeControl::RAPID), 100),
        ] {
            let mut setup = setup("r", "b");
            setup.ruleset = Ruleset::Cxa2020;
            setup.control = control;
            let mut game = Game::new(id("m"), setup).unwrap();
            while game.status == Status::Active {
                let next = game.pos.legal_moves().into_iter().rev().find(|&m| {
                    let quiet = game.pos.board()[usize::from(m.to())] == 0;
                    game.pos.make(m);
                    let fresh = game.pos.repetitions() == 1;
                    game.pos.unmake();
                    quiet && fresh
                });
                let mv = wire_move(next.unwrap());
                game.change(Change::Move { mv }).unwrap();
            }
            let state = game.snapshot();
            assert_eq!(state.reason.as_deref(), Some("no_capture"));
            assert_eq!(state.ply, plies);
        }
    }

    #[test]
    fn mate_from_a_custom_position_stops_the_clock() {
        // Đen chỉ còn Tướng ở e9. Hai Xe Đỏ: một giữ hàng 8, một xuống hàng 9.
        let mut cells = vec![0i8; 90];
        cells[4] = -1;
        cells[9] = 5;
        cells[19] = 5;
        cells[84] = 1;
        let mut custom = setup("r", "b");
        custom.initial_board = Some(cells.try_into().unwrap());
        assert!(Game::new(id("m"), custom.clone()).is_err());
        custom.initial_turn = Some(Side::Red);
        let (mut game, t0) = started(custom.clone());
        act(&mut game, "r", mv("b7b9"), t0 + secs(1));
        let state = game.snapshot();
        state.validate().unwrap();
        assert_eq!(state.winner, Some(Winner::Red));
        assert_eq!(state.reason.as_deref(), Some("checkmate"));
        assert_eq!(game.deadline(), None);

        // Không cho tạo ván từ thế đã hết.
        custom.initial_board = Some(state.board);
        custom.initial_turn = Some(Side::Black);
        assert!(Game::new(id("m"), custom).is_err());
    }

    /// Ván lưu bằng bản cài luật cũ phải phát lại ra đúng kết quả cũ.
    #[test]
    fn an_old_edition_keeps_its_results() {
        // Lặp trong 25 hiệp đầu.
        let mut early = setup("r", "b");
        early.ruleset = Ruleset::Cxa2020;
        for (edition, winner, reason) in [
            (1, Winner::Draw, "repetition"),
            (2, Winner::Black, "early_repetition"),
        ] {
            let mut game = Game::with_edition(id("m"), early.clone(), edition).unwrap();
            for mv in ["h0g2", "h9g7", "g2h0", "g7h9"].iter().cycle().take(12) {
                let mv = mv.parse().unwrap();
                game.change(Change::Move { mv }).unwrap();
            }
            let state = game.snapshot();
            state.validate().unwrap();
            assert_eq!(
                (state.winner, state.reason.as_deref()),
                (Some(winner), Some(reason))
            );
        }
        // Đỏ bắt Tốt cuối cùng. Bản cũ còn đi tiếp được.
        let mut cells = vec![0i8; 90];
        (cells[3], cells[85], cells[76]) = (-1, 1, -7);
        let mut last = setup("r", "b");
        last.ruleset = Ruleset::Wxf2018;
        last.initial_board = Some(cells.try_into().unwrap());
        last.initial_turn = Some(Side::Red);
        for (edition, reason) in [(1, None), (2, Some("no_winning_chance"))] {
            let mut game = Game::with_edition(id("m"), last.clone(), edition).unwrap();
            let mv = "e0e1".parse().unwrap();
            game.change(Change::Move { mv }).unwrap();
            let state = game.snapshot();
            state.validate().unwrap();
            assert_eq!(state.reason.as_deref(), reason);
            let mv = "d9d8".parse().unwrap();
            assert_eq!(game.change(Change::Move { mv }).is_ok(), edition == 1);
        }
        for edition in [0, EDITION + 1] {
            assert!(Game::replay(id("m"), last.clone(), edition, &[]).is_err());
        }
    }

    /// Đề nghị hòa, trả về lỗi nếu bị từ chối.
    fn offer(game: &mut Game, who: &str) -> Result<(), ErrorCode> {
        let change = game.decide_draw(&id(who), &DrawAction::OfferDraw {})?;
        game.change(change).unwrap();
        Ok(())
    }

    fn decline(game: &mut Game, who: &str) {
        let no = DrawAction::AnswerDraw { accept: false };
        let change = game.decide_draw(&id(who), &no).unwrap();
        game.change(change).unwrap();
    }

    fn step(game: &mut Game, mv: &str) {
        let mv = mv.parse().unwrap();
        game.change(Change::Move { mv }).unwrap();
    }

    #[test]
    fn casual_draw_offers_have_no_extra_limit() {
        let mut game = Game::new(id("m"), setup("r", "b")).unwrap();
        for (who, other) in [("b", "r"), ("b", "r"), ("r", "b"), ("r", "b")] {
            offer(&mut game, who).unwrap();
            decline(&mut game, other);
        }
    }

    /// WXF 17.3.H và 13.5.
    #[test]
    fn wxf_draw_offers_follow_a_move_and_never_repeat() {
        let mut start = setup("r", "b");
        start.ruleset = Ruleset::Wxf2018;
        let mut game = Game::new(id("m"), start.clone()).unwrap();
        // Chưa ai đi xong nước nào.
        for who in ["r", "b"] {
            assert_eq!(offer(&mut game, who), Err(ErrorCode::WrongTurn));
        }
        step(&mut game, "h2e2");
        assert_eq!(offer(&mut game, "b"), Err(ErrorCode::WrongTurn));
        offer(&mut game, "r").unwrap();
        // Đen đi tiếp là từ chối. Đỏ phải chờ Đen đề nghị rồi mới được đề nghị lại.
        step(&mut game, "h7e7");
        step(&mut game, "h0g2");
        assert_eq!(offer(&mut game, "r"), Err(ErrorCode::Forbidden));
        step(&mut game, "h9g7");
        offer(&mut game, "b").unwrap();
        decline(&mut game, "r");
        assert_eq!(offer(&mut game, "b"), Err(ErrorCode::Forbidden));
        step(&mut game, "i0h0");
        offer(&mut game, "r").unwrap();

        // Một người giữ cả hai ghế: theo giao ước, đề nghị thay bên đang đến lượt.
        start.black = start.red.clone();
        let mut alone = Game::new(id("m"), start).unwrap();
        offer(&mut alone, "r").unwrap();
        assert_eq!(alone.draw_offer().unwrap().offered_by, Side::Red);
        decline(&mut alone, "r");
        assert_eq!(offer(&mut alone, "r"), Err(ErrorCode::Forbidden));
    }

    /// CXA 4.3, 22.1 và 8.1.3.
    #[test]
    fn cxa_draw_offers_wait_and_stay_balanced() {
        // Cờ thế không có 25 hiệp đầu.
        let mut cells = vec![0i8; 90];
        (cells[3], cells[85], cells[0], cells[81]) = (-1, 1, -5, 5);
        let mut start = setup("r", "b");
        start.ruleset = Ruleset::Cxa2020;
        start.initial_board = Some(cells.try_into().unwrap());
        start.initial_turn = Some(Side::Red);
        let mut game = Game::new(id("m"), start).unwrap();
        assert_eq!(offer(&mut game, "b"), Err(ErrorCode::WrongTurn));
        offer(&mut game, "r").unwrap();
        decline(&mut game, "b");
        assert_eq!(offer(&mut game, "r"), Err(ErrorCode::Forbidden));
        // Đen đề nghị một lần thì Đỏ lại được đề nghị.
        step(&mut game, "a0a1");
        offer(&mut game, "b").unwrap();
        decline(&mut game, "r");
        step(&mut game, "a9a8");
        offer(&mut game, "r").unwrap();

        // Từ khai cuộc: được đề nghị từ hiệp 26.
        let mut start = setup("r", "b");
        start.ruleset = Ruleset::Cxa2020;
        let mut game = Game::new(id("m"), start).unwrap();
        while game.pos.ply() < Position::EARLY_PLIES {
            for who in ["r", "b"] {
                assert_eq!(offer(&mut game, who), Err(ErrorCode::Forbidden));
            }
            let next = game.pos.legal_moves().into_iter().find(|&mv| {
                game.pos.make(mv);
                let fresh = game.pos.repetitions() == 1 && !game.pos.in_check();
                game.pos.unmake();
                fresh
            });
            let mv = wire_move(next.unwrap());
            game.change(Change::Move { mv }).unwrap();
        }
        offer(&mut game, "r").unwrap();
    }

    #[test]
    fn replay_rejects_a_damaged_log() {
        let (mut game, t0) = started(setup("r", "b"));
        let mut events = Vec::new();
        for (rev, (who, m)) in (1..).zip([("r", "h2e2"), ("b", "h7e7"), ("r", "b0c2")]) {
            let change = act(&mut game, who, mv(m), t0 + secs(rev));
            events.push(Event {
                rev,
                by: Some(id(who)),
                change,
                clock: game.saved_clock(t0 + secs(rev)),
                at_ms: 0,
            });
        }
        let replay = |events: &[Event]| Game::replay(id("DT01"), setup("r", "b"), EDITION, events);
        let loaded = replay(&events).unwrap();
        assert_eq!(loaded.snapshot(), game.snapshot());
        assert_eq!(loaded.deadline(), None);

        assert!(replay(&[events[0].clone(), events[2].clone()]).is_err());
        let mut no_clock = events.clone();
        no_clock[2].clock = None;
        assert!(replay(&no_clock).is_err());
        // Tăng giờ, đổi giờ bên không đi, hoặc báo hết giờ khi còn giờ.
        for (at, red, black) in [(1, 0, 60_000), (1, 1, 0), (2, 1, 0), (2, 0, 1)] {
            let mut wrong = events.clone();
            let clock = wrong[at].clock.as_mut().unwrap();
            clock.red_ms += red * 60_000;
            clock.black_ms += black;
            assert!(replay(&wrong).is_err(), "{at} {red} {black}");
        }
        let mut early = events.clone();
        early[2].change = Change::Timeout { side: Side::Red };
        assert!(replay(&early).is_err());
        let mut illegal = events;
        illegal[1].change = Change::Move {
            mv: "a0a9".parse().unwrap(),
        };
        assert!(replay(&illegal).is_err());
    }
}
