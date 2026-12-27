//! Chơi ngẫu nhiên qua Host thật, tắt máy bất chợt, rồi đối chiếu với một mô hình đơn giản.
//!
//! Mô hình viết lại quy ước lệnh trong README của crate, không gọi mã của Host. Mặc định
//! chạy ít. Đặt `DT_SOAK=50` để chạy gấp 50 lần.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use dt_host::{Change, Event, Host, SavedClock, Setup, Start, TimeControl};
use dt_protocol::{
    Action, Command, DrawAction, DrawCommand, DrawOffer, ErrorCode, Id, Receipt, Ruleset, Side,
    Snapshot, Status, Winner, WireCommand, V1,
};
use dt_rules::{Color, Pace, Position};

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as usize
    }

    fn pick<T: Clone>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())].clone()
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("dt-soak-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn db(&self) -> PathBuf {
        self.0.join("games.sqlite")
    }

    fn wal(&self) -> PathBuf {
        self.0.join("games.sqlite-wal")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn other(side: Side) -> Side {
    match side {
        Side::Red => Side::Black,
        Side::Black => Side::Red,
    }
}

fn beats(loser: Side) -> Winner {
    match loser {
        Side::Red => Winner::Black,
        Side::Black => Winner::Red,
    }
}

/// Giờ của mô hình. Mốc chạy chỉ biết nằm trong khoảng `since`, vì Host tự lấy giờ.
#[derive(Clone, Copy)]
struct Time {
    control: TimeControl,
    /// Mili giây còn lại lúc bắt đầu chạy, Đỏ trước.
    left: [u64; 2],
    since: Option<(Instant, Instant)>,
}

impl Time {
    /// Ít nhất và nhiều nhất bao nhiêu mili giây đã trôi, khi giờ thật nằm trong `at`.
    fn spent(&self, at: (Instant, Instant)) -> (u64, u64) {
        self.since.map_or((0, 0), |(low, high)| {
            let least = at.0.saturating_duration_since(high).as_millis() as u64;
            let most = at.1.saturating_duration_since(low).as_millis() as u64;
            // Số ghi xuống được làm tròn lên từng mili giây.
            (least.saturating_sub(1), most + 1)
        })
    }
}

struct Model {
    id: Id,
    setup: Setup,
    pos: Position,
    status: Status,
    result: Option<(Winner, String)>,
    time: Option<Time>,
    offer: Option<DrawOffer>,
    offers: Vec<Side>,
    /// Trạng thái sau mỗi rev, để đối chiếu khi mất phần cuối tệp.
    past: Vec<(Snapshot, Option<DrawOffer>)>,
    answered: Vec<(Id, WireCommand, Receipt)>,
    requests: u32,
}

impl Model {
    fn rev(&self) -> u64 {
        self.past.len() as u64 - 1
    }

    fn turn(&self) -> Side {
        match self.pos.turn() {
            Color::Red => Side::Red,
            Color::Black => Side::Black,
        }
    }

    fn holds(&self, who: &Id, side: Side) -> bool {
        let seat = match side {
            Side::Red => &self.setup.red,
            Side::Black => &self.setup.black,
        };
        who == seat
    }

    /// Điều Host phải làm với lệnh này. `Err(_, false)` là không giữ biên nhận.
    fn expect(&self, who: &Id, command: &WireCommand) -> Result<Change, (ErrorCode, bool)> {
        let alone = self.setup.red == self.setup.black;
        let casual = self.setup.ruleset == Ruleset::CasualV1;
        let kept = |e| Err((e, true));
        let turn = self.turn();
        let own = if self.holds(who, turn) {
            turn
        } else {
            other(turn)
        };
        if !self.holds(who, own) {
            return Err((ErrorCode::Forbidden, false));
        }
        let rev = match command {
            WireCommand::Game(c) => c.expected_rev,
            WireCommand::Draw(c) => c.expected_rev,
        };
        if let WireCommand::Game(c) = command {
            let banned = match c.action {
                Action::Undo {} => !(casual && self.setup.allow_undo),
                Action::Pause {} => !casual && !alone && self.setup.control.is_some(),
                _ => false,
            };
            if banned {
                return Err((ErrorCode::Forbidden, false));
            }
        }
        if rev != self.rev() {
            return kept(ErrorCode::StaleRev);
        }
        if self.status == Status::Finished {
            return kept(ErrorCode::Finished);
        }
        let paused = self.status == Status::Paused;
        match command {
            WireCommand::Game(c) => match c.action {
                Action::Resign {} => Ok(Change::Resign { side: own }),
                Action::Resume {} if paused => Ok(Change::Resume),
                _ if paused => kept(ErrorCode::Paused),
                Action::Resume {} => kept(ErrorCode::Forbidden),
                Action::Pause {} => Ok(Change::Pause),
                Action::Undo {} => {
                    let plies = if own == turn && !alone { 2 } else { 1 };
                    if (self.pos.ply() as u32) < plies {
                        return kept(ErrorCode::Forbidden);
                    }
                    Ok(Change::Undo { plies })
                }
                Action::Move { .. } if own != turn => kept(ErrorCode::WrongTurn),
                Action::Move { mv } => {
                    if self.pos.is_legal(String::from(mv).parse().unwrap()) {
                        Ok(Change::Move { mv })
                    } else {
                        kept(ErrorCode::IllegalMove)
                    }
                }
            },
            WireCommand::Draw(_) if paused => kept(ErrorCode::Paused),
            WireCommand::Draw(c) => match (&c.action, self.offer) {
                (DrawAction::OfferDraw {}, None) => {
                    let count = |side| self.offers.iter().filter(|&&s| s == side).count();
                    match self.setup.ruleset {
                        Ruleset::CasualV1 => {}
                        Ruleset::Wxf2018 => {
                            if !alone && (own == turn || self.pos.ply() == 0) {
                                return kept(ErrorCode::WrongTurn);
                            }
                            if self.offers.last() == Some(&own) {
                                return kept(ErrorCode::Forbidden);
                            }
                        }
                        Ruleset::Cxa2020 => {
                            if self.pos.from_opening() && self.pos.ply() < 50 {
                                return kept(ErrorCode::Forbidden);
                            }
                            if own != turn {
                                return kept(ErrorCode::WrongTurn);
                            }
                            if count(own) > count(other(own)) {
                                return kept(ErrorCode::Forbidden);
                            }
                        }
                    }
                    Ok(Change::OfferDraw { side: own })
                }
                (&DrawAction::AnswerDraw { accept }, Some(offer))
                    if self.holds(who, other(offer.offered_by)) =>
                {
                    let side = other(offer.offered_by);
                    Ok(Change::AnswerDraw { side, accept })
                }
                _ => kept(ErrorCode::Forbidden),
            },
        }
    }

    fn apply(&mut self, change: Change) {
        let next = self.rev() + 1;
        let mut result = None;
        match change {
            Change::Move { mv } => {
                let mover = self.turn();
                self.pos
                    .try_make(String::from(mv).parse().unwrap())
                    .unwrap();
                if self.offer.is_some_and(|o| o.offered_by != mover) {
                    self.offer = None;
                }
                let rapid = self.setup.control.is_some_and(|c| c.base_s.get() <= 900);
                let pace = if rapid { Pace::Rapid } else { Pace::Standard };
                let ruleset = self.setup.ruleset.as_str().parse().unwrap();
                result = self.pos.outcome_at(ruleset, pace).map(|end| {
                    let winner = match end.winner {
                        dt_rules::Winner::Red => Winner::Red,
                        dt_rules::Winner::Black => Winner::Black,
                        dt_rules::Winner::Draw => Winner::Draw,
                    };
                    (winner, end.reason.as_str())
                });
            }
            Change::Undo { plies } => {
                for _ in 0..plies {
                    self.pos.unmake().unwrap();
                }
                self.offer = None;
            }
            Change::Pause => self.status = Status::Paused,
            Change::Resume => self.status = Status::Active,
            Change::Resign { side } => result = Some((beats(side), "resign")),
            Change::Timeout { side } => result = Some((beats(side), "timeout")),
            Change::OfferDraw { side } => {
                self.offers.push(side);
                self.offer = Some(DrawOffer {
                    offered_by: side,
                    offer_rev: next,
                });
            }
            Change::AnswerDraw { accept, .. } => {
                self.offer = None;
                result = accept.then_some((Winner::Draw, "agreement"));
            }
        }
        if let Some((winner, reason)) = result {
            self.status = Status::Finished;
            self.result = Some((winner, reason.to_owned()));
            self.offer = None;
        }
    }

    /// Kiểm số giờ của sự kiện vừa ghi trong khoảng `at`, rồi lấy đó làm mốc mới.
    fn tick(&mut self, before: Side, event: &Event, at: (Instant, Instant), context: &str) {
        let Some(mut time) = self.time else {
            assert_eq!(event.clock, None, "{context}");
            return;
        };
        let clock = event.clock.expect(context);
        assert_eq!(clock.turn, self.turn(), "{context}");
        assert_eq!(clock.control, time.control, "{context}");
        let now = [clock.red_ms, clock.black_ms];
        let (own, idle) = (before as usize, other(before) as usize);
        assert_eq!(now[idle], time.left[idle], "{context}");
        let (least, most) = time.spent(at);
        if let Change::Timeout { side } = event.change {
            assert_eq!((side, now[own]), (before, 0), "{context}");
            assert!(most >= time.left[own], "xử thua sớm, {context}");
        } else {
            let bonus = match event.change {
                Change::Move { .. } => u64::from(time.control.increment_s) * 1000,
                _ => 0,
            };
            let used = (time.left[own] + bonus)
                .checked_sub(now[own])
                .expect(context);
            assert!(
                (least..=most).contains(&used),
                "mất {used} ms, đúng ra {least}..{most}, {context}"
            );
        }
        time.left = now;
        time.since = (self.status == Status::Active).then_some(at);
        self.time = Some(time);
    }

    fn check(&self, state: &dt_host::MatchState, context: &str) {
        let s = &state.snapshot;
        s.validate().expect(context);
        assert_eq!(s.status, self.status, "{context}");
        assert_eq!(s.ply as usize, self.pos.ply(), "{context}");
        assert_eq!(s.turn, self.turn(), "{context}");
        assert_eq!(s.board.cells(), self.pos.board(), "{context}");
        assert_eq!(s.check, self.pos.in_check(), "{context}");
        let text = |mv: dt_rules::Move| mv.to_string();
        let sent = |moves: &[dt_protocol::Move]| -> Vec<String> {
            moves.iter().map(|&mv| mv.into()).collect()
        };
        let played: Vec<String> = self.pos.moves().map(text).collect();
        assert_eq!(sent(&s.history), played, "{context}");
        let mut legal: Vec<String> = match self.status {
            Status::Active => self.pos.legal_moves().into_iter().map(text).collect(),
            _ => Vec::new(),
        };
        legal.sort();
        assert_eq!(sent(&s.legal), legal, "{context}");
        let result = s.winner.zip(s.reason.clone());
        assert_eq!(result, self.result, "{context}");
        assert_eq!(state.draw_offer, self.offer, "{context}");
        assert_eq!(state.setup, self.setup, "{context}");
    }
}

/// Một tệp ván với vài ván chơi xen kẽ.
struct World {
    seed: u64,
    rng: Rng,
    /// Đứng trước `dir` để tệp đã đóng rồi mới xóa thư mục.
    host: Option<Host>,
    dir: Dir,
    games: Vec<Model>,
    /// Ván nào được ghi, theo đúng thứ tự ghi, kể cả lần tạo.
    /// Số thứ hai là lần mở lại đã ghi nó.
    log: Vec<(usize, Option<usize>)>,
    reopening: Option<usize>,
    steps: usize,
}

impl World {
    fn new(seed: u64, hurried: bool) -> Self {
        let mut rng = Rng::new(seed);
        let dir = Dir::new();
        let host = Host::open(dir.db()).unwrap();
        let mut world = Self {
            seed,
            dir,
            host: Some(host),
            games: Vec::new(),
            log: Vec::new(),
            reopening: None,
            steps: 0,
            rng: Rng::new(seed ^ 0xabcd),
        };
        for n in 0..3 {
            world.create(n, setup(&mut rng, seed as usize + n, hurried));
        }
        world
    }

    fn host(&self) -> &Host {
        self.host.as_ref().unwrap()
    }

    fn create(&mut self, n: usize, setup: Setup) {
        let name = id(&format!("game-{n}"));
        let low = Instant::now();
        let state = self.host().create(&name, setup.clone()).unwrap();
        let at = (low, Instant::now());
        let color = |side| match side {
            Side::Red => Color::Red,
            Side::Black => Color::Black,
        };
        let pos = match (&setup.initial_board, setup.initial_turn) {
            (Some(board), Some(turn)) => {
                Position::from_board(board.cells().try_into().unwrap(), color(turn)).unwrap()
            }
            _ => Position::initial(),
        };
        let mut setup = setup;
        setup.allow_undo &= setup.ruleset == Ruleset::CasualV1;
        let model = Model {
            id: name,
            time: setup.control.map(|control| Time {
                control,
                left: [u64::from(control.base_s.get()) * 1000; 2],
                since: Some(at),
            }),
            setup,
            pos,
            status: Status::Active,
            result: None,
            offer: None,
            offers: Vec::new(),
            past: vec![(state.snapshot.clone(), None)],
            answered: Vec::new(),
            requests: 0,
        };
        assert_eq!(state.snapshot.rev, 0);
        model.check(&state, &format!("hạt {}, tạo ván {n}", self.seed));
        self.games.push(model);
        self.log.push((n, self.reopening));
    }

    fn context(&self, n: usize) -> String {
        let game = &self.games[n];
        format!(
            "hạt {}, bước {}, ván {n} ({}), rev {}, {}",
            self.seed,
            self.steps,
            game.setup.ruleset.as_str(),
            game.rev(),
            game.pos.fen()
        )
    }

    /// Ghi nhận sự kiện mới của ván `n`, đã xảy ra trong khoảng `at`.
    fn record(&mut self, n: usize, change: Change, by: Option<&Id>, at: (Instant, Instant)) {
        let context = format!("{} {change:?}", self.context(n));
        let history = self.host().history(&self.games[n].id).unwrap();
        let game = &mut self.games[n];
        let event = &history[game.past.len() - 1];
        assert_eq!(event.change, change, "{context}");
        assert_eq!(event.by.as_ref(), by, "{context}");
        assert_eq!(event.rev, game.rev() + 1, "{context}");
        let turn = game.turn();
        game.apply(change);
        game.tick(turn, event, at, &context);
        // Ảnh đúng rev này có thể đã qua, nên dựng từ mô hình khi đối chiếu ở `sync`.
        let mut snapshot = game.past[0].0.clone();
        snapshot.rev = event.rev;
        game.past.push((snapshot, game.offer));
        self.log.push((n, self.reopening));
    }

    /// Đọc trạng thái ván `n`, nhận ra lúc Host tự xử hết giờ.
    fn sync(&mut self, n: usize, low: Instant) {
        let state = self.host().state(&self.games[n].id).unwrap();
        let at = (low, Instant::now());
        if state.snapshot.rev == self.games[n].rev() + 1 {
            assert_eq!(state.snapshot.reason.as_deref(), Some("timeout"));
            let side = self.games[n].turn();
            self.record(n, Change::Timeout { side }, None, at);
        }
        let context = self.context(n);
        let game = &mut self.games[n];
        assert_eq!(state.snapshot.rev, game.rev(), "{context}");
        game.check(&state, &context);
        game.past.last_mut().unwrap().0 = state.snapshot;
        let Some(time) = game.time else {
            assert_eq!(state.clock, None);
            return;
        };
        let SavedClock {
            red_ms, black_ms, ..
        } = state.clock.expect(&context);
        let own = game.turn() as usize;
        let (least, most) = time.spent(at);
        let now = [red_ms, black_ms];
        assert_eq!(now[1 - own], time.left[1 - own], "{context}");
        let used = time.left[own].checked_sub(now[own]).expect(&context);
        assert!(
            (least..=most).contains(&used),
            "{used} {least}..{most}, {context}"
        );
        assert!(game.status != Status::Active || now[own] > 0, "{context}");
    }

    fn command(&mut self, n: usize) -> (Id, WireCommand) {
        let game = &mut self.games[n];
        let rng = &mut self.rng;
        game.requests += 1;
        let turn = game.turn();
        let seat = |side| match side {
            Side::Red => game.setup.red.clone(),
            Side::Black => game.setup.black.clone(),
        };
        let (mut who, mut rev) = (seat(turn), game.past.len() as u64 - 1);
        let square = |rng: &mut Rng| dt_protocol::Square::from_index(rng.below(90) as u8).unwrap();
        let any = |rng: &mut Rng| {
            let side = rng.pick(&[turn, other(turn)]);
            match side {
                Side::Red => game.setup.red.clone(),
                Side::Black => game.setup.black.clone(),
            }
        };
        let mut action = Action::Resume {};
        let roll = rng.below(100);
        let draw = match roll {
            0..=7 => {
                who = any(rng);
                Some(DrawAction::OfferDraw {})
            }
            8..=17 => {
                who = any(rng);
                let accept = rng.below(12) == 0;
                Some(DrawAction::AnswerDraw { accept })
            }
            _ => None,
        };
        if draw.is_none() {
            action = match roll {
                18..=20 => Action::Pause {},
                21..=25 => Action::Undo {},
                26..=27 => Action::Resume {},
                28 if rng.below(4) == 0 => Action::Resign {},
                29..=31 => loop {
                    if let Ok(mv) = dt_protocol::Move::new(square(rng), square(rng)) {
                        break Action::Move { mv };
                    }
                },
                _ if game.status == Status::Paused => Action::Resume {},
                _ => {
                    let legal = game.pos.legal_moves();
                    if legal.is_empty() {
                        Action::Pause {}
                    } else {
                        let mv = rng.pick(&legal).to_string().parse().unwrap();
                        Action::Move { mv }
                    }
                }
            };
            if roll < 35 {
                who = any(rng);
            }
        }
        match rng.below(40) {
            0 => who = id("người lạ"),
            1 => rev += 1,
            2 => rev = rev.saturating_sub(1),
            _ => {}
        }
        let request_id = id(&format!("q{}", game.requests));
        let match_id = game.id.clone();
        let command = match draw {
            Some(action) => WireCommand::Draw(DrawCommand {
                v: V1,
                match_id,
                expected_rev: rev,
                request_id,
                action,
            }),
            None => WireCommand::Game(Command {
                v: V1,
                match_id,
                expected_rev: rev,
                request_id,
                action,
            }),
        };
        (who, command)
    }

    fn step(&mut self) {
        self.steps += 1;
        let n = self.rng.below(self.games.len());
        let low = Instant::now();
        self.sync(n, low);
        let (who, command) = self.command(n);
        let low = Instant::now();
        let receipt = self.host().submit_wire(&who, command.clone()).unwrap();
        let at = (low, Instant::now());
        receipt.validate().unwrap();

        // Hết giờ có thể xen vào ngay trước lệnh này.
        let ran_out = self.games[n].time.is_some_and(|time| {
            let own = self.games[n].turn() as usize;
            time.since.is_some() && time.spent(at).1 >= time.left[own]
        });
        if ran_out {
            let history = self.host().history(&self.games[n].id).unwrap();
            let next = history.get(self.games[n].past.len() - 1).map(|e| e.change);
            if let Some(change @ Change::Timeout { .. }) = next {
                self.record(n, change, None, at);
                // Lệnh đi trước hay sau lúc hết giờ thì đều không được đổi ván.
                assert!(!receipt.ok, "{}", self.context(n));
                self.sync(n, low);
                return;
            }
        }
        let context = format!("{} {who:?} {command:?}", self.context(n));
        let expected = self.games[n].expect(&who, &command);
        match expected {
            Ok(change) => {
                assert_eq!(receipt.error, None, "{context}");
                assert_eq!(receipt.applied_rev, Some(self.games[n].rev() + 1));
                self.record(n, change, Some(&who), at);
            }
            Err((error, _)) => assert_eq!(receipt.error, Some(error), "{context}"),
        }
        if !matches!(expected, Err((_, false))) {
            self.games[n].answered.push((who, command, receipt));
        }
        self.sync(n, low);
        self.resend(n);
    }

    /// Gửi lại một lệnh cũ bất kỳ: nhận biên nhận cũ, ván không đổi.
    fn resend(&mut self, n: usize) {
        if self.games[n].answered.is_empty() || self.rng.below(5) > 0 {
            return;
        }
        let (who, mut command, receipt) = self.rng.pick(&self.games[n].answered);
        let again = self.host().submit_wire(&who, command.clone()).unwrap();
        assert_eq!(again, receipt, "{}", self.context(n));
        let (WireCommand::Game(Command { expected_rev, .. })
        | WireCommand::Draw(DrawCommand { expected_rev, .. })) = &mut command;
        *expected_rev += 7;
        let changed = self.host().submit_wire(&who, command).unwrap();
        assert_eq!(changed.error, Some(ErrorCode::IdConflict));
    }

    /// Đóng Host tử tế, hoặc chép tệp lúc đang chạy như khi mất điện, rồi mở lại.
    fn restart(&mut self, crash: bool) {
        // Một ván có thể hết giờ ngay lúc đang chép. Khi đó đọc lại rồi chép lại, để mô
        // hình khớp đúng bản sao và bản sao không lẫn hai thời điểm.
        let copy = loop {
            let low = Instant::now();
            for n in 0..self.games.len() {
                self.sync(n, low);
            }
            if !crash {
                break None;
            }
            let copy = self.copy(None);
            let same = |game: &Model| {
                let state = self.host().state(&game.id).unwrap();
                state.snapshot.rev == game.rev()
            };
            if self.games.iter().all(same) {
                break Some(copy);
            }
        };
        let low = Instant::now();
        if let Some(copy) = copy {
            let host = Host::open(copy.db());
            self.host = Some(host.unwrap());
            self.dir = copy;
        } else {
            self.host = None;
            self.host = Some(Host::open(self.dir.db()).unwrap());
        }
        let at = (low, Instant::now());
        self.reopening = Some(self.steps);
        for n in 0..self.games.len() {
            if self.games[n].status == Status::Active {
                if crash {
                    // Giờ nghĩ dở không bị trừ.
                    if let Some(time) = &mut self.games[n].time {
                        time.since = None;
                    }
                }
                let history = self.host().history(&self.games[n].id).unwrap();
                let change = history[self.games[n].past.len() - 1].change;
                match change {
                    Change::Timeout { .. } => assert!(!crash),
                    _ => assert_eq!(change, Change::Pause),
                }
                self.record(n, change, None, at);
            }
            self.sync(n, Instant::now());
            for _ in 0..3 {
                self.resend(n);
            }
        }
        self.reopening = None;
        self.check_list();
    }

    fn check_list(&self) {
        let mut list = self.host().list().unwrap();
        list.sort_by_key(|row| row.match_id.as_str().to_owned());
        assert_eq!(list.len(), self.games.len());
        for (row, game) in list.iter().zip(&self.games) {
            assert_eq!(row.match_id, game.id);
            assert_eq!((row.status, row.ply), (game.status, game.pos.ply() as u32));
            assert_eq!(row.winner, game.result.as_ref().map(|r| r.0));
        }
    }

    /// Bản sao tệp ván, cắt WAL còn `keep` byte nếu có.
    fn copy(&self, keep: Option<usize>) -> Dir {
        let copy = Dir::new();
        fs::write(copy.db(), fs::read(self.dir.db()).unwrap()).unwrap();
        let mut wal = fs::read(self.dir.wal()).unwrap();
        wal.truncate(keep.unwrap_or(wal.len()));
        fs::write(copy.wal(), wal).unwrap();
        copy
    }

    /// Mất phần cuối WAL ở chỗ bất kỳ thì tệp phải trở về đúng một lần ghi trước đó.
    fn tear(&mut self) {
        let size = fs::metadata(self.dir.wal()).unwrap().len() as usize;
        for _ in 0..4 {
            let cut = self.rng.below(size + 1);
            let copy = self.copy(Some(cut));
            let host = Host::open(copy.db()).unwrap();
            let states: Vec<_> = (0..self.games.len())
                .map_while(|n| host.state(&self.games[n].id).ok())
                .collect();
            let mut revs = Vec::new();
            for (state, game) in states.iter().zip(&self.games) {
                // Phần còn lại của nhật ký cũ, không kể lần tạm dừng do lần mở này thêm vào.
                let was = self.host().history(&game.id).unwrap();
                let now = host.history(&game.id).unwrap();
                let rev = was.iter().zip(&now).take_while(|(a, b)| a == b).count();
                let (old, offer) = &game.past[rev];
                if old.status == Status::Active {
                    assert_eq!((now.len(), now[rev].change), (rev + 1, Change::Pause));
                    assert_eq!(state.snapshot.status, Status::Paused);
                } else {
                    assert_eq!((now.len(), &state.snapshot), (rev, old));
                }
                assert_eq!(state.snapshot.history, old.history, "hạt {}", self.seed);
                assert_eq!(state.snapshot.board, old.board);
                assert_eq!(state.draw_offer, *offer);
                revs.push(rev + 1);
            }
            revs.resize(self.games.len(), 0);
            // Các ván cùng lùi về một thời điểm. Riêng những lần tạm dừng của cùng một lần
            // mở lại thì không rõ ván nào ghi trước.
            let writes: usize = revs.iter().sum();
            let count = |upto: usize, n| self.log[..upto].iter().filter(|w| w.0 == n).count();
            let group = |i: usize| self.log.get(i).and_then(|w| w.1);
            let (mut low, mut high) = (writes, writes);
            if writes > 0 && group(writes).is_some() && group(writes) == group(writes - 1) {
                while group(low - 1) == group(writes) {
                    low -= 1;
                }
                while group(high) == group(writes) {
                    high += 1;
                }
            }
            for (n, rev) in revs.iter().enumerate() {
                let range = count(low, n)..=count(high, n);
                assert!(range.contains(rev), "hạt {}, cắt ở {cut}", self.seed);
            }
        }
    }

    /// Theo dõi từ một rev bất kỳ, kể cả sau nhiều lần mở lại, thì nhận đúng nhật ký.
    fn follow(&mut self) {
        for game in &self.games {
            let history = self.host().history(&game.id).unwrap();
            let after = self.rng.below(history.len() + 2);
            let events = self.host().subscribe(&game.id, after as u64).unwrap();
            let got: Vec<Event> = events.try_iter().collect();
            assert_eq!(got, history.get(after..).unwrap_or_default());
        }
    }
}

fn setup(rng: &mut Rng, n: usize, hurried: bool) -> Setup {
    let second = TimeControl {
        base_s: 1.try_into().unwrap(),
        increment_s: 0,
    };
    let control = if hurried {
        Some(second)
    } else {
        rng.pick(&[None, Some(TimeControl::BLITZ), Some(TimeControl::STANDARD)])
    };
    let plain = Setup {
        red: id("r"),
        black: id(rng.pick(&["r", "b", "b"])),
        ruleset: Ruleset::ALL[n % 3],
        control,
        allow_undo: rng.below(3) > 0,
        initial_board: None,
        initial_turn: None,
    };
    let start = match rng.below(6) {
        0 => Start::PieceOdds {
            giver: rng.pick(&[Side::Red, Side::Black]),
            remove: Vec::new(),
            first: rng.pick(&[None, Some(Side::Red), Some(Side::Black)]),
        },
        1 => Start::MoveOdds {
            moves: vec!["h2e2".parse().unwrap(), "h0g2".parse().unwrap()],
        },
        2 => Start::Fen {
            fen: "3k5/9/9/9/r8/9/9/9/R8/4K4 w".into(),
        },
        3 => Start::Fen {
            fen: "2bak4/9/4b4/9/9/2B6/9/5n3/4A4/2BK5 b".into(),
        },
        _ => return plain,
    };
    let start = match start {
        Start::PieceOdds { giver, first, .. } => Start::PieceOdds {
            giver,
            remove: match giver {
                Side::Red => vec!["b0".into(), "h0".into()],
                Side::Black => vec!["a9".into()],
            },
            first,
        },
        other => other,
    };
    plain.starting_from(&start).unwrap()
}

fn run(seed: u64) -> Vec<String> {
    // Một phần tư số tệp chơi với một giây mỗi bên để gặp hết giờ thật.
    let hurried = seed % 4 == 3;
    let mut world = World::new(seed, hurried);
    for step in 0..240 {
        world.step();
        if hurried && world.rng.below(8) == 0 {
            thread::sleep(Duration::from_millis(world.rng.below(120) as u64));
        }
        if step % 40 == 39 {
            let crash = world.rng.below(3) > 0;
            if !hurried && crash {
                world.tear();
            }
            world.restart(crash);
            world.follow();
        }
    }
    world
        .games
        .iter()
        .map(|game| {
            let end = game.result.as_ref().map_or("còn dở", |r| r.1.as_str());
            format!("{} {end}", game.setup.ruleset.as_str())
        })
        .collect()
}

#[test]
fn random_games_survive_random_crashes() {
    let times: u64 = std::env::var("DT_SOAK").map_or(1, |n| n.parse().expect("DT_SOAK là số"));
    let next = AtomicU64::new(0);
    let mut ends: Vec<String> = thread::scope(|scope| {
        let runs: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let mut ends = Vec::new();
                    loop {
                        let seed = next.fetch_add(1, Ordering::Relaxed);
                        if seed >= 8 * times {
                            return ends;
                        }
                        ends.extend(run(seed));
                    }
                })
            })
            .collect();
        runs.into_iter().flat_map(|r| r.join().unwrap()).collect()
    });
    ends.sort();
    for group in ends.chunk_by(|a, b| a == b) {
        println!("{:>6} {}", group.len(), group[0]);
    }
}
