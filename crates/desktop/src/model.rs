//! UI intent only. Host owns live revision, move legality and durable state.
use dt_desktop::{
    co_up_accessibility::RevealCue,
    co_up_model::{CoUpSession, Update as CoUpUpdate},
};
use dt_host::{CoUpState, Host, MatchState, Setup, Start, TimeControl};
use dt_protocol::{
    Action, Board, Command, DrawAction, DrawCommand, Id, Move, Ruleset, Side, Snapshot, Square,
    Status, WireCommand, V1,
};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

pub struct GameModel {
    host: Host,
    who: Id,
    pub live: Option<MatchState>,
    pub co_up: Option<CoUpSession>,
    pub co_up_choice: bool,
    co_up_reveal: Option<RevealCue>,
    pub selected: Option<Square>,
    pub review: Option<usize>,
    pub message: String,
    pub home: bool,
    pub time: TimeControl,
    pub ruleset: Ruleset,
    request_prefix: String,
    request_no: u64,
}
impl GameModel {
    pub fn open(path: &Path) -> Result<Self, Box<dyn std::error::Error>> {
        let host = Host::open(path)?;
        let who: Id = "local-player".to_owned().try_into()?;
        let ordinary = host.list()?;
        let covered = host.list_co_up()?;
        let latest_co_up = covered
            .iter()
            .find(|s| s.setup.red == who && s.setup.black == who);
        let co_up = if let Some(s) =
            latest_co_up.filter(|s| ordinary.first().is_none_or(|v| s.updated_ms > v.updated_ms))
        {
            Some(CoUpSession::reopen(&host, who.clone(), &s.match_id)?)
        } else {
            None
        };
        let live = if co_up.is_none() {
            ordinary
                .first()
                .map(|s| host.state(&s.match_id))
                .transpose()?
        } else {
            None
        };
        let home = live.is_none() && co_up.is_none();
        let co_up_choice = co_up.is_some();
        let time = co_up
            .as_ref()
            .and_then(|s| s.state().setup.control)
            .unwrap_or(TimeControl::RAPID);
        Ok(Self {
            host,
            who,
            live,
            co_up,
            co_up_choice,
            co_up_reveal: None,
            selected: None,
            review: None,
            message: String::new(),
            home,
            time,
            ruleset: Ruleset::CasualV1,
            request_prefix: format!(
                "ui-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
            ),
            request_no: 0,
        })
    }
    pub fn start_new(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        self.start_from(None)
    }

    /// Validate the chosen start before changing a currently open match.
    pub fn prepare_start(
        &self,
        start: Option<&Start>,
    ) -> Result<Setup, Box<dyn std::error::Error>> {
        let setup = Setup {
            red: self.who.clone(),
            black: self.who.clone(),
            ruleset: self.ruleset,
            control: Some(self.time),
            allow_undo: self.ruleset == Ruleset::CasualV1,
            initial_board: None,
            initial_turn: None,
        };
        if let Some(start) = start {
            let setup = setup.starting_from(start)?;
            let board = setup.initial_board.as_ref().ok_or("Thiếu thế bắt đầu")?;
            let turn = match setup.initial_turn.ok_or("Thiếu lượt đi")? {
                dt_protocol::Side::Red => dt_rules::Color::Red,
                dt_protocol::Side::Black => dt_rules::Color::Black,
            };
            let pos = dt_rules::Position::from_board(board.cells().try_into()?, turn)?;
            let rules = setup.ruleset.as_str().parse()?;
            let pace = if self.time.is_rapid() {
                dt_rules::Pace::Rapid
            } else {
                dt_rules::Pace::Standard
            };
            if pos.outcome_at(rules, pace).is_some() {
                return Err("Thế tự chọn đã kết thúc".into());
            }
            Ok(setup)
        } else {
            Ok(setup)
        }
    }

    pub fn start_from(&mut self, start: Option<&Start>) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up_choice {
            if start.is_some() {
                return Err("Cờ úp chưa hỗ trợ cờ chấp hoặc cờ thế.".into());
            }
            return self.create_co_up(Some(self.time));
        }
        let setup = self.prepare_start(start)?;
        self.create_match(setup)
    }

    /// A rematch is the exact original board/turn, not the last editor draft.
    pub fn rematch(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(covered) = self.co_up.as_ref() {
            let control = covered.state().setup.control;
            self.co_up_choice = true;
            return self.create_co_up(control);
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        let setup = live.setup.clone();
        self.ruleset = setup.ruleset;
        if let Some(control) = setup.control {
            self.time = control;
        }
        self.return_live();
        self.create_match(setup)
    }

    fn pause_co_up(&mut self) -> Result<(), Box<dyn std::error::Error>> {
        if let Some(session) = self.co_up.as_mut() {
            session.return_live();
            self.review = None;
            self.selected = None;
            self.co_up_reveal = None;
            if session.state().snapshot.status == Status::Active {
                session.intent(&self.host, Action::Pause {})?;
            }
        }
        Ok(())
    }
    fn create_co_up(
        &mut self,
        control: Option<TimeControl>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.pause_co_up()?;
        if self
            .live
            .as_ref()
            .is_some_and(|s| s.snapshot.status == Status::Active)
        {
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        let session = CoUpSession::start(&self.host, self.who.clone(), control)?;
        self.co_up = Some(session);
        self.live = None;
        self.co_up_reveal = None;
        self.co_up_choice = true;
        self.home = false;
        self.review = None;
        self.selected = None;
        self.message.clear();
        Ok(())
    }
    fn create_match(&mut self, setup: Setup) -> Result<(), Box<dyn std::error::Error>> {
        self.pause_co_up()?;
        if self
            .live
            .as_ref()
            .is_some_and(|s| s.snapshot.status == Status::Active)
        {
            self.return_live();
            self.intent(Action::Pause {})?;
        }
        let list = self.host.list()?;
        let covered = self.host.list_co_up()?;
        let mut n = 1u32;
        let id = loop {
            let name = format!("DT{n:02}");
            if !list.iter().any(|s| s.match_id.as_str() == name)
                && !covered.iter().any(|s| s.match_id.as_str() == name)
            {
                break Id::try_from(name)?;
            }
            n = n.checked_add(1).ok_or("match ID exhausted")?;
        };
        self.live = Some(self.host.create(&id, setup)?);
        self.co_up = None;
        self.co_up_reveal = None;
        self.co_up_choice = false;
        self.home = false;
        self.review = None;
        self.selected = None;
        self.message.clear();
        Ok(())
    }
    fn co_up_update(
        &mut self,
        f: impl FnOnce(&mut CoUpSession, &Host) -> Result<CoUpUpdate, Box<dyn std::error::Error>>,
    ) -> Result<bool, Box<dyn std::error::Error>> {
        let session = self.co_up.as_mut().ok_or("Chưa có ván cờ úp.")?;
        let result = f(session, &self.host);
        self.selected = session.selected();
        self.review = session.review();
        if self
            .co_up_reveal
            .as_ref()
            .is_some_and(|cue| !cue.matches_snapshot(&session.state().snapshot))
        {
            self.co_up_reveal = None;
        }
        match result {
            Ok(update) => {
                if update.reveal.is_some() {
                    self.co_up_reveal = update.reveal;
                }
                Ok(update.changed)
            }
            Err(e) => {
                self.co_up_reveal = None;
                Err(e)
            }
        }
    }
    pub fn refresh(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            return self.co_up_update(|session, host| session.refresh(host));
        }
        let Some(old) = self.live.as_ref() else {
            return Ok(false);
        };
        let state = self.host.state(&old.snapshot.match_id)?;
        let changed =
            old.snapshot.rev != state.snapshot.rev || clock_seconds(old) != clock_seconds(&state);
        if old.snapshot.rev != state.snapshot.rev {
            self.selected = None;
            if let Some(ply) = self.review.as_mut() {
                *ply = (*ply).min(state.snapshot.history.len());
            }
        }
        self.live = Some(state);
        Ok(changed)
    }
    /// All UI entrypoints share one capability gate. This includes legacy saved
    /// tournament setups, which may contain allow_undo=true before PR #11.
    pub fn can_undo(&self) -> bool {
        self.review.is_none()
            && self.live.as_ref().is_some_and(|live| {
                live.setup.allow_undo
                    && live.snapshot.ruleset == Ruleset::CasualV1
                    && live.snapshot.status == Status::Active
                    && live.snapshot.ply > 0
            })
    }
    /// A local request is deliberately gated before obtaining a request ID.
    /// Host still performs the authoritative seat/rev/rules check on submit.
    pub fn offer_block(&self) -> Option<&'static str> {
        let Some(live) = self.live.as_ref() else {
            return Some("Chưa có ván.");
        };
        if self.review.is_some() {
            return Some("Hãy về trực tiếp.");
        }
        if live.snapshot.status != Status::Active {
            return Some("Ván không đang chạy.");
        }
        if live.draw_offer.is_some() {
            return Some("Đã có lời đề nghị hòa.");
        }
        if live.snapshot.ruleset == Ruleset::Wxf2018 {
            // Local one-identity/two-seat games offer for the side to move;
            // PR14 WXF still forbids consecutive offers from the same side.
            let Ok(events) = self.host.history(&live.snapshot.match_id) else {
                return Some("Không đọc được kỳ phổ.");
            };
            let last = events.iter().rev().find_map(|event| match event.change {
                dt_host::Change::OfferDraw { side } => Some(side),
                _ => None,
            });
            if last == Some(live.snapshot.turn) {
                return Some("WXF: chờ đối phương đề nghị hòa trước.");
            }
        }
        if live.snapshot.ruleset == Ruleset::Cxa2020 {
            let original = live
                .setup
                .initial_board
                .as_ref()
                .map(|b| b.cells().try_into().expect("board"))
                .unwrap_or_else(|| *dt_rules::Position::initial().board());
            let first = if live.setup.initial_turn == Some(Side::Black) {
                dt_rules::Color::Black
            } else {
                dt_rules::Color::Red
            };
            if (live.snapshot.ply as usize) < dt_rules::Position::EARLY_PLIES
                && dt_rules::Position::from_board(original, first).is_ok_and(|p| p.from_opening())
            {
                return Some("CXA: chưa đủ 25 hiệp.");
            }
            let Ok(events) = self.host.history(&live.snapshot.match_id) else {
                return Some("Không đọc được kỳ phổ.");
            };
            let mut own = 0;
            let mut other = 0;
            for event in events {
                if let dt_host::Change::OfferDraw { side } = event.change {
                    if side == live.snapshot.turn {
                        own += 1;
                    } else {
                        other += 1;
                    }
                }
            }
            if own > other {
                return Some("CXA: bên này đã đề nghị nhiều hơn đối phương.");
            }
        }
        None
    }

    pub fn can_answer_draw(&self) -> bool {
        self.review.is_none()
            && self.live.as_ref().is_some_and(|live| {
                live.snapshot.status == Status::Active && live.draw_offer.is_some()
            })
    }

    pub fn draw_intent(&mut self, action: DrawAction) -> Result<(), Box<dyn std::error::Error>> {
        match action {
            DrawAction::OfferDraw {} => {
                if let Some(reason) = self.offer_block() {
                    self.message = reason.into();
                    return Ok(());
                }
            }
            DrawAction::AnswerDraw { .. } => {
                if !self.can_answer_draw() {
                    self.message = "Chỉ trả lời hòa trong ván đang chạy.".into();
                    return Ok(());
                }
            }
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        let command = DrawCommand {
            v: V1,
            match_id: live.snapshot.match_id.clone(),
            expected_rev: live.snapshot.rev,
            request_id: format!("{}-{}", self.request_prefix, self.request_no).try_into()?,
            action,
        };
        let receipt = self
            .host
            .submit_wire(&self.who, WireCommand::Draw(command))?;
        self.finish_receipt(receipt)
    }

    pub fn intent(&mut self, action: Action) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.intent(host, action))?;
            self.message.clear();
            return Ok(());
        }
        if self.review.is_some() {
            self.message = "Đang xem kỳ phổ; hãy về trực tiếp.".into();
            return Ok(());
        }
        if matches!(action, Action::Undo {}) && !self.can_undo() {
            return Ok(());
        }
        let Some(live) = self.live.as_ref() else {
            return Ok(());
        };
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        let command = Command {
            v: V1,
            match_id: live.snapshot.match_id.clone(),
            expected_rev: live.snapshot.rev,
            request_id: format!("{}-{}", self.request_prefix, self.request_no).try_into()?,
            action,
        };
        let receipt = self.host.submit(&self.who, command)?;
        self.finish_receipt(receipt)
    }

    fn finish_receipt(
        &mut self,
        receipt: dt_protocol::Receipt,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.message = if receipt.ok {
            String::new()
        } else {
            format!(
                "Host từ chối: {:?}",
                receipt.error.unwrap_or(dt_protocol::ErrorCode::Forbidden)
            )
        };
        // Never rebases/retries an intent with a new rev; refresh authoritative state.
        self.refresh()?;
        self.selected = None;
        if receipt.ok {
            Ok(())
        } else {
            Err(self.message.clone().into())
        }
    }
    pub fn choose(&mut self, square: Square) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.choose(host, square))?;
            self.message.clear();
            return Ok(());
        }
        if self.review.is_some() {
            return Ok(());
        }
        let Some(snapshot) = self.snapshot() else {
            return Ok(());
        };
        if snapshot.status != Status::Active {
            return Ok(());
        }
        if let Some(from) = self.selected {
            if from == square {
                self.selected = None;
                return Ok(());
            }
            if let Ok(mv) = Move::new(from, square) {
                if snapshot.legal.contains(&mv) {
                    return self.intent(Action::Move { mv });
                }
            }
        }
        if snapshot.legal.iter().any(|m| m.from() == square) {
            self.selected = Some(square);
        } else {
            self.selected = None;
        }
        Ok(())
    }
    pub fn drag_to(&mut self, from: Square, to: Square) -> Result<(), Box<dyn std::error::Error>> {
        if self.co_up.is_some() {
            self.co_up_update(|session, host| session.drag_to(host, from, to))?;
            self.message.clear();
            return Ok(());
        }
        if self.review.is_some() {
            return Ok(());
        }
        let Some(live) = self.snapshot() else {
            return Ok(());
        };
        let Ok(mv) = Move::new(from, to) else {
            return Ok(());
        };
        if live.legal.contains(&mv) {
            self.intent(Action::Move { mv })?;
        } else {
            self.message = "Đích không hợp lệ; quân trở về vị trí cũ.".into();
            self.selected = None;
        }
        Ok(())
    }
    /// Total elapsed thinking time from the authoritative clock and committed
    /// move events, including increments even when a later undo removes a ply.
    pub fn elapsed_ms(&self) -> Option<u64> {
        if let Some(covered) = self.co_up_state() {
            let clock = covered.clock?;
            return Some(
                u64::from(clock.control.base_s.get())
                    .saturating_mul(2000)
                    .saturating_add(
                        u64::from(covered.snapshot.ply)
                            .saturating_mul(u64::from(clock.control.increment_s) * 1000),
                    )
                    .saturating_sub(clock.red_ms.saturating_add(clock.black_ms)),
            );
        }
        let live = self.live.as_ref()?;
        let clock = live.clock?;
        let count = self
            .host
            .history(&live.snapshot.match_id)
            .ok()?
            .iter()
            .filter(|e| matches!(e.change, dt_host::Change::Move { .. }))
            .count() as u64;
        Some(
            u64::from(clock.control.base_s.get())
                .saturating_mul(2000)
                .saturating_add(count.saturating_mul(u64::from(clock.control.increment_s) * 1000))
                .saturating_sub(clock.red_ms.saturating_add(clock.black_ms)),
        )
    }
    pub fn snapshot(&self) -> Option<&Snapshot> {
        self.live.as_ref().map(|s| &s.snapshot)
    }
    pub fn board(&self) -> Option<Board> {
        let s = self.snapshot()?;
        let Some(ply) = self.review else {
            return Some(s.board.clone());
        };
        let mut board = s
            .initial_board
            .as_ref()
            .map(|b| b.cells().to_vec())
            .unwrap_or_else(|| dt_rules::Position::initial().board().to_vec());
        for mv in s.history.iter().take(ply) {
            board[mv.to().index()] = board[mv.from().index()];
            board[mv.from().index()] = 0;
        }
        Board::try_from(board).ok()
    }
    pub fn review_back(&mut self) {
        if let Some(session) = self.co_up.as_mut() {
            session.review_at(
                self.review
                    .unwrap_or(session.state().snapshot.plies.len())
                    .saturating_sub(1),
            );
            self.review = session.review();
            self.clear_selection();
            self.co_up_reveal = None;
            return;
        }
        if let Some(s) = self.snapshot() {
            self.review = Some(self.review.unwrap_or(s.history.len()).saturating_sub(1));
            self.selected = None;
        }
    }
    pub fn review_forward(&mut self) {
        if let Some(session) = self.co_up.as_mut() {
            if let Some(ply) = self.review {
                session.review_at(ply.saturating_add(1));
                self.review = session.review();
            }
            return;
        }
        if let (Some(s), Some(p)) = (self.snapshot(), self.review) {
            self.review = Some((p + 1).min(s.history.len()));
        }
    }
    pub fn return_live(&mut self) {
        if let Some(session) = self.co_up.as_mut() {
            session.return_live();
        }
        self.co_up_reveal = None;
        self.review = None;
        self.selected = None;
    }
    pub fn co_up_state(&self) -> Option<&CoUpState> {
        self.co_up.as_ref().map(CoUpSession::state)
    }
    pub fn co_up_board(&self) -> Option<dt_protocol::co_up::CoUpBoard> {
        self.co_up.as_ref()?.board().ok()
    }
    pub fn legal_moves(&self) -> &[Move] {
        if let Some(state) = self.co_up_state() {
            &state.snapshot.legal
        } else {
            self.snapshot().map_or(&[], |s| &s.legal)
        }
    }
    pub fn match_status(&self) -> Option<Status> {
        self.co_up_state()
            .map(|s| s.snapshot.status)
            .or_else(|| self.snapshot().map(|s| s.status))
    }
    pub fn clear_selection(&mut self) {
        self.selected = None;
        if let Some(session) = self.co_up.as_mut() {
            session.clear_selection();
        }
    }
    pub fn take_co_up_reveal(&mut self) -> Option<RevealCue> {
        self.co_up_reveal.take()
    }
}
pub fn clock_seconds(s: &MatchState) -> Option<(u64, u64)> {
    s.clock
        .map(|c| (c.red_ms.div_ceil(1000), c.black_ms.div_ceil(1000)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "dt-ui-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn tournament_setup_and_undo_gate_preserve_authoritative_revision() {
        for ruleset in Ruleset::ALL {
            for time in [
                TimeControl::STANDARD,
                TimeControl::RAPID,
                TimeControl::BLITZ,
            ] {
                let temp = Temp::new();
                let mut model = GameModel::open(&temp.0.join("rules.sqlite")).unwrap();
                model.ruleset = ruleset;
                model.time = time;
                model.start_new().unwrap();
                let setup = &model.live.as_ref().unwrap().setup;
                assert_eq!(setup.control, Some(time));
                assert_eq!(setup.allow_undo, ruleset == Ruleset::CasualV1);
                assert!(!model.can_undo());
                let mv: Move = "h2e2".parse().unwrap();
                model.intent(Action::Move { mv }).unwrap();
                let original = model.snapshot().unwrap().clone();
                let requests = model.request_no;
                assert_eq!(model.can_undo(), ruleset == Ruleset::CasualV1);
                model.intent(Action::Undo {}).unwrap();
                if ruleset == Ruleset::CasualV1 {
                    assert_eq!(model.snapshot().unwrap().ply, 0);
                    assert_eq!(model.snapshot().unwrap().rev, original.rev + 1);
                } else {
                    assert_eq!(model.request_no, requests, "no forbidden request sent");
                    assert_eq!(model.snapshot().unwrap(), &original);
                }
                // Local one identity in both seats remains eligible to pause.
                model.intent(Action::Pause {}).unwrap();
                assert_eq!(model.snapshot().unwrap().status, Status::Paused);
                assert!(!model.can_undo());
            }
        }
    }
    #[test]
    fn custom_starts_use_host_and_survive_review_reopen_rematch() {
        use dt_protocol::Side;
        let scenarios = [
            (
                Start::PieceOdds {
                    giver: Side::Red,
                    remove: vec!["b0".into(), "h0".into()],
                    first: Some(Side::Black),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::MoveOdds {
                    moves: ["h2e2", "h0g2"]
                        .into_iter()
                        .map(|m| m.parse().unwrap())
                        .collect(),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::MoveOdds {
                    moves: ["h2e2", "h0g2", "i0h0"]
                        .into_iter()
                        .map(|m| m.parse().unwrap())
                        .collect(),
                },
                Side::Black,
                "h7e7",
            ),
            (
                Start::Fen {
                    fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w - - 25 12".into(),
                },
                Side::Red,
                "b7b8",
            ),
        ];
        for (start, turn, move_text) in scenarios {
            let temp = Temp::new();
            let file = temp.0.join("games.sqlite");
            let mut model = GameModel::open(&file).unwrap();
            model.start_from(Some(&start)).unwrap();
            let snap = model.snapshot().unwrap().clone();
            assert_eq!((snap.turn, snap.rev, snap.ply), (turn, 0, 0));
            assert!(snap.history.is_empty());
            assert_eq!(snap.initial_board.as_ref(), Some(&snap.board));
            assert_eq!(snap.initial_turn, Some(turn));
            assert_eq!(model.live.as_ref().unwrap().clock.unwrap().turn, turn);
            let mv = move_text.parse().unwrap();
            model.intent(Action::Move { mv }).unwrap();
            model.review_back();
            assert_eq!(model.board().unwrap(), snap.board);
            model.return_live();
            drop(model);
            let mut model = GameModel::open(&file).unwrap();
            assert_eq!(model.snapshot().unwrap().status, Status::Paused);
            assert_eq!(model.snapshot().unwrap().ply, 1);
            assert_eq!(
                model.live.as_ref().unwrap().setup.initial_board,
                Some(snap.board.clone())
            );
            model.rematch().unwrap();
            assert_eq!(model.snapshot().unwrap().board, snap.board);
            assert_eq!(model.snapshot().unwrap().turn, turn);
            assert_eq!(model.snapshot().unwrap().ply, 0);
        }
    }

    #[test]
    fn invalid_setup_does_not_pause_or_create_existing_match() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("games.sqlite")).unwrap();
        model.start_new().unwrap();
        let before = model.snapshot().unwrap().clone();
        for fen in ["9 w", "1R2k4/R8/9/9/9/9/9/9/9/3K5 b"] {
            assert!(model
                .start_from(Some(&Start::Fen { fen: fen.into() }))
                .is_err());
            assert_eq!(model.snapshot().unwrap(), &before);
            assert_eq!(model.host.list().unwrap().len(), 1);
        }
    }

    #[test]
    fn draw_offer_survives_pause_restart_and_requires_explicit_resume() {
        let temp = Temp::new();
        let file = temp.0.join("draw.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        model.start_new().unwrap();
        let start = model.snapshot().unwrap().clone();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        let offer = model.live.as_ref().unwrap().draw_offer.unwrap();
        assert_eq!(offer.offered_by, Side::Red);
        assert_eq!(offer.offer_rev, start.rev + 1);
        assert_eq!(model.snapshot().unwrap().ply, 0);
        assert_eq!(model.snapshot().unwrap().board, start.board);
        model.intent(Action::Pause {}).unwrap();
        let paused = model.snapshot().unwrap().clone();
        let requests = model.request_no;
        model
            .draw_intent(DrawAction::AnswerDraw { accept: true })
            .unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap(), &paused);
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert_eq!(model.live.as_ref().unwrap().draw_offer, Some(offer));
        assert_eq!(model.snapshot().unwrap().status, Status::Paused);
        assert!(!model.can_answer_draw());
        model.intent(Action::Resume {}).unwrap();
        assert!(model.can_answer_draw());
        let rev = model.snapshot().unwrap().rev;
        model
            .draw_intent(DrawAction::AnswerDraw { accept: true })
            .unwrap();
        let saved = model.snapshot().unwrap().clone();
        assert_eq!(
            (saved.rev, saved.ply, saved.status),
            (rev + 1, 0, Status::Finished)
        );
        assert_eq!(saved.winner, Some(dt_protocol::Winner::Draw));
        assert_eq!(saved.reason.as_deref(), Some("agreement"));
        assert!(saved.legal.is_empty());
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());
        let clock = model.live.as_ref().unwrap().clock;
        std::thread::sleep(std::time::Duration::from_millis(30));
        model.refresh().unwrap();
        assert_eq!(model.live.as_ref().unwrap().clock, clock);
        drop(model);
        let reopened = GameModel::open(&file).unwrap();
        assert_eq!(reopened.snapshot().unwrap(), &saved);
        assert!(reopened.live.as_ref().unwrap().draw_offer.is_none());
    }

    #[test]
    fn draw_decline_and_cxa_gate_use_real_match_history() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("draw.sqlite")).unwrap();
        model.start_new().unwrap();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());
        assert_eq!(model.snapshot().unwrap().ply, 0);
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .intent(Action::Move {
                mv: "h2e2".parse().unwrap(),
            })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_some());
        model
            .intent(Action::Move {
                mv: "h7e7".parse().unwrap(),
            })
            .unwrap();
        assert!(model.live.as_ref().unwrap().draw_offer.is_none());

        model.ruleset = Ruleset::Cxa2020;
        model.start_new().unwrap();
        let rev = model.snapshot().unwrap().rev;
        let requests = model.request_no;
        assert!(model.offer_block().unwrap().contains("25"));
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap().rev, rev);
        model
            .start_from(Some(&Start::Fen {
                fen: "4k4/R8/1R7/9/9/9/9/9/9/3K5 w".into(),
            }))
            .unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().unwrap().contains("nhiều hơn"));
    }

    #[test]
    fn wxf_local_draw_offer_cannot_repeat_until_other_side_offers() {
        let temp = Temp::new();
        let mut model = GameModel::open(&temp.0.join("wxf.sqlite")).unwrap();
        model.ruleset = Ruleset::Wxf2018;
        model.start_new().unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().unwrap().contains("WXF"));
        let requests = model.request_no;
        let before = model.snapshot().unwrap().clone();
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        assert_eq!(model.request_no, requests);
        assert_eq!(model.snapshot().unwrap(), &before);
        model
            .intent(Action::Move {
                mv: "h2e2".parse().unwrap(),
            })
            .unwrap();
        assert!(model.offer_block().is_none());
        model.draw_intent(DrawAction::OfferDraw {}).unwrap();
        model
            .draw_intent(DrawAction::AnswerDraw { accept: false })
            .unwrap();
        assert!(model.offer_block().is_some());
        model
            .intent(Action::Move {
                mv: "h7e7".parse().unwrap(),
            })
            .unwrap();
        assert!(model.offer_block().is_none());
    }

    #[test]
    fn actual_model_dt01_review_reopen_and_finish() {
        let temp = Temp::new();
        let file = temp.0.join("games.sqlite");
        let mut model = GameModel::open(&file).unwrap();
        assert!(model.home);
        model.start_new().unwrap();
        let fixture: Vec<Snapshot> =
            serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
        for expected in fixture.iter().take(5).skip(1) {
            let mv = expected.history.last().copied().unwrap();
            model.choose(mv.from()).unwrap();
            model.choose(mv.to()).unwrap();
            assert_eq!(model.snapshot().unwrap().board, expected.board);
        }
        model.review_back();
        model.review_back();
        assert_eq!(model.review, Some(2));
        assert_eq!(model.board().unwrap(), fixture[2].board);
        assert_eq!(model.snapshot().unwrap().rev, 4);
        model.return_live();
        assert_eq!(model.board().unwrap(), fixture[4].board);
        drop(model);
        let mut model = GameModel::open(&file).unwrap();
        assert_eq!(model.snapshot().unwrap().status, Status::Paused);
        assert_eq!(model.board().unwrap(), fixture[4].board);
        model.intent(Action::Resume {}).unwrap();
        let m: Move = "a3a4".parse().unwrap();
        model.drag_to(m.from(), m.to()).unwrap();
        assert_eq!(model.snapshot().unwrap().ply, 5);
        model.intent(Action::Resign {}).unwrap();
        let finished = model.snapshot().unwrap().clone();
        drop(model);
        let model = GameModel::open(&file).unwrap();
        assert_eq!(model.snapshot().unwrap(), &finished);
    }
}
