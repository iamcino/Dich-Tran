//! Phân tích ván thường đã xong theo giao ước `analysis-v1`. Chỉ đọc ván, không đi được quân.

use dt_engine::{Review, Stages, Tally};
use dt_protocol::{
    analysis::{AnalysisReport, AnalysisSource, ReportState},
    ErrorCode, Id, Side, Status,
};
use dt_storage::NewReport;

use crate::{
    clock::opposite,
    game::Game,
    host::{corrupt, to_json, wall_ms, Host, HostError, Result, Worker},
    profile::VERSIONS,
    puzzle::{wire_terms, Assessment, Subject},
    ENGINE_ID,
};

/// Ngân sách của mỗi lần tìm, mỗi nước nhiều nhất hai lần. Số nút dừng trước ở máy thường, nên
/// chấm lại vẫn ra kết quả cũ.
const NODES: u64 = 100_000;
const TIME_MS: u64 = 5_000;

impl Host {
    /// Việc phân tích các nước của `subject` trong một ván thường đã xong. `who` phải giữ một ghế.
    ///
    /// Chạy [`dt_engine::review`] trên luồng khác rồi đưa kết quả cho [`Host::finish_review`].
    /// Việc trước của cùng bên trong ván này, nếu còn, bị hủy. Hủy bằng `cancel` của việc.
    pub fn review_game(&self, who: &Id, match_id: &Id, subject: Side) -> Result<Assessment> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, _| w.review_game(&who, &id, subject))
    }

    /// Lưu và trả về báo cáo. Báo cáo `cancelled` không được lưu.
    ///
    /// `None` khi việc này không còn là việc đang chờ của ván.
    pub fn finish_review(&self, review: Review) -> Result<Option<AnalysisReport>> {
        self.call(move |w, _| w.finish_review(review))
    }

    /// Báo cáo đã lưu gần nhất của một bên trong ván thường.
    pub fn game_report(
        &self,
        who: &Id,
        match_id: &Id,
        subject: Side,
    ) -> Result<Option<AnalysisReport>> {
        let (who, id) = (who.clone(), match_id.clone());
        self.call(move |w, _| {
            w.reviewable(&who, &id)?;
            w.store
                .game_report(&id, side_name(subject))?
                .map(|json| AnalysisReport::decode(json.as_bytes()).map_err(corrupt))
                .transpose()
        })
    }
}

impl Worker {
    fn reviewable(&mut self, who: &Id, id: &Id) -> Result<&Game> {
        let entry = self.open_common(id)?;
        let seated = entry.game.holds(who, Side::Red) || entry.game.holds(who, Side::Black);
        // Ván của lượt giải được đánh giá theo mục tiêu của thế, xem `Host::assess`.
        if entry.puzzle || !seated || who.as_str() == ENGINE_ID {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        Ok(&entry.game)
    }

    fn review_game(&mut self, who: &Id, id: &Id, subject: Side) -> Result<Assessment> {
        let game = self.reviewable(who, id)?;
        if game.status() != Status::Finished {
            return Err(HostError::Refused(ErrorCode::Forbidden));
        }
        let source = AnalysisSource::Game {
            state: Box::new(game.snapshot()),
            subject,
            profile_id: player(game, subject),
            terms: wire_terms(game),
        };
        let waiting = Assessment::new(source, NODES, TIME_MS)?;
        let subject = Subject::game(id, subject);
        self.assessments.put(subject, waiting.clone());
        Ok(waiting)
    }

    fn finish_review(&mut self, review: Review) -> Result<Option<AnalysisReport>> {
        let Review { report, stages } = review;
        let Some((key, waiting)) = self.assessments.find(&report.job.analysis_id) else {
            return Ok(None);
        };
        let AnalysisSource::Game {
            state,
            subject,
            profile_id,
            ..
        } = &waiting.job.source
        else {
            return Ok(None);
        };
        if report.job != waiting.job || stages.total().moves != report.assessed_moves {
            return Ok(None);
        }
        report
            .validate()
            .map_err(|e| HostError::Corrupt(e.to_owned()))?;
        if report.status != ReportState::Cancelled {
            let Stages {
                opening,
                middlegame,
                endgame,
            } = stages;
            let sums = [opening, middlegame, endgame].map(|t: Tally| (t.moves, t.quality));
            self.store.save_game_report(
                &state.match_id,
                side_name(*subject),
                profile_id.as_ref(),
                &sums,
                &NewReport {
                    versions: VERSIONS,
                    complete: report.status == ReportState::Complete,
                    json: &to_json(&report)?,
                    at_ms: wall_ms(),
                },
            )?;
        }
        self.assessments.cancel(&key);
        Ok(Some(report))
    }
}

/// Người đã đi bên này. `None` với máy, và khi một danh tính giữ cả hai ghế: hai người có thể
/// đang dùng chung máy, nên không biết nước nào của ai.
fn player(game: &Game, side: Side) -> Option<Id> {
    let holder = crate::engine::holder(game.setup(), side);
    let sure = holder.as_str() != ENGINE_ID && !game.holds(holder, opposite(side));
    sure.then(|| holder.clone())
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Red => "red",
        Side::Black => "black",
    }
}
