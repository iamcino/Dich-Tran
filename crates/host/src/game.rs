use std::{collections::HashMap, fmt, time::Instant};

use dt_protocol::{
    Action, Board, Command, ErrorCode, Id, Move, Receipt, Ruleset, Side, Snapshot, Square, Status,
    Winner, V1,
};
use dt_rules::{Color, Position};
use serde::{Deserialize, Serialize};

use crate::{Clock, SavedClock, TimeControl, REASON_TIMEOUT};

/// Local seats are issued by the trusted host, never supplied as part of a wire command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seat {
    match_id: Id,
    principal: Id,
    side: Option<Side>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    Created { allow_undo: bool },
    Command { principal: Id, command: Command },
    Timeout { loser: Side },
    Recovered,
}

/// Stored receipts include the entire original command, not just a request ID.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedReceipt {
    pub principal: Id,
    pub command: Command,
    pub receipt: Receipt,
}

/// One transaction. A rejected authorized request records its receipt without an event
/// or a new revision. The last committed snapshot and clock are retained unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub event: Option<Event>,
    pub snapshot: Snapshot,
    pub clock: SavedClock,
    pub receipt: Option<RecordedReceipt>,
}

/// Atomic durability boundary. Append either commits the entire entry or returns an
/// error and commits nothing. Implementations must reject a mismatched prior rev.
pub trait Journal {
    type Error: std::error::Error + Send + Sync + 'static;
    fn append(
        &mut self,
        previous_rev: Option<u64>,
        entry: &JournalEntry,
    ) -> Result<(), Self::Error>;
}

#[derive(Default, Debug)]
pub struct MemoryJournal {
    entries: Vec<JournalEntry>,
}
impl MemoryJournal {
    pub fn from_entries(entries: Vec<JournalEntry>) -> Self {
        Self { entries }
    }

    pub fn entries(&self) -> &[JournalEntry] {
        &self.entries
    }
}
#[derive(Debug)]
pub struct MemoryConflict;
impl fmt::Display for MemoryConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("journal revision mismatch")
    }
}
impl std::error::Error for MemoryConflict {}
impl Journal for MemoryJournal {
    type Error = MemoryConflict;
    fn append(
        &mut self,
        previous_rev: Option<u64>,
        entry: &JournalEntry,
    ) -> Result<(), Self::Error> {
        if self.entries.last().map(|e| e.snapshot.rev) != previous_rev {
            return Err(MemoryConflict);
        }
        self.entries.push(entry.clone());
        Ok(())
    }
}

#[derive(Debug)]
pub enum HostError<E> {
    Storage(E),
    InvalidJournal(&'static str),
    RevisionExhausted,
}
impl<E: fmt::Display> fmt::Display for HostError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(e) => write!(f, "storage: {e}"),
            Self::InvalidJournal(e) => write!(f, "invalid journal: {e}"),
            Self::RevisionExhausted => f.write_str("revision exhausted"),
        }
    }
}
impl<E: std::error::Error + 'static> std::error::Error for HostError<E> {}

#[derive(Clone)]
struct State {
    position: Position,
    clock: Clock,
    status: Status,
    result: Option<(Winner, String)>,
    rev: u64,
}

/// A single match: all writes require exclusive access. MatchActor supplies an actual
/// single-consumer queue and background deadline handling for interactive applications.
pub struct MatchHost<J: Journal> {
    match_id: Id,
    allow_undo: bool,
    state: State,
    committed: JournalEntry,
    receipts: HashMap<(Id, Id), RecordedReceipt>,
    journal: J,
}

impl<J: Journal> MatchHost<J> {
    pub fn new(
        match_id: Id,
        control: TimeControl,
        allow_undo: bool,
        mut journal: J,
        now: Instant,
    ) -> Result<Self, HostError<J::Error>> {
        let mut clock = Clock::new(control, Side::Red);
        clock.start(now).expect("positive base time");
        let state = State {
            position: Position::initial(),
            clock,
            status: Status::Active,
            result: None,
            rev: 0,
        };
        let committed = JournalEntry {
            event: Some(Event::Created { allow_undo }),
            snapshot: snapshot(&match_id, &state),
            clock: clock.save(now),
            receipt: None,
        };
        journal
            .append(None, &committed)
            .map_err(HostError::Storage)?;
        Ok(Self {
            match_id,
            allow_undo,
            state,
            committed,
            receipts: HashMap::new(),
            journal,
        })
    }

    /// Rebuild the board, history, state and receipts from the complete journal.
    /// Elapsed time is reconstructed from recorded millisecond clocks, never wall time.
    /// The currently loaded active game is durably paused before accepting input.
    pub fn restore(
        journal: J,
        entries: &[JournalEntry],
        now: Instant,
    ) -> Result<Self, HostError<J::Error>> {
        let invalid = HostError::InvalidJournal;
        let first = entries.first().ok_or(invalid("empty log"))?;
        let Some(Event::Created { allow_undo }) = first.event else {
            return Err(invalid("missing creation"));
        };
        let initial = State {
            position: Position::initial(),
            clock: Clock::new(first.clock.control, Side::Red),
            status: Status::Active,
            result: None,
            rev: 0,
        };
        let match_id = first.snapshot.match_id.clone();
        if snapshot(&match_id, &initial) != first.snapshot
            || initial.clock.save(now) != first.clock
            || first.receipt.is_some()
        {
            return Err(invalid("invalid creation"));
        }
        let mut host = Self {
            match_id,
            allow_undo,
            state: initial,
            committed: first.clone(),
            receipts: HashMap::new(),
            journal,
        };
        for entry in &entries[1..] {
            host.replay_entry(entry, now)?;
        }
        if host.state.status == Status::Active {
            let mut paused = host.state.clone();
            paused.status = Status::Paused;
            paused.rev = host.next_rev()?;
            // The replayed clock is stopped. Time while the process was closed is free.
            host.commit(paused, Event::Recovered, None, now)?;
        }
        Ok(host)
    }

    fn replay_entry(
        &mut self,
        entry: &JournalEntry,
        now: Instant,
    ) -> Result<(), HostError<J::Error>> {
        let invalid = HostError::InvalidJournal;
        if entry.snapshot.match_id != self.match_id
            || entry.clock.control != self.committed.clock.control
        {
            return Err(invalid("match or clock control changed"));
        }
        let mut trial = self.state.clone();
        let prev = self.committed.clock;
        if let Some(event) = &entry.event {
            trial.rev = self.next_rev()?;
            match event {
                Event::Created { .. } => return Err(invalid("duplicate creation")),
                Event::Command { principal, command } => {
                    let side = match principal.as_str() {
                        "local-red" => Side::Red,
                        "local-black" => Side::Black,
                        _ => return Err(invalid("unknown principal")),
                    };
                    if command.match_id != self.match_id
                        || command.expected_rev != self.state.rev
                        || trial.status == Status::Finished
                        || (matches!(command.action, Action::Undo {}) && !self.allow_undo)
                    {
                        return Err(invalid("invalid command in event"));
                    }
                    let expected_receipt = Receipt {
                        ok: true,
                        request_id: command.request_id.clone(),
                        applied_rev: Some(trial.rev),
                        error: None,
                    };
                    if entry.receipt.as_ref()
                        != Some(&RecordedReceipt {
                            principal: principal.clone(),
                            command: command.clone(),
                            receipt: expected_receipt,
                        })
                    {
                        return Err(invalid("event receipt mismatch"));
                    }
                    // Reconstruct the time charged to the previous turn using the saved
                    // millisecond amounts and increment from the committed command.
                    let before = remaining_ms(prev, prev.turn);
                    let after = remaining_ms(entry.clock, prev.turn);
                    let increment = if matches!(command.action, Action::Move { .. }) {
                        u64::from(prev.control.increment_s) * 1000
                    } else {
                        0
                    };
                    let elapsed = before
                        .checked_add(increment)
                        .and_then(|total| total.checked_sub(after))
                        .ok_or(invalid("clock gained unexpected time"))?;
                    if remaining_ms(prev, opposite(prev.turn))
                        != remaining_ms(entry.clock, opposite(prev.turn))
                        || (trial.status != Status::Active && elapsed != 0)
                        || (trial.status == Status::Active && elapsed >= before)
                    {
                        return Err(invalid("invalid elapsed time"));
                    }
                    if trial.status == Status::Active {
                        trial
                            .clock
                            .start(now)
                            .map_err(|_| invalid("invalid running clock"))?;
                    }
                    let at = now
                        .checked_add(std::time::Duration::from_millis(elapsed))
                        .ok_or(invalid("invalid clock duration"))?;
                    apply(&mut trial, &command.action, side, at)
                        .map_err(|_| invalid("illegal recorded command"))?;
                    if trial.clock.save(at) != entry.clock {
                        return Err(invalid("command clock mismatch"));
                    }
                }
                Event::Timeout { loser } => {
                    if trial.status != Status::Active
                        || *loser != prev.turn
                        || remaining_ms(entry.clock, *loser) != 0
                        || remaining_ms(prev, opposite(*loser))
                            != remaining_ms(entry.clock, opposite(*loser))
                        || entry.clock.turn != prev.turn
                        || entry.receipt.is_some()
                    {
                        return Err(invalid("invalid timeout"));
                    }
                    trial.status = Status::Finished;
                    trial.result = Some((other_winner(*loser), REASON_TIMEOUT.to_owned()));
                }
                Event::Recovered => {
                    if trial.status != Status::Active
                        || prev != entry.clock
                        || entry.receipt.is_some()
                    {
                        return Err(invalid("invalid recovery event"));
                    }
                    trial.status = Status::Paused;
                }
            }
            trial.clock = Clock::from(entry.clock);
            if snapshot(&self.match_id, &trial) != entry.snapshot
                || side_of(trial.position.turn()) != entry.clock.turn
            {
                return Err(invalid("snapshot does not match replay"));
            }
        } else if self.committed.snapshot != entry.snapshot
            || prev != entry.clock
            || entry.receipt.as_ref().is_none_or(|r| r.receipt.ok)
        {
            return Err(invalid("rejected request changed match"));
        }
        if let Some(r) = &entry.receipt {
            if r.receipt.validate().is_err()
                || r.command.match_id != self.match_id
                || r.command.request_id != r.receipt.request_id
                || !matches!(r.principal.as_str(), "local-red" | "local-black")
                || self
                    .receipts
                    .contains_key(&(r.principal.clone(), r.command.request_id.clone()))
            {
                return Err(invalid("invalid or duplicate receipt"));
            }
            self.receipts.insert(
                (r.principal.clone(), r.command.request_id.clone()),
                r.clone(),
            );
        }
        self.state = trial;
        self.committed = entry.clone();
        Ok(())
    }

    pub fn local_seat(&self, side: Side) -> Seat {
        let principal = match side {
            Side::Red => "local-red",
            Side::Black => "local-black",
        };
        Seat {
            match_id: self.match_id.clone(),
            principal: principal.to_owned().try_into().expect("static ID"),
            side: Some(side),
        }
    }

    pub fn spectator(&self) -> Seat {
        Seat {
            match_id: self.match_id.clone(),
            principal: "local-viewer".to_owned().try_into().expect("static ID"),
            side: None,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.committed.snapshot
    }
    pub fn clock(&self) -> &Clock {
        &self.state.clock
    }
    pub fn deadline(&self) -> Option<Instant> {
        self.state.clock.deadline()
    }
    pub fn journal(&self) -> &J {
        &self.journal
    }

    /// The same now is used for expiry, rule acceptance and clock operations.
    pub fn execute(
        &mut self,
        seat: &Seat,
        command: &Command,
        now: Instant,
    ) -> Result<Receipt, HostError<J::Error>> {
        let Some(side) = seat
            .side
            .filter(|_| seat.match_id == self.match_id && command.match_id == self.match_id)
        else {
            return Ok(rejection(command, ErrorCode::Forbidden));
        };
        if matches!(command.action, Action::Undo {}) && !self.allow_undo {
            return Ok(rejection(command, ErrorCode::Forbidden));
        }
        let key = (seat.principal.clone(), command.request_id.clone());
        if let Some(old) = self.receipts.get(&key) {
            return Ok(if &old.command == command {
                old.receipt.clone()
            } else {
                rejection(command, ErrorCode::IdConflict)
            });
        }
        let expired = self.expire(now)?;
        let error = if expired {
            Some(ErrorCode::Finished)
        } else if command.expected_rev != self.state.rev {
            Some(ErrorCode::StaleRev)
        } else if self.state.status == Status::Finished {
            Some(ErrorCode::Finished)
        } else {
            None
        };
        let mut trial = self.state.clone();
        let action_result =
            error.map_or_else(|| apply(&mut trial, &command.action, side, now), Err);
        match action_result {
            Err(e) => {
                let receipt = rejection(command, e);
                let recorded = RecordedReceipt {
                    principal: seat.principal.clone(),
                    command: command.clone(),
                    receipt: receipt.clone(),
                };
                let entry = JournalEntry {
                    event: None,
                    snapshot: self.committed.snapshot.clone(),
                    clock: self.committed.clock,
                    receipt: Some(recorded.clone()),
                };
                self.journal
                    .append(Some(self.state.rev), &entry)
                    .map_err(HostError::Storage)?;
                self.receipts.insert(key, recorded);
                Ok(receipt)
            }
            Ok(()) => {
                trial.rev = self.next_rev()?;
                let receipt = Receipt {
                    ok: true,
                    request_id: command.request_id.clone(),
                    applied_rev: Some(trial.rev),
                    error: None,
                };
                let recorded = RecordedReceipt {
                    principal: seat.principal.clone(),
                    command: command.clone(),
                    receipt: receipt.clone(),
                };
                self.commit(
                    trial,
                    Event::Command {
                        principal: seat.principal.clone(),
                        command: command.clone(),
                    },
                    Some(recorded.clone()),
                    now,
                )?;
                self.receipts.insert(key, recorded);
                Ok(receipt)
            }
        }
    }

    /// Called when the queue's deadline fires, even when nobody sends an action.
    pub fn expire(&mut self, now: Instant) -> Result<bool, HostError<J::Error>> {
        if self.state.status != Status::Active {
            return Ok(false);
        }
        let Some(loser) = self.state.clock.timed_out(now) else {
            return Ok(false);
        };
        let mut trial = self.state.clone();
        // Clock::stop rejects timeout. Restoring its saved value stops both clocks
        // without refunding elapsed time or calling press on an expired turn.
        trial.clock = Clock::from(trial.clock.save(now));
        trial.status = Status::Finished;
        trial.result = Some((other_winner(loser), REASON_TIMEOUT.to_owned()));
        trial.rev = self.next_rev()?;
        self.commit(trial, Event::Timeout { loser }, None, now)?;
        Ok(true)
    }

    fn next_rev(&self) -> Result<u64, HostError<J::Error>> {
        self.state
            .rev
            .checked_add(1)
            .ok_or(HostError::RevisionExhausted)
    }

    fn commit(
        &mut self,
        state: State,
        event: Event,
        receipt: Option<RecordedReceipt>,
        now: Instant,
    ) -> Result<(), HostError<J::Error>> {
        let entry = JournalEntry {
            event: Some(event),
            snapshot: snapshot(&self.match_id, &state),
            clock: state.clock.save(now),
            receipt,
        };
        self.journal
            .append(Some(self.state.rev), &entry)
            .map_err(HostError::Storage)?;
        self.state = state;
        self.committed = entry;
        Ok(())
    }
}

fn rejection(c: &Command, error: ErrorCode) -> Receipt {
    Receipt {
        ok: false,
        request_id: c.request_id.clone(),
        applied_rev: None,
        error: Some(error),
    }
}
fn side_of(color: Color) -> Side {
    match color {
        Color::Red => Side::Red,
        Color::Black => Side::Black,
    }
}
fn opposite(side: Side) -> Side {
    match side {
        Side::Red => Side::Black,
        Side::Black => Side::Red,
    }
}
fn remaining_ms(clock: SavedClock, side: Side) -> u64 {
    match side {
        Side::Red => clock.red_ms,
        Side::Black => clock.black_ms,
    }
}
fn other_winner(side: Side) -> Winner {
    match side {
        Side::Red => Winner::Black,
        Side::Black => Winner::Red,
    }
}
fn rule_move(mv: Move) -> dt_rules::Move {
    dt_rules::Move::new(mv.from().index() as u8, mv.to().index() as u8)
        .expect("protocol coordinates validated")
}
fn wire_move(mv: dt_rules::Move) -> Move {
    Move::new(
        Square::from_index(mv.from()).expect("rule coordinates valid"),
        Square::from_index(mv.to()).expect("rule coordinates valid"),
    )
    .expect("rules generated distinct squares")
}
fn snapshot(id: &Id, s: &State) -> Snapshot {
    let mut legal = if s.status == Status::Active {
        s.position
            .legal_moves()
            .into_iter()
            .map(wire_move)
            .collect::<Vec<_>>()
    } else {
        Vec::new()
    };
    // Canonical sample ordering is lexicographic wire notation, not Rules' native order.
    legal.sort_unstable_by_key(|m| String::from(*m));
    Snapshot {
        v: V1,
        match_id: id.clone(),
        rev: s.rev,
        ply: u32::try_from(s.position.ply()).expect("position bounded by casual-v1"),
        status: s.status,
        turn: side_of(s.position.turn()),
        board: Board::try_from(s.position.board().to_vec()).expect("valid rules board"),
        history: s.position.moves().map(wire_move).collect(),
        legal,
        check: s.position.in_check(),
        ruleset: Ruleset::CasualV1,
        reason: s.result.as_ref().map(|(_, r)| r.clone()),
        winner: s.result.as_ref().map(|(w, _)| *w),
        initial_board: None,
        initial_turn: None,
    }
}

fn apply(s: &mut State, action: &Action, side: Side, now: Instant) -> Result<(), ErrorCode> {
    match action {
        Action::Move { mv } => {
            if s.status == Status::Paused {
                return Err(ErrorCode::Paused);
            }
            if side != side_of(s.position.turn()) {
                return Err(ErrorCode::WrongTurn);
            }
            s.position
                .try_make(rule_move(*mv))
                .map_err(|_| ErrorCode::IllegalMove)?;
            s.clock.press(now).map_err(|_| ErrorCode::Finished)?;
            if let Some(outcome) = s.position.outcome(dt_rules::Ruleset::CasualV1) {
                let winner = match outcome.winner {
                    dt_rules::Winner::Red => Winner::Red,
                    dt_rules::Winner::Black => Winner::Black,
                    dt_rules::Winner::Draw => Winner::Draw,
                };
                s.clock.stop(now).map_err(|_| ErrorCode::Finished)?;
                s.status = Status::Finished;
                s.result = Some((winner, outcome.reason.as_str().to_owned()));
            }
        }
        Action::Pause {} => {
            if s.status == Status::Paused {
                return Err(ErrorCode::Paused);
            }
            s.clock.stop(now).map_err(|_| ErrorCode::Finished)?;
            s.status = Status::Paused;
        }
        Action::Resume {} => {
            if s.status != Status::Paused {
                return Err(ErrorCode::Forbidden);
            }
            s.clock.start(now).map_err(|_| ErrorCode::Finished)?;
            s.status = Status::Active;
        }
        Action::Resign {} => {
            s.clock.stop(now).map_err(|_| ErrorCode::Finished)?;
            s.status = Status::Finished;
            s.result = Some((other_winner(side), "resign".to_owned()));
        }
        Action::Undo {} => {
            if s.position.unmake().is_none() {
                return Err(ErrorCode::IllegalMove);
            }
            s.clock
                .set_turn(side_of(s.position.turn()), now)
                .map_err(|_| ErrorCode::Finished)?;
        }
    }
    Ok(())
}
