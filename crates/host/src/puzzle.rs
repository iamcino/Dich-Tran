//! Lượt giải thế theo giao ước `puzzle-v1`.
//!
//! Ván của lượt giải là ván đấu máy bình thường: đi quân vẫn qua [`Host::submit`], nước của
//! máy vẫn qua [`Host::engine_turn`]. Ở đây chỉ có phần nằm ngoài ván: mục tiêu, trợ giúp đã
//! dùng, nộp bài, xem lời giải và báo cáo đánh giá.
//!
//! Lời giải chỉ ra khỏi kho ở hai chỗ: [`Host::study`] sau khi đã ghi là đã xem, và bước đối
//! chiếu trong [`Host::finish_assessment`]. Việc tìm nước và việc đánh giá không mang theo nó.

use std::{collections::HashMap, time::Instant};

use dt_engine::{
    puzzle::{digest, grade, rules_terms, Findings, Library, Study},
    CancelToken, EngineJob, Level,
};
use dt_protocol::{
    analysis::{AnalysisJob, AnalysisReport, AnalysisSource, ReportState},
    puzzle::{
        AttemptAction, AttemptCommand, AttemptMode, AttemptPhase, AttemptView, Capabilities,
        HintLevel, HintRequestLevel, Pace, PuzzleGoal, PuzzleKey, PuzzlePublic, RuleTerms,
        StartAttempt,
    },
    ErrorCode, Id, Limits, Receipt, Ruleset, Side, Status, V1,
};
use dt_storage::{
    Attempt, AttemptReceipt, AttemptScore, AttemptWrite, Commit, NewMatch, NewReport,
};
use serde::Serialize;
use serde_json::json;

use crate::{
    engine::{self, fresh_id, Chair, EngineSeat, ENGINE_ID},
    game::{Change, Event, Game, Setup, EDITION},
    host::{corrupt, to_json, wall_ms, Common, Entry, Host, HostError, Result, Worker},
    profile::VERSIONS,
};

/// Máy cầm quân Đen, chơi hết sức trong ngân sách của mức này. Gợi ý cũng tìm ở mức này.
const LEVEL: Level = Level::Hard;

/// Ngân sách đánh giá một lượt giải. Số nút dừng trước ở máy thường, giờ chỉ để phòng.
const NODES: u64 = 2_000_000;
const TIME_MS: u64 = 120_000;

/// Câu trả lời cho một lệnh về lượt giải.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AttemptReply {
    /// `applied_rev` là `attempt_rev` ngay sau lệnh.
    pub receipt: Receipt,
    /// Lượt giải lúc trả lời. Sau `retry` được nhận thì đây là lượt mới.
    pub attempt: AttemptView,
}

/// Một dòng trong danh sách lượt giải của một người.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct AttemptSummary {
    pub attempt_id: Id,
    pub match_id: Id,
    pub puzzle: PuzzleKey,
    pub goal: PuzzleGoal,
    pub mode: AttemptMode,
    pub phase: AttemptPhase,
    pub highest_hint: HintLevel,
    pub solution_seen: bool,
    pub created_ms: i64,
    pub updated_ms: i64,
}

/// Việc đánh giá đang chờ, để đưa cho [`dt_engine::puzzle::assess`] hoặc [`dt_engine::review`]
/// trên một luồng khác.
#[derive(Clone, Debug)]
pub struct Assessment {
    pub job: AnalysisJob,
    pub cancel: CancelToken,
}

impl Assessment {
    pub(crate) fn new(source: AnalysisSource, nodes: u64, time_ms: u64) -> Result<Self> {
        let one = std::num::NonZeroU64::MIN;
        Ok(Self {
            job: AnalysisJob {
                v: V1,
                analysis_id: fresh_id("analysis")?,
                source_sha256: digest(&source),
                source,
                model: name(VERSIONS.model),
                eval_version: name(VERSIONS.eval),
                scoring_version: name(VERSIONS.scoring),
                limits: Limits {
                    time_ms: time_ms.try_into().unwrap_or(one),
                    nodes: nodes.try_into().unwrap_or(one),
                    threads: std::num::NonZeroU16::MIN,
                },
            },
            cancel: CancelToken::default(),
        })
    }
}

/// `text` phải là tên cố định đúng dạng mã.
pub(crate) fn name(text: &str) -> Id {
    Id::try_from(text.to_owned()).expect("tên cố định hợp lệ")
}

/// Cái đang được đánh giá. Mỗi cái chỉ có một việc đang chờ.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum Subject {
    Attempt(Id),
    /// Một bên của ván thường.
    Game {
        match_id: Id,
        red: bool,
    },
}

impl Subject {
    pub fn game(match_id: &Id, side: Side) -> Self {
        Self::Game {
            match_id: match_id.clone(),
            red: side == Side::Red,
        }
    }
}

/// Các việc đánh giá đang chờ.
#[derive(Default)]
pub(crate) struct Assessments(HashMap<Subject, Assessment>);

impl Assessments {
    pub fn put(&mut self, subject: Subject, new: Assessment) {
        self.cancel(&subject);
        self.0.insert(subject, new);
    }

    pub fn cancel(&mut self, subject: &Subject) {
        if let Some(old) = self.0.remove(subject) {
            old.cancel.cancel();
        }
    }

    pub fn find(&self, analysis_id: &Id) -> Option<(Subject, Assessment)> {
        let found =
            |(_, waiting): &(&Subject, &Assessment)| waiting.job.analysis_id == *analysis_id;
        let (subject, waiting) = self.0.iter().find(found)?;
        Some((subject.clone(), waiting.clone()))
    }
}

impl Drop for Assessments {
    fn drop(&mut self) {
        for waiting in self.0.values() {
            waiting.cancel.cancel();
        }
    }
}

/// Lượt đang tự giải, còn được đi quân.
pub(crate) fn open(attempt: &Attempt) -> bool {
    attempt.phase == AttemptPhase::Active && attempt.mode == AttemptMode::SelfSolve
}

/// Lượt giải ngay sau khi ván của nó kết thúc.
pub(crate) fn finished(attempt: Attempt) -> Attempt {
    Attempt {
        phase: AttemptPhase::Finished,
        rev: attempt.rev + 1,
        ..attempt
    }
}

impl Host {
    /// Gắn kho thế. Chưa gọi thì [`Host::capabilities`] không có `puzzles_v1` và không bắt đầu
    /// được lượt giải nào.
    pub fn attach_puzzles(&self, library: Library) -> Result<()> {
        self.call(move |w, _| {
            w.library = Some(library);
            Ok(())
        })
    }

    /// Phần M3 đang chạy thật.
    pub fn capabilities(&self) -> Result<Capabilities> {
        self.call(|w, _| {
            Ok(Capabilities {
                v: V1,
                puzzles_v1: w.library.as_ref().map(|library| library.version().clone()),
                analysis_v1: true,
                profiles_v1: true,
            })
        })
    }

    /// Phần công khai của mọi thế trong kho.
    pub fn puzzles(&self) -> Result<Vec<PuzzlePublic>> {
        self.call(|w, _| {
            Ok(w.library
                .as_ref()
                .map_or_else(Vec::new, |library| library.puzzles().to_vec()))
        })
    }

    /// Bắt đầu tự giải. `who` phải lấy từ phiên đã xác thực và phải trùng `profile_id`.
    ///
    /// Gửi lại cùng lệnh thì nhận lại đúng lượt giải đã tạo.
    pub fn start_attempt(&self, who: &Id, start: StartAttempt) -> Result<AttemptView> {
        let who = who.clone();
        self.call(move |w, _| w.start_attempt(&who, &start))
    }

    /// Lượt giải của chính `who`.
    pub fn attempt(&self, who: &Id, attempt_id: &Id) -> Result<AttemptView> {
        let (who, id) = (who.clone(), attempt_id.clone());
        self.call(move |w, _| {
            let attempt = w.own_attempt(&who, &id)?;
            w.view_attempt(&attempt)
        })
    }

    /// Mọi lượt giải của `who`, lượt vừa đổi đứng trước.
    pub fn attempts(&self, who: &Id) -> Result<Vec<AttemptSummary>> {
        let who = who.clone();
        self.call(move |w, _| {
            let rows = w.store.attempts(&who)?.into_iter();
            Ok(rows
                .map(|row| AttemptSummary {
                    attempt_id: row.attempt.attempt_id,
                    match_id: row.attempt.match_id,
                    puzzle: row.attempt.puzzle,
                    goal: row.attempt.goal,
                    mode: row.attempt.mode,
                    phase: row.attempt.phase,
                    highest_hint: row.attempt.highest_hint,
                    solution_seen: row.attempt.solution_seen,
                    created_ms: row.created_ms,
                    updated_ms: row.updated_ms,
                })
                .collect())
        })
    }

    /// Gợi ý, nộp bài, xem lời giải, giải lại hoặc hủy.
    ///
    /// Như [`Host::submit`]: lệnh bị từ chối vẫn có biên nhận, và gửi lại cùng lệnh thì nhận
    /// đúng biên nhận cũ. `Err(Refused(Forbidden))` khi lượt giải là của người khác.
    pub fn command_attempt(&self, who: &Id, command: AttemptCommand) -> Result<AttemptReply> {
        let who = who.clone();
        self.call(move |w, now| w.command_attempt(&who, &command, now))
    }

    /// Việc tìm gợi ý, sau khi lệnh `hint` đã được nhận. Engine tìm độc lập, không biết lời giải.
    ///
    /// Khi `highest_hint` là `idea`, giao diện chỉ được cho biết quân nên đi, tức ô đi của nước
    /// tìm được.
    pub fn attempt_hint(&self, who: &Id, attempt_id: &Id) -> Result<EngineJob> {
        let (who, id) = (who.clone(), attempt_id.clone());
        self.call(move |w, now| w.attempt_hint(&who, &id, now))
    }

    /// Lời giải, chỉ sau khi lệnh `reveal_solution` đã được nhận.
    pub fn study(&self, who: &Id, attempt_id: &Id) -> Result<Study> {
        let (who, id) = (who.clone(), attempt_id.clone());
        self.call(move |w, _| w.study(&who, &id))
    }

    /// Việc đánh giá một lượt đã nộp hoặc đã xong. Việc trước của lượt này, nếu còn, bị hủy.
    ///
    /// Chạy [`dt_engine::puzzle::assess`] trên luồng khác rồi đưa kết luận cho
    /// [`Host::finish_assessment`].
    pub fn assess(&self, who: &Id, attempt_id: &Id) -> Result<Assessment> {
        let (who, id) = (who.clone(), attempt_id.clone());
        self.call(move |w, _| w.assess(&who, &id))
    }

    /// Đối chiếu kết luận với lời giải của kho, lưu báo cáo và trả về. `findings` là `None` khi
    /// việc đã bị hủy; khi đó báo cáo ghi `cancelled` và không được lưu.
    ///
    /// `None` khi việc này không còn là việc đang chờ của lượt giải.
    pub fn finish_assessment(
        &self,
        analysis_id: &Id,
        findings: Option<Findings>,
    ) -> Result<Option<AnalysisReport>> {
        let id = analysis_id.clone();
        self.call(move |w, _| w.finish_assessment(&id, findings.as_ref()))
    }

    /// Báo cáo đã lưu gần nhất của lượt giải.
    pub fn attempt_report(&self, who: &Id, attempt_id: &Id) -> Result<Option<AnalysisReport>> {
        let (who, id) = (who.clone(), attempt_id.clone());
        self.call(move |w, _| {
            w.own_attempt(&who, &id)?;
            let report = w.store.attempt_report(&id)?;
            report
                .map(|json| AnalysisReport::decode(json.as_bytes()).map_err(corrupt))
                .transpose()
        })
    }
}

/// Lượt giải mới cùng ván của nó, chưa ghi.
struct Dealt {
    attempt: Attempt,
    game: Game,
    seat: EngineSeat,
}

impl Dealt {
    fn new(who: &Id, puzzle: &PuzzlePublic, solution_seen: bool) -> Result<Self> {
        let seat = EngineSeat {
            side: Side::Black,
            level: LEVEL,
        };
        let setup = Setup {
            red: who.clone(),
            black: engine::identity(),
            ruleset: puzzle.terms.ruleset,
            control: None,
            // Muốn đi lại thì `retry`, để lịch sử của lượt nào cũng là toàn bộ những gì đã đi.
            allow_undo: false,
            initial_board: Some(puzzle.start.board().clone()),
            initial_turn: Some(puzzle.start.turn()),
        };
        let game = Game::new(fresh_id("puzzle")?, setup).map_err(HostError::BadSetup)?;
        if rules_terms(puzzle.terms) != Some(game.terms()) {
            return Err(HostError::BadSetup("chưa có luật của thế này".into()));
        }
        Ok(Self {
            attempt: Attempt {
                attempt_id: fresh_id("attempt")?,
                match_id: game.snapshot().match_id,
                profile_id: who.clone(),
                puzzle: puzzle.key.clone(),
                goal: puzzle.goal,
                rev: 0,
                mode: AttemptMode::SelfSolve,
                phase: AttemptPhase::Active,
                highest_hint: HintLevel::None,
                solution_seen,
            },
            game,
            seat,
        })
    }
}

/// Điều một lệnh hợp lệ sẽ làm.
struct Plan {
    /// Lượt giải sau lệnh. Giữ nguyên `rev` nếu không có gì đổi.
    attempt: Attempt,
    /// Ván phải đứng lại.
    freeze: bool,
    reveal: bool,
    retry: bool,
}

/// `status` là trạng thái ván, `hint` là kết quả kiểm lượt đi khi xin gợi ý.
fn plan(
    old: &Attempt,
    action: &AttemptAction,
    status: Status,
    hint: Result<(), ErrorCode>,
) -> Result<Plan, ErrorCode> {
    let mut new = old.clone();
    let mut reveal = false;
    match action {
        AttemptAction::Hint { level } => {
            only_open(old)?;
            hint?;
            new.highest_hint = match (level, old.highest_hint) {
                (HintRequestLevel::Move, _) | (_, HintLevel::Move) => HintLevel::Move,
                (HintRequestLevel::Idea, _) => HintLevel::Idea,
            };
        }
        AttemptAction::Submit {} => {
            only_open(old)?;
            new.phase = AttemptPhase::Submitted;
        }
        AttemptAction::RevealSolution {} => {
            if old.phase == AttemptPhase::Cancelled {
                return Err(ErrorCode::Forbidden);
            }
            new.mode = AttemptMode::Study;
            new.solution_seen = true;
            reveal = true;
        }
        // Lượt cũ còn dở thì hủy, để mỗi thế chỉ có một lượt đang chơi sau khi giải lại.
        AttemptAction::Retry {} => {
            if old.phase == AttemptPhase::Active {
                new.phase = AttemptPhase::Cancelled;
            }
        }
        AttemptAction::Cancel {} => match old.phase {
            AttemptPhase::Active | AttemptPhase::Submitted => new.phase = AttemptPhase::Cancelled,
            AttemptPhase::Finished => return Err(ErrorCode::Finished),
            AttemptPhase::Cancelled => return Err(ErrorCode::Forbidden),
        },
    }
    let changed = new != *old;
    new.rev += u64::from(changed);
    Ok(Plan {
        freeze: status == Status::Active && !open(&new),
        attempt: new,
        reveal: reveal && changed,
        retry: matches!(action, AttemptAction::Retry {}),
    })
}

fn only_open(attempt: &Attempt) -> Result<(), ErrorCode> {
    match attempt.phase {
        _ if open(attempt) => Ok(()),
        AttemptPhase::Finished => Err(ErrorCode::Finished),
        _ => Err(ErrorCode::Forbidden),
    }
}

impl Worker {
    fn library(&self) -> Result<&Library> {
        self.library.as_ref().ok_or(HostError::UnknownPuzzle)
    }

    /// Lượt giải mới của thế này, nếu kho đang có đúng phiên bản đó và cho chơi.
    fn deal(&self, who: &Id, key: &PuzzleKey) -> Result<Dealt> {
        let puzzle = self
            .library()?
            .puzzle(key)
            .filter(|puzzle| puzzle.can_start_mvp())
            .ok_or(HostError::UnknownPuzzle)?;
        Dealt::new(who, puzzle, self.store.solution_seen(who, key)?)
    }

    fn start_attempt(&mut self, who: &Id, start: &StartAttempt) -> Result<AttemptView> {
        if start.profile_id != *who || who.as_str() == ENGINE_ID {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        let command = to_json(start)?;
        if let Some(old) = self.store.attempt_receipt(None, who, &start.request_id)? {
            if old.command != command {
                return Err(HostError::Refused(ErrorCode::IdConflict));
            }
            let attempt = self.own_attempt(who, &old.attempt_id)?;
            return self.view_attempt(&attempt);
        }
        let dealt = self.deal(who, &start.puzzle)?;
        let answered = AttemptReceipt {
            scope: None,
            identity: who.clone(),
            command,
            receipt: accepted(&start.request_id, dealt.attempt.rev),
            attempt_id: dealt.attempt.attempt_id.clone(),
        };
        let write = AttemptWrite {
            answered: Some(&answered),
            at_ms: wall_ms(),
            ..AttemptWrite::default()
        };
        self.write_dealt(&dealt, write)?;
        self.view_attempt(&dealt.attempt)
    }

    /// Ghi `write` cùng với lượt giải mới, rồi đưa ván của nó vào bộ nhớ.
    fn write_dealt(&mut self, dealt: &Dealt, write: AttemptWrite) -> Result<()> {
        let new = NewMatch {
            setup: &to_json(dealt.game.setup())?,
            engine: Some(&to_json(&dealt.seat)?),
            edition: EDITION,
            snapshot: &dealt.game.snapshot(),
        };
        self.store.write_attempt(&AttemptWrite {
            create: Some((new, &dealt.attempt)),
            ..write
        })?;
        let entry = Common::new(dealt.game.clone(), Some(Chair::fixed(dealt.seat)), true);
        self.matches.insert(
            dealt.attempt.match_id.clone(),
            Entry::Common(Box::new(entry)),
        );
        Ok(())
    }

    fn own_attempt(&self, who: &Id, id: &Id) -> Result<Attempt> {
        let attempt = self.store.attempt(id)?.ok_or(HostError::UnknownAttempt)?;
        if attempt.profile_id != *who {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        Ok(attempt)
    }

    fn view_attempt(&mut self, attempt: &Attempt) -> Result<AttemptView> {
        let game = &self.open_common(&attempt.match_id)?.game;
        let view = AttemptView {
            v: V1,
            attempt_id: attempt.attempt_id.clone(),
            attempt_rev: attempt.rev,
            profile_id: attempt.profile_id.clone(),
            puzzle: attempt.puzzle.clone(),
            mode: attempt.mode,
            phase: attempt.phase,
            goal: attempt.goal,
            // Bản đầu của giao ước chỉ có Đỏ giải, và Đen là ghế máy.
            solver_side: Side::Red,
            terms: wire_terms(game),
            state: game.snapshot(),
            highest_hint: attempt.highest_hint,
            solution_seen: attempt.solution_seen,
        };
        view.validate()
            .map_err(|e| HostError::Corrupt(e.to_owned()))?;
        Ok(view)
    }

    /// Thứ tự kiểm tra như lệnh của ván: quyền, lệnh trùng, rev, rồi mới đến trạng thái.
    fn command_attempt(
        &mut self,
        who: &Id,
        command: &AttemptCommand,
        now: Instant,
    ) -> Result<AttemptReply> {
        let old = self.own_attempt(who, &command.attempt_id)?;
        let text = to_json(command)?;
        let known = self
            .store
            .attempt_receipt(Some(&old.attempt_id), who, &command.request_id)?;
        if let Some(known) = known {
            return if known.command == text {
                self.reply(who, known.receipt, &known.attempt_id)
            } else {
                let receipt = refused(&command.request_id, ErrorCode::IdConflict);
                self.reply(who, receipt, &old.attempt_id)
            };
        }
        let entry = self.open_match(&old.match_id)?;
        let match_rev = entry.rev();
        let Entry::Common(entry) = entry else {
            return Err(HostError::Corrupt("ván của lượt giải sai loại".into()));
        };
        let fresh =
            command.expected_attempt_rev == old.rev && command.expected_match_rev == match_rev;
        let planned = if fresh {
            let turn = match engine::ready(&entry.game, Side::Red) {
                Err(HostError::Refused(why)) => Err(why),
                other => {
                    other?;
                    Ok(())
                }
            };
            plan(&old, &command.action, entry.game.status(), turn)
        } else {
            Err(ErrorCode::StaleRev)
        };
        let mut answered = AttemptReceipt {
            scope: Some(old.attempt_id.clone()),
            identity: who.clone(),
            command: text,
            receipt: refused(&command.request_id, ErrorCode::StaleRev),
            attempt_id: old.attempt_id.clone(),
        };
        let at_ms = wall_ms();
        let plan = match planned {
            Ok(plan) => plan,
            Err(error) => {
                answered.receipt = refused(&command.request_id, error);
                self.store.write_attempt(&AttemptWrite {
                    answered: Some(&answered),
                    at_ms,
                    ..AttemptWrite::default()
                })?;
                return self.reply(who, answered.receipt, &old.attempt_id);
            }
        };

        let frozen: Option<(Game, Event)> = if plan.freeze {
            Some(entry.next(Change::Pause, Some(who.clone()), now, at_ms)?)
        } else {
            None
        };
        let dealt = if plan.retry {
            Some(self.deal(who, &old.puzzle)?)
        } else {
            None
        };
        let target = dealt.as_ref().map_or(&plan.attempt, |new| &new.attempt);
        answered.attempt_id = target.attempt_id.clone();
        answered.receipt = accepted(&command.request_id, target.rev);

        let image = frozen.as_ref().map(|(game, _)| game.snapshot());
        let event = frozen
            .as_ref()
            .map(|(_, event)| to_json(event))
            .transpose()?;
        let write = AttemptWrite {
            commit: image
                .as_ref()
                .zip(event.as_deref())
                .map(|(snapshot, event)| Commit {
                    snapshot,
                    event,
                    answered: None,
                    at_ms,
                }),
            update: (plan.attempt != old).then_some(&plan.attempt),
            create: None,
            reveal: plan.reveal,
            answered: Some(&answered),
            at_ms,
        };
        match &dealt {
            Some(dealt) => self.write_dealt(dealt, write)?,
            None => self.store.write_attempt(&write)?,
        }
        if let Some((game, event)) = frozen {
            self.open_common(&old.match_id)?.accept(game, event);
        }
        if plan.attempt != old {
            self.assessments
                .cancel(&Subject::Attempt(old.attempt_id.clone()));
        }
        self.reply(who, answered.receipt, &answered.attempt_id)
    }

    fn reply(&mut self, who: &Id, receipt: Receipt, attempt_id: &Id) -> Result<AttemptReply> {
        let attempt = self.own_attempt(who, attempt_id)?;
        Ok(AttemptReply {
            receipt,
            attempt: self.view_attempt(&attempt)?,
        })
    }

    fn attempt_hint(&mut self, who: &Id, id: &Id, now: Instant) -> Result<EngineJob> {
        let attempt = self.own_attempt(who, id)?;
        only_open(&attempt).map_err(HostError::Refused)?;
        if attempt.highest_hint == HintLevel::None {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        let entry = self.open_common(&attempt.match_id)?;
        engine::ready(&entry.game, Side::Red)?;
        let job = engine::job(
            &entry.game,
            LEVEL,
            &entry.model,
            std::num::NonZeroU16::MIN,
            now,
        )?;
        entry.searches.hint(&job);
        Ok(job)
    }

    fn study(&mut self, who: &Id, id: &Id) -> Result<Study> {
        let attempt = self.own_attempt(who, id)?;
        if attempt.mode != AttemptMode::Study {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        let study = self
            .library()?
            .study(&attempt.puzzle, id, attempt.rev)
            .ok_or(HostError::UnknownPuzzle)?;
        study
            .view
            .validate_for(&self.view_attempt(&attempt)?)
            .map_err(|e| HostError::Corrupt(e.to_owned()))?;
        Ok(study)
    }

    fn assess(&mut self, who: &Id, id: &Id) -> Result<Assessment> {
        let attempt = self.own_attempt(who, id)?;
        let view = self.view_attempt(&attempt)?;
        if !view.ready_for_assessment() {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        // Không có lời giải để đối chiếu thì đừng để tìm xong mới báo.
        self.library()?
            .solution(&attempt.puzzle)
            .ok_or(HostError::UnknownPuzzle)?;
        let source = AnalysisSource::Puzzle {
            attempt: Box::new(view),
        };
        let waiting = Assessment::new(source, NODES, TIME_MS)?;
        let subject = Subject::Attempt(id.clone());
        self.assessments.put(subject, waiting.clone());
        Ok(waiting)
    }

    fn finish_assessment(
        &mut self,
        analysis_id: &Id,
        findings: Option<&Findings>,
    ) -> Result<Option<AnalysisReport>> {
        // Lượt giải đổi thì việc đã bị bỏ khỏi đây, nên tìm thấy nghĩa là nguồn còn nguyên.
        let Some((subject, waiting)) = self.assessments.find(analysis_id) else {
            return Ok(None);
        };
        let AnalysisSource::Puzzle { attempt } = &waiting.job.source else {
            return Ok(None);
        };
        let library = self.library()?;
        let unknown = HostError::UnknownPuzzle;
        let (Some(puzzle), Some(solution)) = (
            library.puzzle(&attempt.puzzle),
            library.solution(&attempt.puzzle),
        ) else {
            return Err(unknown);
        };
        let report = grade(&waiting.job, findings, puzzle.difficulty, solution)
            .map_err(|e| HostError::Corrupt(e.to_string()))?;
        if let Some(result) = &report.attempt_assessment {
            let serde_json::Value::String(goal_status) = json!(result.status) else {
                unreachable!("trạng thái luôn là chữ");
            };
            let score = AttemptScore {
                goal_status,
                points: result.points.unwrap_or(0),
                max_points: result.max_points.get(),
                independent: result.independent_eligible,
            };
            self.store.save_attempt_report(
                &attempt.attempt_id,
                &score,
                &NewReport {
                    versions: VERSIONS,
                    complete: report.status == ReportState::Complete,
                    json: &to_json(&report)?,
                    at_ms: wall_ms(),
                },
            )?;
        }
        self.assessments.cancel(&subject);
        Ok(Some(report))
    }
}

/// Luật thật của ván, lấy từ bản cài luật đã lưu.
pub(crate) fn wire_terms(game: &Game) -> RuleTerms {
    let terms = game.terms();
    RuleTerms {
        ruleset: match terms.ruleset {
            dt_rules::Ruleset::CasualV1 => Ruleset::CasualV1,
            dt_rules::Ruleset::Wxf2018 => Ruleset::Wxf2018,
            dt_rules::Ruleset::Cxa2020 => Ruleset::Cxa2020,
        },
        pace: match terms.pace {
            dt_rules::Pace::Standard => Pace::Standard,
            dt_rules::Pace::Rapid => Pace::Rapid,
        },
        rule_edition: terms.edition.try_into().expect("bản cài luật đánh số từ 1"),
    }
}

fn accepted(request_id: &Id, rev: u64) -> Receipt {
    Receipt {
        ok: true,
        request_id: request_id.clone(),
        applied_rev: Some(rev),
        error: None,
    }
}

fn refused(request_id: &Id, error: ErrorCode) -> Receipt {
    Receipt {
        ok: false,
        request_id: request_id.clone(),
        applied_rev: None,
        error: Some(error),
    }
}

#[cfg(test)]
mod tests {
    use dt_storage::Store;

    use super::*;
    use crate::co_up::system_dice;

    /// Ghi đĩa lỗi giữa lệnh: không trả lời giải, không đổi gì, gửi lại đúng lệnh cũ thì được.
    #[test]
    fn a_failed_write_reveals_nothing() {
        let id = |s: &str| Id::try_from(s.to_owned()).unwrap();
        let mut worker = Worker::new(Store::open(":memory:").unwrap(), system_dice());
        worker.library = Some(Library::bundled().unwrap());
        let (me, now) = (id("me"), Instant::now());
        let start = |request: &str, worker: &mut Worker| {
            let start = StartAttempt {
                v: V1,
                puzzle: worker.library().unwrap().puzzles()[0].key.clone(),
                profile_id: me.clone(),
                request_id: id(request),
            };
            worker.start_attempt(&me, &start)
        };
        let before = start("s", &mut worker).unwrap();
        let attempt_id = &before.attempt_id;
        let command = |request: &str, action| AttemptCommand {
            v: V1,
            attempt_id: attempt_id.clone(),
            expected_attempt_rev: 0,
            expected_match_rev: 0,
            request_id: id(request),
            action,
        };
        let commands = [
            command("reveal", AttemptAction::RevealSolution {}),
            command("submit", AttemptAction::Submit {}),
            command("retry", AttemptAction::Retry {}),
        ];
        worker.store.set_read_only(true).unwrap();
        for command in &commands {
            let sent = worker.command_attempt(&me, command, now);
            assert!(matches!(sent, Err(HostError::Storage(_))));
        }
        assert!(matches!(
            start("t", &mut worker),
            Err(HostError::Storage(_))
        ));
        assert_eq!(worker.matches.len(), 1);
        let attempt = worker.own_attempt(&me, attempt_id).unwrap();
        assert_eq!(worker.view_attempt(&attempt).unwrap(), before);
        assert!(worker.study(&me, attempt_id).is_err());

        worker.store.set_read_only(false).unwrap();
        let sent = worker.command_attempt(&me, &commands[0], now).unwrap();
        assert_eq!(sent.receipt.applied_rev, Some(1));
        assert!(worker.study(&me, attempt_id).is_ok());
    }
}
