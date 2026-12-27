//! Desktop adapter to the real M3 B2 Host API. No scoring, SQLite writes,
//! or catalog parsing in the UI. Study replay is a separate read-only view.
use dt_engine::{
    puzzle::{rules_terms, Study},
    EngineJob,
};
use dt_host::Host;
use dt_protocol::{
    puzzle::{
        AttemptAction, AttemptCommand, AttemptMode, AttemptPhase, AttemptView, HintRequestLevel,
        PuzzleKey, PuzzlePublic, StartAttempt,
    },
    Action, Board, Command, Id, Move, Receipt, Side, Status, Winner, V1,
};
use dt_rules::{Color, Position};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// A catalog is shown only when the actual Host advertises its version.
/// Discard unavailable/provisional entries; don't invent a demo catalog.
pub fn catalog(host: &Host) -> Result<Vec<PuzzlePublic>> {
    let Some(version) = host.capabilities()?.puzzles_v1 else {
        return Ok(Vec::new());
    };
    Ok(host
        .puzzles()?
        .into_iter()
        .filter(|p| p.key.catalog_version == version && p.can_start_mvp())
        .collect())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StudyKind {
    Book,
    VerifiedContinuation,
}
#[derive(Debug)]
pub struct StudyLine {
    pub kind: StudyKind,
    pub explanation: String,
    pub moves: Vec<Move>,
    boards: Vec<Board>,
    /// Actual outcome of this specific replay, NOT fallback puzzle goal.
    pub terminal: Option<Winner>,
}
impl StudyLine {
    pub fn board_at(&self, ply: usize) -> Option<&Board> {
        self.boards.get(ply)
    }
    pub fn outcome_at(&self, ply: usize) -> Option<Winner> {
        if ply == self.moves.len() {
            self.terminal
        } else {
            None
        }
    }
}

#[derive(Debug)]
pub struct StudyReplay {
    lines: Vec<StudyLine>,
}
impl StudyReplay {
    fn checked(study: Study, attempt: &AttemptView) -> Result<Self> {
        study.view.validate_for(attempt)?;
        if study.book_lines > study.view.lines.len() {
            return Err("Số biến sách không hợp lệ".into());
        }
        let terms = rules_terms(attempt.terms).ok_or("Bản luật chưa hỗ trợ")?;
        let initial = attempt
            .state
            .initial_board
            .as_ref()
            .ok_or("Thiếu bàn gốc")?;
        let color = match attempt.state.initial_turn.ok_or("Thiếu lượt gốc")? {
            Side::Red => Color::Red,
            Side::Black => Color::Black,
        };
        let root = Position::from_board(initial.cells().try_into()?, color)?;
        let mut lines = Vec::new();
        for (i, line) in study.view.lines.into_iter().enumerate() {
            let kind = if i < study.book_lines {
                StudyKind::Book
            } else {
                StudyKind::VerifiedContinuation
            };
            let mut pos = root.clone();
            let mut boards = vec![initial.clone()];
            for mv in &line.moves {
                if pos.outcome_under(terms).is_some() {
                    return Err("Biến học đi tiếp sau kết thúc".into());
                }
                pos.try_make(String::from(*mv).parse()?)?;
                boards.push(Board::try_from(pos.board().to_vec())?);
            }
            let terminal = pos
                .outcome_under(terms)
                .map(|outcome| match outcome.winner {
                    dt_rules::Winner::Red => Winner::Red,
                    dt_rules::Winner::Black => Winner::Black,
                    dt_rules::Winner::Draw => Winner::Draw,
                });
            // B2 has a mandatory winner even for a printed excerpt. Never
            // expose that field as a result unless Rules actually reaches it.
            if terminal.is_some_and(|winner| winner != line.winner)
                || (kind == StudyKind::VerifiedContinuation && terminal.is_none())
            {
                return Err("Kết quả biến học không khớp luật".into());
            }
            lines.push(StudyLine {
                kind,
                explanation: line.explanation,
                moves: line.moves,
                boards,
                terminal,
            });
        }
        Ok(Self { lines })
    }
    pub fn lines(&self) -> &[StudyLine] {
        &self.lines
    }
}

pub struct PuzzleSession {
    who: Id,
    attempt: AttemptView,
    study: Option<StudyReplay>,
}
impl PuzzleSession {
    pub fn start(host: &Host, who: Id, puzzle: &PuzzlePublic, request_id: Id) -> Result<Self> {
        if !catalog(host)?.iter().any(|p| p == puzzle) {
            return Err("Thế chưa có trong kho hiện tại".into());
        }
        let attempt = host.start_attempt(
            &who,
            StartAttempt {
                v: V1,
                puzzle: puzzle.key.clone(),
                profile_id: who.clone(),
                request_id,
            },
        )?;
        if !attempt.matches_puzzle(puzzle) || attempt.profile_id != who {
            return Err("Host trả lượt giải không khớp".into());
        }
        Ok(Self {
            who,
            attempt,
            study: None,
        })
    }
    pub fn reopen(host: &Host, who: Id, attempt_id: &Id) -> Result<Self> {
        let attempt = host.attempt(&who, attempt_id)?;
        attempt.validate()?;
        if attempt.profile_id != who || &attempt.attempt_id != attempt_id {
            return Err("Lượt giải không thuộc hồ sơ".into());
        }
        // Even persisted study mode does not load its answer until explicit
        // opening of the Study surface.
        Ok(Self {
            who,
            attempt,
            study: None,
        })
    }
    pub fn attempt(&self) -> &AttemptView {
        &self.attempt
    }
    pub fn puzzle(&self) -> &PuzzleKey {
        &self.attempt.puzzle
    }
    pub fn can_play(&self) -> bool {
        self.attempt.mode == AttemptMode::SelfSolve
            && self.attempt.phase == AttemptPhase::Active
            && self.attempt.state.status == Status::Active
            && self.attempt.state.turn == self.attempt.solver_side
    }
    fn update(&mut self, next: AttemptView) -> Result<bool> {
        if !next.updates(&self.attempt) {
            return Err("Ảnh lượt giải cũ hoặc không khớp".into());
        }
        let changed = next != self.attempt;
        if changed {
            self.study = None;
            self.attempt = next;
        }
        Ok(changed)
    }
    pub fn refresh(&mut self, host: &Host) -> Result<bool> {
        let next = host.attempt(&self.who, &self.attempt.attempt_id)?;
        self.update(next)
    }
    pub fn play(&mut self, host: &Host, mv: Move, request_id: Id) -> Result<Receipt> {
        if !self.can_play() || !self.attempt.state.legal.contains(&mv) {
            return Err("Nước đi không được phép".into());
        }
        let receipt = host.submit(
            &self.who,
            Command {
                v: V1,
                match_id: self.attempt.state.match_id.clone(),
                expected_rev: self.attempt.state.rev,
                request_id,
                action: Action::Move { mv },
            },
        )?;
        self.refresh(host)?;
        Ok(receipt)
    }
    /// No retries on stale/refused; the caller returns the actual receipt.
    pub fn command(
        &mut self,
        host: &Host,
        action: AttemptAction,
        request_id: Id,
    ) -> Result<Receipt> {
        let retry = matches!(action, AttemptAction::Retry {});
        let reply = host.command_attempt(
            &self.who,
            AttemptCommand {
                v: V1,
                attempt_id: self.attempt.attempt_id.clone(),
                expected_attempt_rev: self.attempt.attempt_rev,
                expected_match_rev: self.attempt.state.rev,
                request_id: request_id.clone(),
                action,
            },
        )?;
        reply.receipt.validate()?;
        if reply.receipt.request_id != request_id {
            return Err("Biên nhận không khớp lệnh".into());
        }
        if retry && reply.receipt.ok {
            let a = &reply.attempt;
            a.validate()?;
            if a.attempt_id == self.attempt.attempt_id
                || a.state.match_id == self.attempt.state.match_id
                || a.profile_id != self.who
                || a.puzzle != self.attempt.puzzle
                || a.mode != AttemptMode::SelfSolve
                || a.phase != AttemptPhase::Active
                || !a.state.history.is_empty()
                || (self.attempt.solution_seen && !a.solution_seen)
                || a.state.initial_board != self.attempt.state.initial_board
                || a.state.initial_turn != self.attempt.state.initial_turn
                || a.terms != self.attempt.terms
            {
                return Err("Lượt giải lại không khớp".into());
            }
            self.attempt = reply.attempt;
            self.study = None;
        } else {
            self.update(reply.attempt)?;
        }
        Ok(reply.receipt)
    }
    pub fn request_hint(
        &mut self,
        host: &Host,
        level: HintRequestLevel,
        request_id: Id,
    ) -> Result<Option<EngineJob>> {
        let receipt = self.command(host, AttemptAction::Hint { level }, request_id)?;
        if !receipt.ok {
            return Ok(None);
        }
        Ok(Some(
            host.attempt_hint(&self.who, &self.attempt.attempt_id)?,
        ))
    }
    /// Only call for an explicit "Học lời giải" user action.
    pub fn reveal(&mut self, host: &Host, request_id: Id) -> Result<bool> {
        if self.attempt.mode != AttemptMode::Study {
            let receipt = self.command(host, AttemptAction::RevealSolution {}, request_id)?;
            if !receipt.ok {
                return Ok(false);
            }
        }
        self.open_study(host)?;
        Ok(true)
    }
    fn open_study(&mut self, host: &Host) -> Result<()> {
        if self.attempt.mode != AttemptMode::Study || !self.attempt.solution_seen {
            return Err("Chưa yêu cầu lời giải".into());
        }
        self.study = Some(StudyReplay::checked(
            host.study(&self.who, &self.attempt.attempt_id)?,
            &self.attempt,
        )?);
        Ok(())
    }
    pub fn study(&self) -> Option<&StudyReplay> {
        self.study.as_ref()
    }
    pub fn close_study(&mut self) {
        self.study = None;
    }
}
