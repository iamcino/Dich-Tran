//! Đánh giá một lượt giải theo giao ước `analysis-v1`.
//!
//! Hai bước tách hẳn nhau: [`assess`] tự tìm, không nhận lời giải; [`grade`] mới đối chiếu
//! kết quả đó với lời giải của kho.

use std::{
    fmt,
    num::{NonZeroU16, NonZeroU32},
    time::{Duration, Instant},
};

use dt_protocol::{
    EndReason, Snapshot, Status,
    analysis::{
        AnalysisJob, AnalysisReport, AnalysisSource, Confidence, MoveAssessment, MoveClass,
        MoveTag, ReportState,
    },
    puzzle::{
        AttemptAssessment, AttemptView, Comparison, Difficulty, GoalEvidence, GoalStatus,
        PuzzleGoal,
    },
};
use dt_rules::{Color, Position, Terms};
use serde::{Deserialize, Serialize};

use super::{
    Force, Forcer, Graph, HoldTable, Proof, PuzzleSolution, WinNode, Work, Worth,
    proof::board_text, rules_terms, verify_win,
};
use crate::{
    CancelToken,
    scoring::{SCORING_VERSION, max_points, puzzle_points},
    service::position,
};

/// Tăng khi cách kết luận đổi. Nằm trong `eval_version` của việc đánh giá lượt giải.
pub const SOLVER_VERSION: &str = "puzzle-solver-1";

/// Tìm đường thắng từ thế gốc tới chừng này nước của Đỏ.
const HORIZON: u32 = 8;
/// Sau khi biết còn cần `n` nước thì chỉ tìm thêm chừng này, để một nước hỏng không ăn hết ngân sách.
const SLACK: u32 = 2;
/// Số thế tối đa khi giải đúng một thế hòa, cỡ vài trăm MB.
const MAX_POSITIONS: usize = 1_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Chỉ có một nước hợp lệ.
    Forced,
    /// Thắng chắc, không có nước nào nhanh hơn.
    Best,
    /// Thắng chắc, nhưng có nước nhanh hơn.
    Slower,
    /// Thắng chắc, chưa biết có cách nhanh hơn không.
    Wins,
    /// Vẫn chắc chắn không thua. `only` khi mọi nước khác đều thua.
    Holds { only: bool },
    /// Đối phương có đường thắng chắc.
    Loses,
    /// Trước nước này có đường thắng chắc. Sau nó thì tìm hết tầm không thấy.
    WinNotFound,
    /// Chưa kết luận được.
    Unproven,
}

impl Verdict {
    /// Nước này chắc chắn không làm hỏng mục tiêu.
    fn keeps_goal(self) -> bool {
        matches!(
            self,
            Self::Forced | Self::Best | Self::Slower | Self::Wins | Self::Holds { .. }
        )
    }
}

/// Kết luận do bộ giải tự tìm, chưa biết gì về lời giải của kho.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Findings {
    /// Nhận xét từng nước của Đỏ, theo thứ tự.
    pub verdicts: Vec<Verdict>,
    /// Số nước ít nhất từ thế gốc, đã vét cạn.
    pub shortest: Option<u32>,
    pub nodes: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssessError(pub String);

impl fmt::Display for AssessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AssessError {}

fn bad<T>(why: impl Into<String>) -> Result<T, AssessError> {
    Err(AssessError(why.into()))
}

fn attempt_of(job: &AnalysisJob) -> Result<&AttemptView, AssessError> {
    job.validate().or_else(bad)?;
    match &job.source {
        AnalysisSource::Puzzle { attempt } => Ok(attempt),
        AnalysisSource::Game { .. } => bad("việc này không phải của một lượt giải"),
    }
}

/// Tự phân tích một lượt giải đã nộp hoặc đã xong. `Ok(None)` khi bị hủy.
///
/// Dùng `limits.nodes` và `limits.time_ms` của việc. Số nút quyết định trước thì kết quả
/// lặp lại được; hết giờ trước thì chỉ có thể thiếu kết luận, không thể sai kết luận.
pub fn assess(job: &AnalysisJob, cancel: &CancelToken) -> Result<Option<Findings>, AssessError> {
    let attempt = attempt_of(job)?;
    let Some(terms) = rules_terms(attempt.terms) else {
        return bad("bản cài luật chưa hỗ trợ");
    };
    let positions = replay(&attempt.state, terms)?;
    let start = &positions[0];
    if start.turn() != Color::Red {
        return bad("Đỏ phải đi trước");
    }
    let deadline = Instant::now() + Duration::from_millis(job.limits.time_ms.get());
    let mut work = Work::new(job.limits.nodes.get(), cancel.clone()).until(deadline);
    let steps: Vec<(&Position, &Position)> = positions
        .windows(2)
        .step_by(2)
        .map(|pair| (&pair[0], &pair[1]))
        .collect();

    let (verdicts, shortest) = match attempt.goal {
        PuzzleGoal::RedWin => win_verdicts(start, &steps, terms, &mut work),
        PuzzleGoal::Draw => (draw_verdicts(start, &steps, &mut work), None),
    };
    // Kết luận dở của một lần bị hủy không được dùng.
    Ok((!cancel.is_cancelled()).then_some(Findings {
        verdicts,
        shortest,
        nodes: work.used(),
    }))
}

/// Mọi thế từ thế gốc đến thế cuối, giữ nguyên lịch sử. Kết quả ván phải khớp với luật.
pub(crate) fn replay(state: &Snapshot, terms: Terms) -> Result<Vec<Position>, AssessError> {
    let mut pos = position(state).or_else(bad)?;
    let ruled = pos.outcome_under(terms);
    if state.status == Status::Finished {
        let reason = state.reason.as_deref().unwrap_or_default();
        let winner = state.winner.map(|winner| match winner {
            dt_protocol::Winner::Red => dt_rules::Winner::Red,
            dt_protocol::Winner::Black => dt_rules::Winner::Black,
            dt_protocol::Winner::Draw => dt_rules::Winner::Draw,
        });
        let outside = matches!(
            EndReason::parse(reason),
            Some(EndReason::Timeout | EndReason::Resign | EndReason::Agreement)
        );
        let agrees = match ruled {
            Some(end) => Some(end.winner) == winner && end.reason.as_str() == reason,
            None => outside,
        };
        if !agrees {
            return bad("kết quả ván khác với luật");
        }
    } else if ruled.is_some() {
        return bad("ván đã hết theo luật mà chưa ghi kết thúc");
    }
    let mut positions = vec![pos.clone()];
    while pos.unmake().is_some() {
        if pos.outcome_under(terms).is_some() {
            return bad(format!("ván đã hết ở lượt {} mà vẫn đi tiếp", pos.ply()));
        }
        positions.push(pos.clone());
    }
    positions.reverse();
    Ok(positions)
}

#[derive(Clone, Copy)]
enum Known {
    Win(u32),
    NotFound,
    Unknown,
}

fn win_verdicts(
    start: &Position,
    steps: &[(&Position, &Position)],
    terms: Terms,
    work: &mut Work,
) -> (Vec<Verdict>, Option<u32>) {
    let mut forcer = Forcer::new(Color::Red, work);
    let count = |known| match known {
        Known::Win(n) => Some(n),
        _ => None,
    };
    let first = proven(&mut forcer, start, terms, HORIZON);
    let mut horizon = count(first).map_or(HORIZON, |n| n + SLACK);
    let mut verdicts = Vec::new();
    for (i, &(pos, next)) in steps.iter().enumerate() {
        let before = if i == 0 {
            first
        } else {
            proven(&mut forcer, pos, terms, horizon)
        };
        if let Known::Win(n) = before {
            horizon = n + SLACK;
        }
        let after = proven(&mut forcer, next, terms, horizon);
        verdicts.push(match (before, after) {
            _ if pos.legal_moves().len() == 1 => Verdict::Forced,
            (Known::Win(n), Known::Win(m)) if m < n => Verdict::Best,
            (Known::Win(_), Known::Win(_)) => Verdict::Slower,
            // Thắng ngay thì không thể nhanh hơn, dù chưa kịp xét thế trước đó.
            (_, Known::Win(0)) => Verdict::Best,
            (_, Known::Win(_)) => Verdict::Wins,
            (Known::Win(_), Known::NotFound) => Verdict::WinNotFound,
            _ => Verdict::Unproven,
        });
    }
    (verdicts, count(first))
}

fn draw_verdicts(
    start: &Position,
    steps: &[(&Position, &Position)],
    work: &mut Work,
) -> Vec<Verdict> {
    let graph = Graph::build(start, MAX_POSITIONS, work);
    let holds = |pos: &Position| {
        let worth = graph.as_ref()?.worth(pos)?;
        Some(!matches!(worth, Worth::Won(Color::Black, _)))
    };
    let verdict = |&(pos, next): &(&Position, &Position)| {
        let moves = pos.legal_moves();
        match holds(next) {
            _ if moves.len() == 1 => Verdict::Forced,
            None => Verdict::Unproven,
            Some(false) => Verdict::Loses,
            Some(true) => {
                let safe = moves.into_iter().filter(|&mv| {
                    let mut other = pos.clone();
                    other.make(mv);
                    holds(&other) == Some(true)
                });
                Verdict::Holds {
                    only: safe.count() == 1,
                }
            }
        }
    };
    steps.iter().map(verdict).collect()
}

/// Hỏi bộ giải rồi kiểm lại cây thắng theo đúng luật và lịch sử thật của ván.
fn proven(forcer: &mut Forcer, pos: &Position, terms: Terms, limit: u32) -> Known {
    if pos.outcome_under(terms).is_some() {
        return if pos.has_legal_move() {
            Known::Unknown
        } else {
            Known::Win(0)
        };
    }
    match forcer.solve(pos, limit) {
        Force::NoneWithin(_) => Known::NotFound,
        Force::Win(n) if checked(forcer, pos, terms, n) => Known::Win(n),
        Force::Win(_) | Force::Unknown { .. } => Known::Unknown,
    }
}

fn checked(forcer: &mut Forcer, pos: &Position, terms: Terms, n: u32) -> bool {
    let mut wins = |pos: &Position| {
        forcer
            .shortest_tree(pos, n)
            .is_some_and(|tree| verify_win(pos, terms, &tree).is_ok())
    };
    if pos.turn() == Color::Red {
        return wins(pos);
    }
    pos.legal_moves().into_iter().all(|reply| {
        let mut next = pos.clone();
        next.make(reply);
        wins(&next)
    })
}

/// Đối chiếu kết luận của [`assess`] với lời giải của kho rồi lập báo cáo theo giao ước.
/// `findings` là `None` khi việc đã bị hủy.
///
/// Có điểm khi đã giải được, chưa từng xem lời giải, và việc yêu cầu đúng [`SCORING_VERSION`].
pub fn grade(
    job: &AnalysisJob,
    findings: Option<&Findings>,
    difficulty: Difficulty,
    solution: &PuzzleSolution,
) -> Result<AnalysisReport, AssessError> {
    let attempt = attempt_of(job)?;
    let mut report = AnalysisReport {
        v: job.v,
        job: job.clone(),
        status: ReportState::Cancelled,
        moves: Vec::new(),
        assessed_moves: 0,
        eligible_moves: 0,
        game_quality: None,
        attempt_assessment: None,
    };
    let Some(findings) = findings else {
        return Ok(report);
    };
    if solution.puzzle_id != attempt.puzzle.puzzle_id {
        return bad("lời giải của thế khác");
    }
    let played = attempt.state.history.iter().step_by(2);
    if played.len() != findings.verdicts.len() {
        return bad("kết luận của lượt giải khác");
    }
    let all_proven = findings.verdicts.iter().all(|verdict| verdict.keeps_goal());
    let open = |v: &Verdict| matches!(v, Verdict::Unproven | Verdict::WinNotFound);
    report.status = if findings.verdicts.iter().any(open) {
        ReportState::Provisional
    } else {
        ReportState::Complete
    };
    report.moves = played
        .zip(&findings.verdicts)
        .enumerate()
        .map(|(i, (&played, &verdict))| {
            let (class, tags) = describe(verdict);
            MoveAssessment {
                ply: 2 * i as u32 + 1,
                side: attempt.solver_side,
                played,
                best: None,
                played_eval: None,
                class,
                confidence: if class == MoveClass::Unclear {
                    Confidence::Unknown
                } else {
                    Confidence::High
                },
                tags,
                quality: None,
            }
        })
        .collect();
    let forced = findings.verdicts.iter().filter(|v| **v == Verdict::Forced);
    report.eligible_moves = (findings.verdicts.len() - forced.count()) as u32;

    let status = goal_status(attempt);
    // Số trong kho đã được vét cạn khi soạn, nên vẫn dùng được khi lần này hết ngân sách sớm.
    // Riêng đường chỉ gồm nước chiếu thì làm mốc tính điểm được, nhưng không được gọi là tối ưu.
    let (shortest, optimal) = match &solution.proof {
        Proof::Win {
            shortest,
            checks_only,
            ..
        } => {
            let best = findings.shortest.map_or(*shortest, |n| n.min(*shortest));
            let proven = !checks_only || findings.shortest.is_some();
            (Some(best), proven.then_some(best))
        }
        Proof::Draw { .. } => (None, None),
    };
    let scored = status == GoalStatus::SolvedVerified
        && !attempt.solution_seen
        && job.scoring_version.as_str() == SCORING_VERSION;
    let points = scored.then(|| {
        let played = findings.verdicts.len() as u32;
        puzzle_points(difficulty, shortest, played, attempt.highest_hint)
    });
    let evidence = match status {
        GoalStatus::SolvedVerified if all_proven => GoalEvidence::Proven,
        GoalStatus::SolvedVerified | GoalStatus::NotSolved => GoalEvidence::ObservedTerminal,
        _ => GoalEvidence::Unknown,
    };
    report.attempt_assessment = Some(AttemptAssessment {
        attempt_id: attempt.attempt_id.clone(),
        attempt_rev: attempt.attempt_rev,
        puzzle: attempt.puzzle.clone(),
        status,
        evidence,
        comparison: comparison(attempt, findings, evidence, solution)?,
        solution_version: solution.solution_version.clone(),
        optimal_solver_moves: optimal.and_then(|n| NonZeroU16::new(n.try_into().ok()?)),
        actual_solver_moves: findings
            .verdicts
            .len()
            .try_into()
            .or_else(|_| bad("lượt giải quá dài"))?,
        points,
        max_points: NonZeroU32::new(max_points(difficulty)).expect("số dương"),
        independent_eligible: status == GoalStatus::SolvedVerified && attempt.independent(),
    });
    report.validate().or_else(bad)?;
    Ok(report)
}

/// Bộ giải thế không cho điểm từng nước, chỉ nói nước đó giữ hay làm hỏng mục tiêu.
fn describe(verdict: Verdict) -> (MoveClass, Vec<MoveTag>) {
    match verdict {
        Verdict::Forced => (MoveClass::Forced, vec![]),
        Verdict::Best => (MoveClass::Best, vec![MoveTag::FoundMate]),
        Verdict::Slower | Verdict::Wins => (MoveClass::Good, vec![]),
        Verdict::Holds { only: true } => (MoveClass::Best, vec![MoveTag::GoodDefence]),
        Verdict::Holds { only: false } => (MoveClass::Best, vec![]),
        Verdict::Loses => (MoveClass::Blunder, vec![MoveTag::TurningPoint]),
        Verdict::WinNotFound => (MoveClass::Unclear, vec![MoveTag::MissedMate]),
        Verdict::Unproven => (MoveClass::Unclear, vec![]),
    }
}

/// Chỉ xét diễn biến thật và kết quả chính thức của Host.
///
/// Ván nộp khi chưa xong là `provisional` dù thế cuối có thắng chắc: thế gốc nào cũng thắng
/// chắc, nên nếu nhận thì nộp ngay không đi nước nào cũng thành đã giải. Thắng hay hòa nhờ
/// hết giờ, xin thua, thỏa thuận hoặc đối phương phạm luật lặp cũng chưa phải là đã giải.
/// Đỏ thắng ở thế hòa là đạt mục tiêu, nhưng không vì thế mà hơn lời giải: Đen đã đi sai.
fn goal_status(attempt: &AttemptView) -> GoalStatus {
    use dt_protocol::Winner;
    let state = &attempt.state;
    let (Status::Finished, Some(winner)) = (state.status, state.winner) else {
        return GoalStatus::Provisional;
    };
    let reason = state.reason.as_deref().and_then(EndReason::parse);
    match (attempt.goal, winner) {
        (_, Winner::Black) | (PuzzleGoal::RedWin, Winner::Draw) => GoalStatus::NotSolved,
        (_, Winner::Red) if matches!(reason, Some(EndReason::Checkmate | EndReason::NoMoves)) => {
            GoalStatus::SolvedVerified
        }
        (PuzzleGoal::Draw, Winner::Draw)
            if matches!(
                reason,
                Some(EndReason::Repetition | EndReason::NoCapture | EndReason::NoWinningChance)
            ) =>
        {
            GoalStatus::SolvedVerified
        }
        _ => GoalStatus::Provisional,
    }
}

fn comparison(
    attempt: &AttemptView,
    findings: &Findings,
    evidence: GoalEvidence,
    solution: &PuzzleSolution,
) -> Result<Comparison, AssessError> {
    let history: Vec<String> = attempt.state.history.iter().map(|&mv| mv.into()).collect();
    let (inside, shorter) = match &solution.proof {
        Proof::Win {
            lines, shortest, ..
        } => (
            in_tree(lines, &history),
            findings.shortest.is_some_and(|found| found < *shortest),
        ),
        Proof::Draw { red, .. } => {
            let end = position(&attempt.state).or_else(bad)?;
            (in_table(end, red), false)
        }
    };
    let as_good = findings.verdicts.iter().all(|verdict| {
        matches!(
            verdict,
            Verdict::Forced | Verdict::Best | Verdict::Holds { .. }
        )
    });
    Ok(match evidence {
        _ if history.is_empty() => Comparison::Unproven,
        _ if inside => Comparison::Matched,
        GoalEvidence::Proven if as_good && shorter => Comparison::Better,
        GoalEvidence::Proven if as_good => Comparison::Equivalent,
        GoalEvidence::Proven => Comparison::Different,
        _ if findings.verdicts.contains(&Verdict::Loses) => Comparison::Different,
        _ => Comparison::Unproven,
    })
}

/// Mọi nước của Đỏ có nằm trong cây lời giải không.
fn in_tree(lines: &[WinNode], history: &[String]) -> bool {
    let Some(mut node) = lines.iter().find(|line| Some(&line.mv) == history.first()) else {
        return false;
    };
    for pair in history[1..].chunks_exact(2) {
        match node.replies.get(&pair[0]) {
            Some(next) if next.mv == pair[1] => node = next,
            _ => return false,
        }
    }
    true
}

/// Mọi nước của Đỏ có đúng theo bảng giữ không, xét ngược từ thế cuối.
fn in_table(mut pos: Position, table: &HoldTable) -> bool {
    while let Some(mv) = pos.unmake() {
        if pos.turn() == Color::Red && table.get(&board_text(pos.board())) != Some(&mv.to_string())
        {
            return false;
        }
    }
    true
}

/// Một việc và báo cáo của nó, để đội A ghép thử.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sample {
    pub name: String,
    pub report: AnalysisReport,
}
