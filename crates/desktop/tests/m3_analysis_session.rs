use dt_desktop::m3_analysis_session::{AnalysisSession, AnalysisStanding};
use dt_protocol::analysis::{AnalysisReport, ReportState};
use dt_protocol::Id;
use serde_json::{from_value, Value};

fn report(index: usize) -> AnalysisReport {
    let fixtures: Value =
        serde_json::from_slice(include_bytes!("../../../contracts/analysis-v1.json")).unwrap();
    from_value(fixtures["reports"][index].clone()).unwrap()
}

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

#[test]
fn completed_goal_survives_cancelled_retry_and_late_delivery() {
    let mut session = AnalysisSession::default();
    let original = report(0);
    let source = original.job.source.clone();
    assert!(session.start(original.job.clone(), &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Running);
    assert!(session.panel(&source).last_report.is_none());
    assert!(session.accept(&original, &source));
    let verified = session.panel(&source).verified_goal.unwrap().clone();
    assert_eq!(verified.outcome, "Đạt mục tiêu");
    assert!(!session.accept(&original, &source));
    assert!(!session.start(original.job.clone(), &source));

    let mut retry = original.clone();
    retry.job.analysis_id = id("retry");
    assert!(session.start(retry.job.clone(), &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Running);
    assert_eq!(session.panel(&source).verified_goal, Some(&verified));
    assert_eq!(session.cancel().unwrap().analysis_id, retry.job.analysis_id);
    assert!(session.cancel().is_none());
    assert!(!session.accept(&retry, &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Cancelled);
    assert_eq!(session.panel(&source).verified_goal, Some(&verified));
    assert_eq!(
        session.panel(&source).last_report.unwrap().goal,
        Some(verified)
    );
}

#[test]
fn provisional_move_report_keeps_proven_goal_and_coverage_is_not_progress() {
    let mut session = AnalysisSession::default();
    let original = report(0);
    let source = original.job.source.clone();
    assert!(session.start(original.job.clone(), &source));
    assert!(session.accept(&original, &source));

    let mut partial = original.clone();
    partial.job.analysis_id = id("partial");
    partial.status = ReportState::Provisional;
    partial.moves.clear();
    partial.assessed_moves = 0;
    partial.game_quality = None;
    partial.attempt_assessment = None;
    assert!(partial.validate().is_ok());
    assert!(session.start(partial.job.clone(), &source));
    assert!(session.accept(&partial, &source));
    let panel = session.panel(&source);
    assert_eq!(panel.standing, AnalysisStanding::Provisional);
    let summary = panel.last_report.unwrap();
    assert_eq!(summary.coverage, "0/1 nước đã chấm");
    assert_eq!(summary.quality, "Chưa đủ căn cứ chấm điểm");
    assert!(summary.goal.is_none());
    assert_eq!(panel.verified_goal.unwrap().outcome, "Đạt mục tiêu");

    let other = report(3);
    assert!(session.start(other.job.clone(), &other.job.source));
    assert!(session.panel(&source).last_report.is_none());
    assert!(session.panel(&other.job.source).verified_goal.is_none());
    assert!(session.accept(&other, &other.job.source));
    assert_eq!(
        session
            .panel(&other.job.source)
            .last_report
            .unwrap()
            .coverage,
        "1/2 nước đã chấm"
    );
}

#[test]
fn version_or_source_changes_clear_data_and_reject_late_results() {
    let mut session = AnalysisSession::default();
    let original = report(0);
    let source = original.job.source.clone();
    assert!(session.start(original.job.clone(), &source));
    assert!(session.accept(&original, &source));
    let mut new_model = original.clone();
    new_model.job.analysis_id = id("new-model");
    new_model.job.model = id("model-2");
    assert!(session.start(new_model.job.clone(), &source));
    assert!(session.panel(&source).verified_goal.is_none());
    assert!(session.panel(&source).last_report.is_none());
    assert!(!session.accept(&original, &source));
    let mut malformed = new_model.clone();
    malformed.eligible_moves += 1;
    assert!(!session.accept(&malformed, &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Running);
    assert_eq!(
        session.reset().unwrap().analysis_id,
        new_model.job.analysis_id
    );
    assert!(!session.accept(&new_model, &source));
    assert!(!session.start(new_model.job, &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Idle);
}

#[test]
fn worker_cancel_is_announced_once_without_erasing_previous_report() {
    let original = report(0);
    let source = original.job.source.clone();
    let mut session = AnalysisSession::default();
    assert!(session.start(original.job.clone(), &source));
    assert!(session.accept(&original, &source));
    let mut cancelled = report(2);
    cancelled.job.analysis_id = id("worker-cancel");
    assert!(cancelled.validate().is_ok());
    assert!(session.start(cancelled.job.clone(), &source));
    assert!(session.accept(&cancelled, &source));
    assert!(!session.accept(&cancelled, &source));
    assert_eq!(session.panel(&source).standing, AnalysisStanding::Cancelled);
    assert!(session.panel(&source).verified_goal.is_some());
}
