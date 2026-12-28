//! Local cờ úp session backed by the actual Host and SQLite.
//! With two people the same local identity holds both seats, and the shared
//! screen only gets Public. Against the machine the person holds one seat and
//! gets that seat's view. There is no private journal or draw sampler here.
use crate::co_up_accessibility::{Delivery, RevealAnnouncements, RevealCue};
use dt_host::{CoUpSetup, CoUpState, EngineSeat, Host, TimeControl};
use dt_protocol::{
    co_up::{CoUpBoard, CoUpRuleset, CoUpSnapshot, Viewer},
    Action, Command, Id, Move, Side, Square, Status, V1,
};
use std::time::{SystemTime, UNIX_EPOCH};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct CoUpSession {
    who: Id,
    state: CoUpState,
    selected: Option<Square>,
    review: Option<usize>,
    request_prefix: String,
    request_no: u64,
    announcements: RevealAnnouncements,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Update {
    pub changed: bool,
    pub reveal: Option<RevealCue>,
}

/// The screen may only show what its owner may know: Public when both seats
/// are theirs, their own seat's view when the machine holds the other one.
fn validate_view(state: &CoUpState, who: &Id) -> Result<()> {
    state.snapshot.validate()?;
    let (red, black, viewer) = match state.engine.map(|seat| seat.side) {
        None => (true, true, Viewer::Public),
        Some(Side::Black) => (true, false, Viewer::Red),
        Some(Side::Red) => (false, true, Viewer::Black),
    };
    if state.snapshot.viewer != viewer {
        return Err("Màn hình nhận sai góc nhìn của ván cờ úp.".into());
    }
    if (state.setup.red == *who) != red || (state.setup.black == *who) != black {
        return Err("Ván này không phải ván trên máy này.".into());
    }
    Ok(())
}

impl CoUpSession {
    pub fn start(host: &Host, who: Id, control: Option<TimeControl>) -> Result<Self> {
        Self::start_with(host, who, control, None)
    }

    /// `engine` is the machine's seat; the person gets the other one.
    pub fn start_with(
        host: &Host,
        who: Id,
        control: Option<TimeControl>,
        engine: Option<EngineSeat>,
    ) -> Result<Self> {
        let ordinary = host.list()?;
        let covered = host.list_co_up()?;
        let mut n = 1u32;
        let id = loop {
            let candidate = format!("CU{n:02}");
            if !ordinary.iter().any(|s| s.match_id.as_str() == candidate)
                && !covered.iter().any(|s| s.match_id.as_str() == candidate)
            {
                break Id::try_from(candidate)?;
            }
            n = n.checked_add(1).ok_or("match ID exhausted")?;
        };
        let setup = CoUpSetup {
            red: who.clone(),
            black: who.clone(),
            ruleset: CoUpRuleset::CoUpV1,
            control,
            allow_undo: false,
        };
        let Some(seat) = engine else {
            return Self::from_state(who, host.create_co_up(&id, setup)?);
        };
        host.create_co_up_vs_engine(&id, setup, seat)?;
        Self::reopen(host, who, &id)
    }

    pub fn reopen(host: &Host, who: Id, match_id: &Id) -> Result<Self> {
        let state = host.view(&who, match_id, None)?;
        Self::from_state(who, state)
    }

    fn from_state(who: Id, state: CoUpState) -> Result<Self> {
        validate_view(&state, &who)?;
        let mut announcements = RevealAnnouncements::default();
        announcements.observe(&state.snapshot, Delivery::Baseline)?;
        Ok(Self {
            who,
            state,
            selected: None,
            review: None,
            request_prefix: format!(
                "co-up-ui-{}-{}",
                std::process::id(),
                SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos()
            ),
            request_no: 0,
            announcements,
        })
    }

    pub fn state(&self) -> &CoUpState {
        &self.state
    }
    /// The machine holds the seat whose turn it is in a running game.
    pub fn machine_turn(&self) -> bool {
        self.state.snapshot.status == Status::Active
            && self
                .state
                .engine
                .is_some_and(|seat| seat.side == self.state.snapshot.turn)
    }
    pub fn selected(&self) -> Option<Square> {
        self.selected
    }
    pub fn clear_selection(&mut self) {
        self.selected = None;
    }
    pub fn review(&self) -> Option<usize> {
        self.review
    }

    pub fn board(&self) -> Result<CoUpBoard> {
        match self.review {
            None => Ok(self.state.snapshot.board.clone()),
            Some(ply) => board_at(&self.state.snapshot, ply),
        }
    }

    pub fn review_at(&mut self, ply: usize) {
        self.review = Some(ply.min(self.state.snapshot.plies.len()));
        self.selected = None;
    }

    pub fn return_live(&mut self) {
        self.review = None;
        self.selected = None;
    }

    pub fn clock_seconds(&self) -> Option<(u64, u64)> {
        self.state
            .clock
            .map(|clock| (clock.red_ms.div_ceil(1000), clock.black_ms.div_ceil(1000)))
    }

    pub fn refresh(&mut self, host: &Host) -> Result<Update> {
        let delivery = if self.review.is_some() {
            Delivery::LiveWhileReviewing
        } else {
            Delivery::Live
        };
        self.refresh_as(host, delivery)
    }

    fn refresh_as(&mut self, host: &Host, delivery: Delivery) -> Result<Update> {
        let fresh = host.view(&self.who, &self.state.snapshot.match_id, None)?;
        validate_view(&fresh, &self.who)?;
        if fresh.snapshot.match_id != self.state.snapshot.match_id
            || fresh.snapshot.rev < self.state.snapshot.rev
        {
            return Err("Host trả trạng thái cũ hoặc ván khác.".into());
        }
        let old_seconds = self.clock_seconds();
        let rev_changed = fresh.snapshot.rev != self.state.snapshot.rev;
        let reveal = self.announcements.observe(&fresh.snapshot, delivery)?;
        self.state = fresh;
        if rev_changed {
            self.selected = None;
            if let Some(ply) = self.review.as_mut() {
                *ply = (*ply).min(self.state.snapshot.plies.len());
            }
        }
        Ok(Update {
            changed: rev_changed || old_seconds != self.clock_seconds(),
            reveal,
        })
    }

    pub fn choose(&mut self, host: &Host, square: Square) -> Result<Update> {
        if self.review.is_some()
            || self.state.snapshot.status != Status::Active
            || self.machine_turn()
        {
            return Ok(Update::default());
        }
        let old = self.selected;
        if let Some(from) = old {
            if from == square {
                self.selected = None;
                return Ok(Update {
                    changed: true,
                    reveal: None,
                });
            }
            if let Ok(mv) = Move::new(from, square) {
                if self.state.snapshot.legal.contains(&mv) {
                    return self.intent(host, Action::Move { mv });
                }
            }
        }
        self.selected = self
            .state
            .snapshot
            .legal
            .iter()
            .any(|mv| mv.from() == square)
            .then_some(square);
        Ok(Update {
            changed: old != self.selected,
            reveal: None,
        })
    }

    pub fn drag_to(&mut self, host: &Host, from: Square, to: Square) -> Result<Update> {
        if self.review.is_some()
            || self.state.snapshot.status != Status::Active
            || self.machine_turn()
        {
            return Ok(Update::default());
        }
        if from == to {
            let changed = self.selected.take().is_some();
            return Ok(Update {
                changed,
                reveal: None,
            });
        }
        let mv = Move::new(from, to)?;
        if !self.state.snapshot.legal.contains(&mv) {
            self.selected = None;
            return Err("Đích không hợp lệ; quân trở về vị trí cũ.".into());
        }
        self.intent(host, Action::Move { mv })
    }

    pub fn intent(&mut self, host: &Host, action: Action) -> Result<Update> {
        if self.review.is_some() {
            return Err("Đang xem kỳ phổ; hãy về trực tiếp.".into());
        }
        if matches!(action, Action::Undo {}) {
            return Err("Cờ úp không cho đi lại.".into());
        }
        if let Action::Move { mv } = action {
            if self.state.snapshot.status != Status::Active
                || !self.state.snapshot.legal.contains(&mv)
            {
                return Err("Nước đi không hợp lệ hoặc ván không đang chạy.".into());
            }
        }
        self.request_no = self
            .request_no
            .checked_add(1)
            .ok_or("request ID exhausted")?;
        let command = Command {
            v: V1,
            match_id: self.state.snapshot.match_id.clone(),
            expected_rev: self.state.snapshot.rev,
            request_id: format!("{}-{}", self.request_prefix, self.request_no).try_into()?,
            action,
        };
        let receipt = host.submit(&self.who, command)?;
        receipt.validate()?;
        self.selected = None;
        if !receipt.ok {
            // A rejection can update our baseline, but never retries the user's
            // intent at a new rev or animates a different accepted action.
            self.refresh_as(host, Delivery::Baseline)?;
            return Err(format!("Host từ chối: {:?}", receipt.error).into());
        }
        let update = self.refresh_as(host, Delivery::Live)?;
        if receipt.applied_rev != Some(self.state.snapshot.rev) {
            // A later state arrived before refresh; never invent an animation
            // for the user's earlier action.
            return Ok(Update {
                changed: update.changed,
                reveal: None,
            });
        }
        Ok(update)
    }
}

/// Derive a historical *board only* from the validated, filtered projection.
/// Never read Host journal or reconstruct an unknown captured identity.
pub fn board_at(snapshot: &CoUpSnapshot, ply: usize) -> Result<CoUpBoard> {
    snapshot.validate()?;
    if ply > snapshot.plies.len() {
        return Err("Kỳ phổ ngoài số nước đã đi.".into());
    }
    let mut cells = CoUpBoard::initial().cells().to_vec();
    for record in snapshot.plies.iter().take(ply) {
        let from = record.mv.from().index();
        let to = record.mv.to().index();
        cells[to] = record.revealed.unwrap_or(cells[from]);
        cells[from] = 0;
    }
    Ok(CoUpBoard::try_from(cells)?)
}
