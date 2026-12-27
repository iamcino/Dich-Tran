use std::time::Instant;

use dt_protocol::{
    Action, Board, ErrorCode, Id, Move, Ruleset, Side, Snapshot, Square, Status, Winner, V1,
};
use dt_rules::{Color, Pace, Position};
use serde::{Deserialize, Serialize};

use crate::clock::{opposite, Clock, SavedClock, TimeControl, REASON_TIMEOUT};

/// Giá trị của trường `reason` khi một bên nhận thua.
pub const REASON_RESIGN: &str = "resign";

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
}

impl Game {
    /// Ván mới tại rev 0. Đồng hồ còn dừng, xem [`Game::start_clock`].
    pub fn new(id: Id, mut setup: Setup) -> Result<Self, String> {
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
        if pos.outcome_at(rules, pace(&setup)).is_some() {
            return Err("thế tự chọn đã kết thúc".into());
        }
        let clock = setup.control.map(|c| Clock::new(c, side(pos.turn())));
        Ok(Self {
            id,
            setup,
            rules,
            pos,
            rev: 0,
            status: Status::Active,
            result: None,
            clock,
        })
    }

    /// Dựng lại ván từ nhật ký. Đồng hồ đọc lên luôn đang dừng.
    pub fn replay(id: Id, setup: Setup, events: &[Event]) -> Result<Self, String> {
        let mut game = Self::new(id, setup)?;
        for event in events {
            let was = game.status;
            game.change(event.change)
                .map_err(|e| format!("rev {}: {e}", event.rev))?;
            if event.rev != game.rev {
                return Err(format!("nhật ký thiếu rev {}", game.rev));
            }
            game.clock = match (game.clock, event.clock) {
                (None, None) => None,
                (Some(clock), Some(next)) => {
                    // Đồng hồ dựng lại không chạy, nên `now` không ảnh hưởng.
                    let prev = clock.save(Instant::now());
                    let fits = next.turn == side(game.pos.turn())
                        && clock_fits(prev, next, event.change, was);
                    if !fits {
                        return Err(format!("rev {}: đồng hồ không hợp lệ", event.rev));
                    }
                    Some(Clock::from(next))
                }
                _ => return Err(format!("rev {}: thiếu hoặc thừa đồng hồ", event.rev)),
            };
        }
        Ok(game)
    }

    pub fn setup(&self) -> &Setup {
        &self.setup
    }

    pub fn status(&self) -> Status {
        self.status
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

    /// Người này có được ra lệnh này trong ván không, chưa xét trạng thái ván.
    pub fn permits(&self, who: &Id, action: &Action) -> bool {
        let seated = *who == self.setup.red || *who == self.setup.black;
        // Chỉ trọng tài được dừng đồng hồ (WXF 6.4, CXA 22.2). Một người giữ cả
        // hai ghế thì tự làm trọng tài.
        let clock_must_run = self.rules != dt_rules::Ruleset::CasualV1
            && self.clock.is_some()
            && self.setup.red != self.setup.black;
        seated
            && match action {
                Action::Undo {} => self.setup.allow_undo,
                Action::Pause {} => !clock_must_run,
                _ => true,
            }
    }

    /// Đổi lệnh của người có quyền thành thay đổi, hoặc nêu lý do từ chối.
    pub fn decide(&self, who: &Id, action: &Action) -> Result<Change, ErrorCode> {
        let turn = side(self.pos.turn());
        let holds = |side| match side {
            Side::Red => *who == self.setup.red,
            Side::Black => *who == self.setup.black,
        };
        // Người giữ cả hai ghế luôn được coi là bên đang đến lượt.
        let own = if holds(turn) { turn } else { opposite(turn) };
        match (self.status, action) {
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
                if self.pos.ply() < plies as usize {
                    return Err(ErrorCode::Forbidden);
                }
                Ok(Change::Undo { plies })
            }
            (Status::Active, Action::Move { mv }) => {
                if !holds(turn) {
                    Err(ErrorCode::WrongTurn)
                } else if !self.pos.is_legal(rules_move(*mv)) {
                    Err(ErrorCode::IllegalMove)
                } else {
                    Ok(Change::Move { mv: *mv })
                }
            }
        }
    }

    /// Thực hiện một thay đổi tại `now`, gồm cả đồng hồ, và tăng `rev`.
    /// Khi lỗi, ván có thể đã đổi một phần, nên gọi trên bản sao.
    pub fn apply(&mut self, change: Change, now: Instant) -> Result<(), String> {
        self.change(change)?;
        let Some(clock) = &mut self.clock else {
            return Ok(());
        };
        let turn = side(self.pos.turn());
        match change {
            Change::Move { .. } => clock.press(now),
            Change::Undo { .. } => clock.set_turn(turn, now),
            Change::Resume => clock.start(now),
            Change::Pause | Change::Resign { .. } => clock.stop(now),
            Change::Timeout { .. } => {
                // `stop` từ chối đồng hồ đã hết giờ, nên chốt số giờ bằng bản ghi.
                *clock = Clock::from(clock.save(now));
                Ok(())
            }
        }
        .map_err(|e| e.to_string())?;
        if self.status == Status::Finished && clock.is_running() {
            clock.stop(now).map_err(|e| e.to_string())?;
        }
        Ok(())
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
                self.pos
                    .try_make(rules_move(mv))
                    .map_err(|e| e.to_string())?;
                if let Some(end) = self.pos.outcome_at(self.rules, pace(&self.setup)) {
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
            }
            Change::Pause => self.status = Status::Paused,
            Change::Resume => self.status = Status::Active,
            Change::Resign { side } => self.finish(winner_over(side), REASON_RESIGN),
            Change::Timeout { side } => self.finish(winner_over(side), REASON_TIMEOUT),
        }
        self.rev += 1;
        Ok(())
    }

    fn finish(&mut self, winner: Winner, reason: &str) {
        self.status = Status::Finished;
        self.result = Some((winner, reason.to_owned()));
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

fn wire_move(mv: dt_rules::Move) -> Move {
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

fn winner_over(loser: Side) -> Winner {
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
        let replay = |events: &[Event]| Game::replay(id("DT01"), setup("r", "b"), events);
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
