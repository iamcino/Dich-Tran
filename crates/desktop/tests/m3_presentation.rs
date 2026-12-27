use dt_desktop::m3_presentation::{analysis_summary, profile_presentation};
use dt_protocol::{
    analysis::{AnalysisReport, ProfileSummary},
    Id,
};
use serde_json::{from_value, Value};

fn fixtures() -> Value {
    serde_json::from_slice(include_bytes!("../../../contracts/analysis-v1.json")).unwrap()
}
fn report(index: usize) -> AnalysisReport {
    from_value(fixtures()["reports"][index].clone()).unwrap()
}
fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

#[test]
fn terminal_win_is_not_proven_superiority_and_alternative_is_not_routed_to_answer() {
    let observed = report(4);
    let summary = analysis_summary(&observed, &observed.job.source, Some(&observed.job)).unwrap();
    let goal = summary.goal.unwrap();
    assert_eq!(goal.outcome, "Đạt mục tiêu");
    assert!(goal.evidence.contains("chưa chứng minh"));
    assert!(goal.comparison.contains("Chưa chứng minh"));
    assert!(!goal.comparison.contains("Đã kiểm chứng"));
    assert!(goal.independence.contains("không phải kết luận trình độ"));
    let proven = report(0);
    let summary = analysis_summary(&proven, &proven.job.source, Some(&proven.job)).unwrap();
    let goal = summary.goal.unwrap();
    assert_eq!(goal.outcome, "Đạt mục tiêu");
    assert_eq!(goal.comparison, "Đã kiểm chứng: phương án tương đương");
    assert_eq!(goal.points, "100/100 điểm");
    assert!(
        !goal.comparison.contains("b7b9"),
        "presentation never returns reference moves"
    );
}

#[test]
fn high_partial_grade_always_has_coverage_and_not_skill_estimate() {
    let partial = report(3);
    let summary = analysis_summary(&partial, &partial.job.source, Some(&partial.job)).unwrap();
    assert_eq!(summary.coverage, "1/2 nước đã chấm");
    assert_eq!(summary.quality, "Chất lượng tạm tính: 100/100");
    assert!(summary.limitation.contains("chưa phải đánh giá trình độ"));
    let unscored = report(1);
    let summary = analysis_summary(&unscored, &unscored.job.source, Some(&unscored.job)).unwrap();
    assert_eq!(summary.coverage, "0/2 nước đã chấm");
    assert_eq!(summary.quality, "Chưa đủ căn cứ chấm điểm");
    let p: ProfileSummary = from_value(fixtures()["profile"].clone()).unwrap();
    let view = profile_presentation(
        &p,
        &p.profile_id,
        &p.scoring_version,
        &p.model,
        &p.eval_version,
    )
    .unwrap();
    assert_eq!(view.quality, "Chất lượng: 100/100");
    assert_eq!(view.estimate, "Chưa đủ dữ liệu đánh giá trình độ");
    assert!(view.sample.contains("1 nước đã chấm"));
    assert!(profile_presentation(
        &p,
        &id("other-profile"),
        &p.scoring_version,
        &p.model,
        &p.eval_version
    )
    .is_none());
    assert!(profile_presentation(
        &p,
        &p.profile_id,
        &id("scoring-new"),
        &p.model,
        &p.eval_version
    )
    .is_none());
}

#[test]
fn stale_cancelled_and_invalid_reports_have_no_presentation() {
    let r = report(0);
    assert!(analysis_summary(&r, &r.job.source, None).is_none());
    let mut job = r.job.clone();
    job.model = id("different");
    assert!(analysis_summary(&r, &job.source, Some(&job)).is_none());
    let cancel = report(2);
    assert!(analysis_summary(&cancel, &cancel.job.source, Some(&cancel.job)).is_none());
    let mut invalid = report(3);
    invalid.eligible_moves = 1;
    assert!(analysis_summary(&invalid, &invalid.job.source, Some(&invalid.job)).is_none());
}

#[test]
fn unsuccessful_terminal_is_not_described_as_success() {
    use dt_protocol::puzzle::{Comparison, GoalStatus};
    let mut lost = report(4);
    let grade = lost.attempt_assessment.as_mut().unwrap();
    grade.status = GoalStatus::NotSolved;
    grade.comparison = Comparison::Different;
    grade.points = None;
    grade.independent_eligible = false;
    let goal = analysis_summary(&lost, &lost.job.source, Some(&lost.job))
        .unwrap()
        .goal
        .unwrap();
    assert_eq!(goal.outcome, "Chưa đạt mục tiêu");
    assert_eq!(goal.evidence, "Kết quả ván chưa đạt mục tiêu");
}

#[test]
fn scoring_v2_complete_classification_does_not_mean_every_move_has_points() {
    use dt_protocol::analysis::ReportState;
    // Contract-valid fixture: two black plies, only the first has numeric
    // quality. The second was classified, but not scored.
    let mut complete = report(3);
    complete.job.scoring_version = id("scoring-v2");
    complete.status = ReportState::Complete;
    let mut excluded = complete.moves[0].clone();
    excluded.ply = 4;
    excluded.played = "b9c7".parse().unwrap();
    for eval in [&mut excluded.best, &mut excluded.played_eval]
        .into_iter()
        .flatten()
    {
        eval.mv = excluded.played;
        eval.pv = vec![excluded.played];
        eval.score = dt_protocol::Score::Cp(650);
    }
    excluded.quality = None;
    complete.moves.push(excluded);
    assert!(complete.validate().is_ok());
    let summary = analysis_summary(&complete, &complete.job.source, Some(&complete.job)).unwrap();
    assert_eq!(summary.quality, "Chất lượng nước đi: 100/100");
    assert_eq!(summary.coverage, "1/2 nước có điểm · đã xét đủ");
    assert!(!summary.limitation.contains("chưa phải"));
    complete.moves[0].quality = None;
    complete.assessed_moves = 0;
    complete.game_quality = None;
    let summary = analysis_summary(&complete, &complete.job.source, Some(&complete.job)).unwrap();
    assert_eq!(summary.quality, "Chưa đủ căn cứ chấm điểm");
    assert_eq!(summary.coverage, "0/2 nước có điểm · đã xét đủ");
    // Reverse case: all available moves have numeric scores, but the
    // worker's provisional state still marks the report as unfinished.
    complete.status = ReportState::Provisional;
    for row in &mut complete.moves {
        row.quality = Some(100);
    }
    complete.assessed_moves = 2;
    complete.game_quality = Some(100);
    let summary = analysis_summary(&complete, &complete.job.source, Some(&complete.job)).unwrap();
    assert_eq!(summary.quality, "Chất lượng tạm tính: 100/100");
    assert_eq!(summary.coverage, "2/2 nước đã chấm");
}

#[test]
fn beginner_profile_has_a_localized_label_not_a_raw_band() {
    use dt_protocol::analysis::{Confidence, SkillEstimate};
    let mut p: ProfileSummary = from_value(fixtures()["profile"].clone()).unwrap();
    p.scoring_version = id("scoring-v2");
    p.quality = Some(30);
    p.estimate = Some(SkillEstimate {
        band: id("beginner"),
        confidence: Confidence::Low,
    });
    let summary = profile_presentation(
        &p,
        &p.profile_id,
        &p.scoring_version,
        &p.model,
        &p.eval_version,
    )
    .unwrap();
    assert_eq!(
        summary.estimate,
        "Trình độ luyện tập: Đang làm quen · độ tin cậy thấp"
    );
    assert!(!summary.estimate.contains("beginner"));
}
