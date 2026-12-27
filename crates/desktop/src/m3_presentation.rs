//! Presentation adapter for future M3 screens; does not enable a game mode.
//! Only displays validated, current B results. No scoring, rule calculation,
//! answer lookup, progress writes or ability to play a move.
use dt_protocol::analysis::{
    AnalysisJob, AnalysisReport, AnalysisSource, Confidence, ProfileSummary, ReportState,
};
use dt_protocol::puzzle::{AttemptAssessment, Comparison, GoalEvidence, GoalStatus};
use dt_protocol::Id;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoalSummary {
    pub outcome: &'static str,
    pub evidence: &'static str,
    pub comparison: &'static str,
    pub points: String,
    pub independence: &'static str,
}

fn goal_summary(grade: &AttemptAssessment) -> GoalSummary {
    let outcome = match grade.status {
        GoalStatus::SolvedVerified => "Đạt mục tiêu",
        GoalStatus::NotSolved => "Chưa đạt mục tiêu",
        GoalStatus::Provisional => "Chưa đủ căn cứ",
        GoalStatus::Cancelled => "Đã hủy phân tích",
    };
    let evidence = match (grade.status, grade.evidence) {
        (GoalStatus::SolvedVerified, GoalEvidence::Proven) => "Đã kiểm chứng mục tiêu",
        (GoalStatus::SolvedVerified, GoalEvidence::ObservedTerminal) => {
            "Đạt qua kết quả ván; chưa chứng minh bắt buộc hoặc tối ưu"
        }
        (GoalStatus::NotSolved, GoalEvidence::ObservedTerminal) => "Kết quả ván chưa đạt mục tiêu",
        (_, GoalEvidence::Proven) => "Kết luận đã kiểm chứng",
        (_, GoalEvidence::ObservedTerminal) => "Có kết quả ván; chưa đủ căn cứ xác nhận lời giải",
        (_, GoalEvidence::Estimated) => "Ước tính theo ngân sách tìm kiếm",
        (_, GoalEvidence::Unknown) => "Chưa đủ bằng chứng",
    };
    let proven =
        grade.status == GoalStatus::SolvedVerified && grade.evidence == GoalEvidence::Proven;
    let comparison = match grade.comparison {
        Comparison::Matched if proven => "Khớp phương án tham chiếu đã kiểm chứng",
        Comparison::Equivalent if proven => "Đã kiểm chứng: phương án tương đương",
        Comparison::Better if proven => "Đã kiểm chứng: phương án tốt hơn",
        Comparison::Matched => "Khớp đường tham chiếu; chưa chứng minh tối ưu",
        Comparison::Different => "Khác đường tham chiếu",
        _ => "Chưa chứng minh mức tương đương hoặc tốt hơn",
    };
    GoalSummary {
        outcome,
        evidence,
        comparison,
        points: grade.points.map_or("Chưa có điểm".into(), |p| {
            format!("{p}/{} điểm", grade.max_points)
        }),
        // Eligibility is only source metadata, not evidence of aptitude.
        independence: if grade.independent_eligible {
            "Lần giải đủ điều kiện xét độc lập; không phải kết luận trình độ"
        } else {
            "Không tính là lần giải độc lập"
        },
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisSummary {
    pub coverage: String,
    pub quality: String,
    pub limitation: &'static str,
    pub goal: Option<GoalSummary>,
}

/// A2 can call this before consuming its current read-only job. When a
/// report is stale or cancelled, there is no projected score to display.
pub fn analysis_summary(
    report: &AnalysisReport,
    current: &AnalysisSource,
    active: Option<&AnalysisJob>,
) -> Option<AnalysisSummary> {
    if !report.matches_active(current, active) {
        return None;
    }
    // Completion means every subject move has been classified. Scoring-v2
    // deliberately excludes decided positions from numeric quality, so
    // assessed < eligible does not imply unfinished analysis.
    let partial = report.status != ReportState::Complete;
    let coverage = if report.eligible_moves == 0 {
        "Không có nước đủ điều kiện chấm".into()
    } else if partial {
        format!(
            "{}/{} nước đã chấm",
            report.assessed_moves, report.eligible_moves
        )
    } else if report.assessed_moves < report.eligible_moves {
        format!(
            "{}/{} nước có điểm · đã xét đủ",
            report.assessed_moves, report.eligible_moves
        )
    } else {
        format!(
            "{}/{} nước đã chấm",
            report.assessed_moves, report.eligible_moves
        )
    };
    let quality = report
        .game_quality
        .map_or("Chưa đủ căn cứ chấm điểm".into(), |q| {
            let label = if partial {
                "Chất lượng tạm tính"
            } else {
                "Chất lượng nước đi"
            };
            format!("{label}: {q}/100")
        });
    Some(AnalysisSummary {
        coverage,
        quality,
        limitation: if partial {
            "Chỉ phản ánh phần đã chấm; chưa phải đánh giá trình độ"
        } else {
            "Điểm chất lượng ván không phải xếp hạng thi đấu"
        },
        goal: report.attempt_assessment.as_ref().map(goal_summary),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfilePresentation {
    pub challenge_points: String,
    pub quality: String,
    pub estimate: String,
    pub sample: String,
}

/// The estimate is supplied by B for this exact profile/version; a high
/// quality on one move never produces a skill estimate in the UI.
pub fn profile_presentation(
    profile: &ProfileSummary,
    requested_profile: &Id,
    scoring_version: &Id,
    model: &Id,
    eval_version: &Id,
) -> Option<ProfilePresentation> {
    profile.validate().ok()?;
    if &profile.profile_id != requested_profile
        || &profile.scoring_version != scoring_version
        || &profile.model != model
        || &profile.eval_version != eval_version
    {
        return None;
    }
    Some(ProfilePresentation {
        challenge_points: format!("{} điểm Giải thế", profile.challenge_points),
        quality: profile
            .quality
            .map_or("Chưa đủ căn cứ chấm điểm".into(), |q| {
                format!("Chất lượng: {q}/100")
            }),
        estimate: profile.estimate.as_ref().map_or(
            "Chưa đủ dữ liệu đánh giá trình độ".into(),
            |estimate| {
                let confidence = match estimate.confidence {
                    Confidence::High => "cao",
                    Confidence::Medium => "vừa",
                    Confidence::Low => "thấp",
                    Confidence::Unknown => "chưa xác định",
                };
                format!(
                    "Trình độ luyện tập: {} · độ tin cậy {confidence}",
                    match estimate.band.as_str() {
                        "beginner" => "Đang làm quen",
                        "easy" => "Dễ",
                        "medium" => "Vừa",
                        "hard" => "Khó",
                        other => other,
                    }
                )
            },
        ),
        sample: format!(
            "{} ván · {} lần giải độc lập · {} nước đã chấm",
            profile.games_assessed, profile.independent_puzzles, profile.scored_moves
        ),
    })
}
