use dt_desktop::m3_puzzle_session::{catalog, PuzzleSession, StudyKind};
use dt_engine::puzzle::{assess, Library};
use dt_host::Host;
use dt_protocol::{
    puzzle::{AttemptAction, AttemptMode, AttemptPhase, GoalStatus, HintLevel, HintRequestLevel},
    Id, Move,
};
fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}
fn host() -> Host {
    let host = Host::open(":memory:").unwrap();
    assert!(catalog(&host).unwrap().is_empty());
    host.attach_puzzles(Library::bundled().unwrap()).unwrap();
    host
}
#[test]
fn real_book_excerpt_replays_root_without_fictitious_draw_and_retry_is_sticky() {
    let host = host();
    let entries = catalog(&host).unwrap();
    assert_eq!(entries.len(), 1_318);
    let puzzle = entries
        .iter()
        .find(|p| p.key.puzzle_id == id("thu-binh-bai-chien"))
        .unwrap();
    let mut session = PuzzleSession::start(&host, id("me"), puzzle, id("start")).unwrap();
    assert!(session.study().is_none());
    let root = session.attempt().state.board.clone();
    let book: Move = "e2c0".parse().unwrap();
    let different = session
        .attempt()
        .state
        .legal
        .iter()
        .find(|mv| **mv != book)
        .copied()
        .unwrap();
    assert!(session.play(&host, different, id("move")).unwrap().ok);
    assert_ne!(&session.attempt().state.board, &root);
    assert!(session.reveal(&host, id("reveal")).unwrap());
    let frozen = session.attempt().clone();
    assert_eq!(frozen.mode, AttemptMode::Study);
    assert!(frozen.solution_seen);
    let study = session.study().unwrap();
    let excerpt = &study.lines()[0];
    assert_eq!(excerpt.kind, StudyKind::Book);
    assert_eq!(excerpt.moves, vec![book]);
    assert_eq!(excerpt.board_at(0), Some(&root));
    assert_eq!(excerpt.outcome_at(1), None);
    assert!(study
        .lines()
        .iter()
        .skip(1)
        .all(|line| line.kind == StudyKind::VerifiedContinuation && line.terminal.is_some()));
    assert_eq!(host.attempt(&id("me"), &frozen.attempt_id).unwrap(), frozen);
    assert!(!session.can_play());
    assert!(session.play(&host, book, id("forbidden")).is_err());
    session.close_study();
    assert!(session.study().is_none());
    let reopened = PuzzleSession::reopen(&host, id("me"), &frozen.attempt_id).unwrap();
    assert!(reopened.study().is_none());
    assert_eq!(reopened.attempt(), &frozen);
    assert!(
        session
            .command(&host, AttemptAction::Retry {}, id("retry"))
            .unwrap()
            .ok
    );
    assert_ne!(session.attempt().attempt_id, frozen.attempt_id);
    assert!(session.attempt().solution_seen);
    assert!(!session.attempt().independent());
    assert!(session.study().is_none());
    assert_eq!(&session.attempt().state.board, &root);
}

#[test]
fn real_host_records_hint_then_freezes_and_early_submit_never_earns_completion() {
    let h = host();
    let puzzle = catalog(&h)
        .unwrap()
        .into_iter()
        .find(|p| p.key.puzzle_id == id("song-lo-khuy-ngu"))
        .unwrap();
    let mut session = PuzzleSession::start(&h, id("me"), &puzzle, id("start")).unwrap();
    let initial = session.attempt().state.clone();
    let hint = session
        .request_hint(&h, HintRequestLevel::Idea, id("hint"))
        .unwrap()
        .unwrap();
    assert_eq!(session.attempt().highest_hint, HintLevel::Idea);
    assert_eq!(session.attempt().state, initial);
    assert!(!session.attempt().independent());
    assert!(
        session
            .command(&h, AttemptAction::Submit {}, id("submit"))
            .unwrap()
            .ok
    );
    assert!(hint.cancel.is_cancelled());
    assert_eq!(session.attempt().phase, AttemptPhase::Submitted);
    assert!(!session.can_play());
    let waiting = h.assess(&id("me"), &session.attempt().attempt_id).unwrap();
    let findings = assess(&waiting.job, &waiting.cancel).unwrap();
    let report = h
        .finish_assessment(&waiting.job.analysis_id, findings)
        .unwrap()
        .unwrap();
    let grade = report.attempt_assessment.unwrap();
    assert_eq!(grade.status, GoalStatus::Provisional);
    assert!(grade.points.is_none());
    assert!(!grade.independent_eligible);
}
