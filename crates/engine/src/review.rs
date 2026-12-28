//! Phân tích ván đã xong theo giao ước `analysis-v1`. Chỉ đọc, không có gì ở đây đi được quân.

use std::{fmt, time::Duration};

use dt_protocol::{
    Move, Side,
    analysis::{
        AnalysisJob, AnalysisReport, AnalysisSource, Bound, Confidence, Evaluation, MoveAssessment,
        MoveClass, MoveTag, ReportState,
    },
};
use dt_rules::{Color, Piece, Position, Terms};

use crate::{
    CancelToken, Limits, Options, Report, Searcher, mate_distance,
    puzzle::{replay, rules_terms},
    scoring::{SCORING_VERSION, contested, loss, mean_quality, move_class, move_quality},
    service::{wire_line, wire_move},
};

/// Tăng khi điểm tĩnh, cách tìm, cách phân tích ở đây hoặc bộ giải thế đổi. Mọi báo cáo và hồ sơ
/// đều ghi phiên bản này, nên kết quả của hai bản không bao giờ bị cộng chung.
pub const REVIEW_VERSION: &str = "eval-1.review-1.puzzle-solver-1";

/// Sâu hơn nữa thì không đổi nhận xét bao nhiêu mà lâu hơn nhiều.
const DEPTH: u32 = 12;
/// Nông hơn mức này thì chưa đủ căn cứ để cho điểm.
const MIN_DEPTH: u32 = 4;
const TABLE_BYTES: usize = 16 << 20;
/// Bước ngoặt là từ thế chưa kém hơn `EVEN` sang thế kém từ `BEHIND`.
const EVEN: i32 = 150;
const BEHIND: i32 = 300;
/// Hơn chừng này, khoảng một Xe trừ một Mã nữa, là đang thắng rõ.
const WINNING: i32 = 600;

/// Báo cáo, kèm tổng theo giai đoạn ván để cộng dồn vào hồ sơ mà không phải đọc lại báo cáo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub report: AnalysisReport,
    pub stages: Stages,
}

/// Chỉ gồm các nước đã được cho điểm.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stages {
    pub opening: Tally,
    pub middlegame: Tally,
    pub endgame: Tally,
}

/// Số nước và tổng số điểm chúng làm mất.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub moves: u32,
    pub loss: u32,
}

impl Tally {
    pub fn add(&mut self, other: Tally) {
        self.moves += other.moves;
        self.loss += other.loss;
    }

    /// Chất lượng chung của các nước, `None` khi chưa có nước nào.
    pub fn quality(self) -> Option<u8> {
        mean_quality(self.moves, self.loss)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewError(pub String);

impl fmt::Display for ReviewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ReviewError {}

/// Nhận xét mọi nước của `subject` trong một ván đã xong.
///
/// `job.limits` là giới hạn của mỗi lần tìm; mỗi nước cần nhiều nhất hai lần. Khi số nút dừng
/// trước thì kết quả lặp lại được, trừ `elapsed_ms`. `on_move` nhận số nước đã xét và tổng số.
///
/// Bị hủy thì trả báo cáo `cancelled`, không kèm kết quả dở.
pub fn review(
    job: &AnalysisJob,
    cancel: &CancelToken,
    mut on_move: impl FnMut(usize, usize),
) -> Result<Review, ReviewError> {
    let bad = |why: &str| ReviewError(why.to_owned());
    job.validate().map_err(bad)?;
    let AnalysisSource::Game {
        state,
        subject,
        terms,
        ..
    } = &job.source
    else {
        return Err(bad("việc này không phải của một ván thường"));
    };
    if job.scoring_version.as_str() != SCORING_VERSION {
        return Err(bad("không có cách tính điểm này"));
    }
    if job.eval_version.as_str() != REVIEW_VERSION || job.model.as_str() != crate::MODEL {
        return Err(bad("không có bản phân tích này"));
    }
    let terms = rules_terms(*terms).ok_or_else(|| bad("bản cài luật chưa hỗ trợ"))?;
    let positions = replay(state, terms).map_err(|e| ReviewError(e.0))?;
    let color = match subject {
        Side::Red => Color::Red,
        Side::Black => Color::Black,
    };
    let own: Vec<usize> = (0..state.history.len())
        .filter(|&i| positions[i].turn() == color)
        .collect();

    let limits = Limits {
        depth: DEPTH,
        nodes: job.limits.nodes.get(),
        time: Some(Duration::from_millis(job.limits.time_ms.get())),
        ..Limits::default()
    };
    let mut searcher = Searcher::new(TABLE_BYTES);
    let mut moves = Vec::with_capacity(own.len());
    let mut stages = Stages::default();
    for (done, &i) in own.iter().enumerate() {
        on_move(done, own.len());
        let mut look = Look {
            searcher: &mut searcher,
            pos: &positions[i],
            terms,
            limits,
            cancel,
        };
        let finding = look.at(state.history[i]);
        if cancel.is_cancelled() {
            break;
        }
        if let Some(loss) = finding.loss {
            stages.of(&positions[i], i).add(Tally { moves: 1, loss });
        }
        moves.push(MoveAssessment {
            ply: i as u32 + 1,
            side: *subject,
            played: state.history[i],
            best: finding.best,
            played_eval: finding.played,
            class: finding.class,
            confidence: finding.confidence,
            tags: finding.tags,
            quality: finding.loss.map(|loss| move_quality(loss as i32)),
        });
    }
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
    if cancel.is_cancelled() {
        return Ok(Review {
            report,
            stages: Stages::default(),
        });
    }
    on_move(own.len(), own.len());
    let total = stages.total();
    let count = |class| moves.iter().filter(|m| m.class == class).count();
    report.status = if count(MoveClass::Unclear) > 0 {
        ReportState::Provisional
    } else {
        ReportState::Complete
    };
    report.assessed_moves = total.moves;
    report.eligible_moves = (moves.len() - count(MoveClass::Forced)) as u32;
    report.game_quality = total.quality();
    report.moves = moves;
    report.validate().map_err(bad)?;
    Ok(Review { report, stages })
}

impl Stages {
    pub fn total(self) -> Tally {
        let mut total = self.opening;
        total.add(self.middlegame);
        total.add(self.endgame);
        total
    }

    /// Tàn cuộc khi hai bên còn tổng cộng nhiều nhất bốn quân Xe, Mã, Pháo. Khai cuộc là 20 lượt
    /// đầu, trừ khi thế gốc đã là tàn cuộc.
    fn of(&mut self, pos: &Position, ply: usize) -> &mut Tally {
        let heavy = |code: i8| {
            [Piece::Chariot, Piece::Horse, Piece::Cannon]
                .into_iter()
                .any(|piece| piece as i8 == code.abs())
        };
        let left = pos.board().iter().filter(|&&code| heavy(code)).count();
        match () {
            () if left <= 4 => &mut self.endgame,
            () if ply < 20 => &mut self.opening,
            () => &mut self.middlegame,
        }
    }
}

struct Finding {
    best: Option<Evaluation>,
    played: Option<Evaluation>,
    class: MoveClass,
    confidence: Confidence,
    tags: Vec<MoveTag>,
    /// Số điểm mất, chỉ có khi nước này được cho điểm.
    loss: Option<u32>,
}

struct Look<'a> {
    searcher: &'a mut Searcher,
    pos: &'a Position,
    terms: Terms,
    limits: Limits,
    cancel: &'a CancelToken,
}

impl Look<'_> {
    fn at(&mut self, played: Move) -> Finding {
        let without = |class, confidence| Finding {
            best: None,
            played: None,
            class,
            confidence,
            tags: Vec::new(),
            loss: None,
        };
        if self.pos.legal_moves().len() == 1 {
            return without(MoveClass::Forced, Confidence::High);
        }
        let (best, chosen) = self.compare(played);
        let (Some(best), Some(chosen)) = (best, chosen) else {
            return without(MoveClass::Unclear, Confidence::Unknown);
        };
        let judged = judge(best.value, chosen.value, best.depth);
        Finding {
            best: Some(self.evaluation(&best)),
            played: Some(self.evaluation(&chosen)),
            ..judged
        }
    }

    /// Nước tốt nhất và nước đã đi, tìm ở cùng gốc tới cùng độ sâu.
    fn compare(&mut self, played: Move) -> (Option<Report>, Option<Report>) {
        let played = crate::puzzle::rules_move(played);
        let (pos, terms, limits) = (self.pos, self.terms, self.limits);
        let mut best = Vec::new();
        let options = Options::FIRST;
        self.searcher
            .search(pos, terms, limits, options, self.cancel, |r| {
                best.push(r.clone());
            });
        if best.last().is_some_and(|r| r.pv[0] == played) {
            return (best.last().cloned(), best.last().cloned());
        }
        let Some(top) = best.last() else {
            return (None, None);
        };
        // Điểm thắng chắc đúng ở mọi độ sâu. Khi đó tìm tiếp cho nước đã đi, vì nó có thể thắng
        // bằng đường dài hơn.
        let ended = mate_distance(top.value).is_some();
        let limits = Limits {
            depth: if ended { limits.depth } else { top.depth },
            ..limits
        };
        let mut only = Vec::new();
        self.searcher
            .search_move(pos, terms, played, limits, options, self.cancel, |r| {
                only.push(r.clone());
            });
        let chosen = only.pop();
        if ended {
            return (best.pop(), chosen);
        }
        let same = |r: &Report| Some(r.depth) == chosen.as_ref().map(|c| c.depth);
        (best.into_iter().find(same), chosen)
    }

    fn evaluation(&self, report: &Report) -> Evaluation {
        Evaluation {
            mv: wire_move(report.pv[0]),
            score: report.score(self.pos.turn()),
            bound: Bound::Exact,
            depth: report.depth,
            nodes: report.nodes,
            elapsed_ms: report.elapsed.as_millis() as u64,
            pv: wire_line(&report.pv),
        }
    }
}

/// `best` và `played` nhìn từ người chơi, cùng độ sâu. Điểm thắng chắc không bao giờ bị trừ với
/// điểm thường: khi có một bên là thắng chắc thì chỉ xếp loại, không cho điểm. Thế đã ngã ngũ
/// cũng vậy.
fn judge(best: i32, played: i32, depth: u32) -> Finding {
    let end = |value: i32| mate_distance(value).map(|_| value > 0);
    let finding = |class, confidence, tags: &[MoveTag]| Finding {
        best: None,
        played: None,
        class,
        confidence,
        tags: tags.to_vec(),
        loss: None,
    };
    match (end(best), end(played)) {
        (None, None) if depth < MIN_DEPTH => finding(MoveClass::Unclear, Confidence::Low, &[]),
        (None, None) => {
            let loss = loss(best, played);
            let turned = best > -EVEN && played <= -BEHIND;
            let tags: &[MoveTag] = if turned {
                &[MoveTag::TurningPoint]
            } else {
                &[]
            };
            Finding {
                loss: contested(best).then_some(loss as u32),
                ..finding(move_class(loss), Confidence::Medium, tags)
            }
        }
        (_, Some(true)) if played >= best => {
            finding(MoveClass::Best, Confidence::High, &[MoveTag::FoundMate])
        }
        (_, Some(true)) => finding(MoveClass::Good, Confidence::High, &[MoveTag::FoundMate]),
        // Bỏ lỡ đường chiếu hết mà vẫn thắng rõ thì chưa phải sai lầm lớn.
        (Some(true), None) => {
            let class = match played {
                WINNING.. => MoveClass::Inaccuracy,
                0.. => MoveClass::Mistake,
                _ => MoveClass::Blunder,
            };
            finding(class, Confidence::Medium, &[MoveTag::MissedMate])
        }
        (Some(true), Some(false)) => finding(
            MoveClass::Blunder,
            Confidence::High,
            &[MoveTag::MissedMate, MoveTag::TurningPoint],
        ),
        // Vốn đã thua rõ thì để hết nhanh hơn không còn là bước ngoặt.
        (None, Some(false)) if best <= -WINNING => {
            finding(MoveClass::Mistake, Confidence::High, &[])
        }
        (None, Some(false)) => finding(
            MoveClass::Blunder,
            Confidence::High,
            &[MoveTag::TurningPoint],
        ),
        // Đằng nào cũng thua: chống được lâu nhất là tốt nhất.
        (Some(false), _) if played >= best => finding(MoveClass::Best, Confidence::High, &[]),
        (Some(false), _) => finding(MoveClass::Inaccuracy, Confidence::High, &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EVAL_VERSION, MATE, puzzle::SOLVER_VERSION};

    #[test]
    fn the_version_names_every_part() {
        let parts: Vec<_> = REVIEW_VERSION.split('.').collect();
        assert!(parts.contains(&format!("eval-{EVAL_VERSION}").as_str()));
        assert!(parts.contains(&SOLVER_VERSION));
    }

    #[test]
    fn mates_are_named_and_never_subtracted() {
        use MoveClass::*;
        let class = |best, played| {
            let found = judge(best, played, 8);
            let mate = mate_distance(best).or(mate_distance(played)).is_some();
            assert_eq!(found.loss.is_none(), mate || !contested(best));
            (found.class, found.tags)
        };
        let (win, slow, lost, sooner) = (MATE - 3, MATE - 7, 4 - MATE, 2 - MATE);
        let turning = MoveTag::TurningPoint;
        assert_eq!(class(win, win), (Best, vec![MoveTag::FoundMate]));
        assert_eq!(class(win, slow), (Good, vec![MoveTag::FoundMate]));
        assert_eq!(class(win, 900), (Inaccuracy, vec![MoveTag::MissedMate]));
        assert_eq!(class(win, 100), (Mistake, vec![MoveTag::MissedMate]));
        assert_eq!(class(win, lost).0, Blunder);
        assert_eq!(class(20, lost), (Blunder, vec![turning]));
        assert_eq!(class(-900, lost), (Mistake, vec![]));
        assert_eq!(class(lost, lost), (Best, vec![]));
        assert_eq!(class(lost, sooner), (Inaccuracy, vec![]));
        assert_eq!(class(20, -400), (Blunder, vec![turning]));
        assert_eq!(class(20, 15), (Best, vec![]));
        assert_eq!(class(-900, -1_000).0, Inaccuracy);
    }

    #[test]
    fn a_shallow_search_is_not_a_grade() {
        let found = judge(50, 0, MIN_DEPTH - 1);
        assert_eq!(found.class, MoveClass::Unclear);
        assert_eq!(found.loss, None);
    }
}
