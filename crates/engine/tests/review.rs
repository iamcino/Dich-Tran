//! Phân tích ván đã xong: đúng gốc, đúng luật, lặp lại được và không tự nhận điều chưa biết.

use dt_engine::{CancelToken, MODEL, REVIEW_VERSION, Review, review, scoring::SCORING_VERSION};
use dt_protocol::{
    Side,
    analysis::{AnalysisJob, MoveAssessment, MoveClass, MoveTag, ReportState},
};
use dt_rules::Position;
use serde_json::{Value, json};

/// Đỏ đưa Xe vào ăn Sĩ rồi mất Xe ở lượt 5.
const LOSES_A_ROOK: &str = "a0a1 b9c7 a1d1 c6c5 d1d9 e9d9";

fn game(start: &Position, moves: &str, subject: &str, nodes: u64) -> AnalysisJob {
    let mut end = start.clone();
    for mv in moves.split_whitespace() {
        end.try_make(mv.parse().unwrap()).unwrap();
    }
    let history: Vec<&str> = moves.split_whitespace().collect();
    let ruled = end.outcome(dt_rules::Ruleset::CasualV1);
    let state = json!({
        "v": 1, "match_id": "van", "rev": history.len(), "ply": history.len(),
        "status": "finished", "turn": end.turn().as_str(), "board": end.board().to_vec(),
        "history": history, "legal": [], "check": end.in_check(), "ruleset": "casual-v1",
        "reason": ruled.as_ref().map_or("resign", |end| end.reason.as_str()),
        "winner": ruled.as_ref().map_or("black", |end| end.winner.as_str()),
        "initial_board": start.board().to_vec(), "initial_turn": start.turn().as_str(),
    });
    decode(json!({
        "v": 1, "analysis_id": "viec", "source_sha256": "0".repeat(64),
        "source": {
            "kind": "game", "state": state, "subject": subject, "profile_id": null,
            "terms": { "ruleset": "casual-v1", "pace": "standard", "rule_edition": 1 },
        },
        "model": MODEL, "eval_version": REVIEW_VERSION, "scoring_version": SCORING_VERSION,
        "limits": { "time_ms": 600_000, "nodes": nodes, "threads": 1 },
    }))
}

fn decode(job: Value) -> AnalysisJob {
    AnalysisJob::decode(job.to_string().as_bytes()).unwrap()
}

fn run(job: &AnalysisJob) -> Review {
    let done = review(job, &CancelToken::default(), |_, _| {}).unwrap();
    done.report.validate().unwrap();
    done
}

fn play(start: &Position, moves: &str, subject: &str) -> Review {
    run(&game(start, moves, subject, 50_000))
}

/// Phần không phụ thuộc tốc độ máy.
fn verdicts(done: &Review) -> Vec<(u32, MoveClass, Option<u8>, Vec<MoveTag>)> {
    let line = |m: &MoveAssessment| (m.ply, m.class, m.quality, m.tags.clone());
    done.report.moves.iter().map(line).collect()
}

#[test]
fn a_thrown_rook_is_the_turning_point() {
    let done = play(&Position::initial(), LOSES_A_ROOK, "red");
    let report = &done.report;
    assert_eq!(report.status, ReportState::Complete);
    assert_eq!((report.assessed_moves, report.eligible_moves), (3, 3));
    assert_eq!(done.stages.opening.moves, 3);
    assert_eq!(done.stages.total().quality(), report.game_quality);
    let last = &report.moves[2];
    assert_eq!((last.ply, last.class), (5, MoveClass::Blunder));
    assert_eq!(last.tags, [MoveTag::TurningPoint]);
    assert!(last.quality.unwrap() < 5);
    assert!(report.moves[..2].iter().all(|m| m.quality > last.quality));

    // Biến nào cũng đi được từ đúng thế trước nước đó.
    let mut pos = Position::initial();
    for (i, mv) in LOSES_A_ROOK.split_whitespace().enumerate() {
        if let Some(m) = report.moves.iter().find(|m| m.ply as usize == i + 1) {
            for found in [&m.best, &m.played_eval].into_iter().flatten() {
                let mut line = pos.clone();
                for mv in &found.pv {
                    let mv: String = serde_json::from_value(json!(mv)).unwrap();
                    line.try_make(mv.parse().unwrap()).unwrap();
                }
            }
        }
        pos.try_make(mv.parse().unwrap()).unwrap();
    }

    let black = play(&Position::initial(), LOSES_A_ROOK, "black");
    assert!(black.report.moves.iter().all(|m| m.side == Side::Black));
    assert_eq!(black.report.moves[2].class, MoveClass::Best);
}

#[test]
fn the_same_job_gives_the_same_grades() {
    let first = play(&Position::initial(), LOSES_A_ROOK, "red");
    let again = play(&Position::initial(), LOSES_A_ROOK, "red");
    assert_eq!(verdicts(&first), verdicts(&again));
}

#[test]
fn moves_in_a_settled_game_are_named_but_not_scored() {
    // Đen hơn hai Xe: nước nào của hai bên cũng chỉ được xếp loại.
    let start = Position::from_fen("r2ak1b1r/9/9/p3p3p/9/9/P3P3P/9/9/2BAK1B2 w").unwrap();
    for subject in ["red", "black"] {
        let done = play(&start, "a3a4 a6a5", subject);
        assert_eq!(done.report.status, ReportState::Complete);
        assert_eq!(done.report.moves.len(), 1);
        assert_ne!(done.report.moves[0].class, MoveClass::Unclear);
        assert_eq!(done.report.game_quality, None);
        let coverage = (done.report.assessed_moves, done.report.eligible_moves);
        assert_eq!(coverage, (0, 1));
    }
}

#[test]
fn mates_and_forced_moves_have_no_number() {
    // Hai Xe chiếu hết, Tướng Đen chỉ còn một nước ở giữa.
    let start = Position::from_fen("4k4/9/R8/1R7/9/9/9/9/9/3K5 w").unwrap();
    let red = play(&start, "b6b8 e9f9 a7a9", "red");
    assert_eq!(red.report.game_quality, None);
    for m in &red.report.moves {
        assert_eq!((m.class, m.quality), (MoveClass::Best, None), "{m:?}");
        assert_eq!(m.tags, [MoveTag::FoundMate]);
    }
    let black = play(&start, "b6b8 e9f9 a7a9", "black");
    assert_eq!(black.report.moves[0].class, MoveClass::Forced);
    assert_eq!(
        (black.report.assessed_moves, black.report.eligible_moves),
        (0, 0)
    );

    let missed = play(&start, "a7a6", "red");
    assert_eq!(missed.report.moves[0].quality, None);
}

#[test]
fn too_small_a_budget_is_said_plainly() {
    let done = run(&game(&Position::initial(), LOSES_A_ROOK, "red", 30));
    assert_eq!(done.report.status, ReportState::Provisional);
    assert_eq!(
        (done.report.assessed_moves, done.report.eligible_moves),
        (0, 3)
    );
    assert_eq!(done.report.game_quality, None);
}

#[test]
fn a_cancelled_review_carries_nothing() {
    let cancel = CancelToken::default();
    let job = game(&Position::initial(), LOSES_A_ROOK, "red", 50_000);
    let done = review(&job, &cancel, |done, _| {
        if done == 1 {
            cancel.cancel();
        }
    })
    .unwrap();
    assert_eq!(done.report.status, ReportState::Cancelled);
    done.report.validate().unwrap();
}

#[test]
fn a_job_for_another_version_is_refused() {
    let job = game(&Position::initial(), LOSES_A_ROOK, "red", 1_000);
    for field in ["model", "eval_version", "scoring_version"] {
        let mut other = serde_json::to_value(&job).unwrap();
        other[field] = json!("khac");
        assert!(review(&decode(other), &CancelToken::default(), |_, _| {}).is_err());
    }
}
