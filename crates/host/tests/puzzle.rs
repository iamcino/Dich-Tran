//! Lượt giải thế qua Host: lưu, mở lại, lệnh trùng, không lộ và không quên lời giải.

use std::{fs, path::PathBuf, thread};

use dt_engine::{
    puzzle::{assess, Library},
    Engine,
};
use dt_host::{Assessment, AttemptReply, Host, HostError, MatchState, ENGINE_ID};
use dt_protocol::{
    analysis::{AnalysisReport, ReportState},
    puzzle::{
        AttemptMode, AttemptPhase, AttemptView, Comparison, GoalEvidence, GoalStatus, HintLevel,
    },
    Command, EngineEvent, ErrorCode, Id, Receipt, Side, Status, Winner,
};
use rusqlite::Connection;
use serde_json::{json, Value};

const WIN: &str = "song-lo-khuy-ngu";
const DRAW: &str = "thu-binh-bai-chien";

/// Tệp ván riêng cho một test, xóa khi xong.
struct File(PathBuf);

impl File {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dt-puzzle-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn path(&self) -> PathBuf {
        self.0.join("games.sqlite")
    }

    fn open(&self) -> Host {
        with_puzzles(Host::open(self.path()).unwrap())
    }

    fn count(&self, table: &str) -> u32 {
        Connection::open(self.path())
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn with_puzzles(host: Host) -> Host {
    host.attach_puzzles(Library::bundled().unwrap()).unwrap();
    host
}

fn memory() -> Host {
    with_puzzles(Host::open(":memory:").unwrap())
}

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn me() -> Id {
    id("me")
}

fn try_start(
    host: &Host,
    who: &str,
    puzzle: &str,
    request: &str,
) -> Result<AttemptView, HostError> {
    let version = host.capabilities().unwrap().puzzles_v1;
    let start = json!({
        "v": 1, "profile_id": "me", "request_id": request,
        "puzzle": { "puzzle_id": puzzle, "catalog_version": version.unwrap_or(id("x")) },
    });
    host.start_attempt(&id(who), serde_json::from_value(start).unwrap())
}

fn start(host: &Host, puzzle: &str, request: &str) -> AttemptView {
    let attempt = try_start(host, "me", puzzle, request).unwrap();
    let puzzles = host.puzzles().unwrap();
    let public = puzzles.iter().find(|p| p.key == attempt.puzzle).unwrap();
    assert!(attempt.matches_puzzle(public));
    attempt
}

fn act_as(
    host: &Host,
    who: &str,
    seen: &AttemptView,
    request: &str,
    action: Value,
) -> Result<AttemptReply, HostError> {
    let command = json!({
        "v": 1, "attempt_id": seen.attempt_id, "expected_attempt_rev": seen.attempt_rev,
        "expected_match_rev": seen.state.rev, "request_id": request, "action": action,
    });
    host.command_attempt(&id(who), serde_json::from_value(command).unwrap())
}

/// Gửi lệnh theo đúng ảnh `seen`, kiểm biên nhận và việc ảnh mới nối tiếp ảnh cũ.
fn act(host: &Host, seen: &AttemptView, request: &str, action: Value) -> AttemptReply {
    let retry = action["op"] == "retry";
    let reply = act_as(host, "me", seen, request, action).unwrap();
    reply.receipt.validate().unwrap();
    reply.attempt.validate().unwrap();
    assert_eq!(retry && reply.receipt.ok, !reply.attempt.updates(seen));
    reply
}

fn ok(host: &Host, seen: &AttemptView, request: &str, action: Value) -> AttemptView {
    let reply = act(host, seen, request, action);
    assert_eq!(reply.receipt.error, None);
    assert_eq!(reply.receipt.applied_rev, Some(reply.attempt.attempt_rev));
    reply.attempt
}

fn error(host: &Host, seen: &AttemptView, request: &str, action: Value) -> ErrorCode {
    act(host, seen, request, action).receipt.error.unwrap()
}

fn reveal() -> Value {
    json!({ "op": "reveal_solution" })
}

fn game_command(seen: &AttemptView, request: &str, op: &str, mv: Option<&str>) -> Command {
    let mut value = json!({
        "v": 1, "op": op, "match_id": seen.state.match_id, "expected_rev": seen.state.rev,
        "request_id": request,
    });
    if let Some(mv) = mv {
        value["move"] = mv.into();
    }
    serde_json::from_value(value).unwrap()
}

fn play(host: &Host, seen: &AttemptView, mv: &str) -> Receipt {
    let request = format!("move-{}", seen.state.rev);
    host.submit(&me(), game_command(seen, &request, "move", Some(mv)))
        .unwrap()
}

/// Nước của ghế máy, do test chọn thay cho engine nhưng vẫn qua đúng đường của máy.
fn reply_with(host: &Host, seen: &AttemptView, mv: &str) -> Receipt {
    let job = host.engine_turn(&me(), &seen.state.match_id).unwrap();
    let request = json!(job.request);
    let best = json!({
        "op": "best", "search_id": request["search_id"], "match_id": request["match_id"],
        "rev": request["rev"], "model": request["model"], "move": mv, "reason": null,
        "score": { "kind": "cp", "value": 0 }, "pv": [mv], "depth": 1, "nodes": 1, "elapsed_ms": 1,
    });
    let best: EngineEvent = serde_json::from_value(best).unwrap();
    host.submit_best(best).unwrap().unwrap()
}

/// Đi lần lượt: nước lẻ của người, nước chẵn của máy.
fn play_all(host: &Host, mut seen: AttemptView, moves: &str) -> AttemptView {
    for mv in moves.split_whitespace() {
        let receipt = match seen.state.turn {
            Side::Red => play(host, &seen, mv),
            Side::Black => reply_with(host, &seen, mv),
        };
        assert_eq!(receipt.error, None, "{mv}");
        let next = host.attempt(&me(), &seen.attempt_id).unwrap();
        assert!(next.updates(&seen));
        seen = next;
    }
    seen
}

const BOOK: &str = "f8f9 e9f9 i7f7 e8f7 i6h8 f9f8 i9h7";

fn assess_now(host: &Host, attempt: &AttemptView) -> AnalysisReport {
    let Assessment { job, cancel } = host.assess(&me(), &attempt.attempt_id).unwrap();
    let findings = assess(&job, &cancel).unwrap();
    let report = host.finish_assessment(&job.analysis_id, findings);
    let report = report.unwrap().unwrap();
    report.validate().unwrap();
    report
}

fn refused<T: std::fmt::Debug>(result: Result<T, HostError>) -> ErrorCode {
    match result {
        Err(HostError::Refused(code)) => code,
        other => panic!("{other:?}"),
    }
}

fn state(host: &Host, attempt: &AttemptView) -> MatchState {
    host.state(&attempt.state.match_id).unwrap()
}

#[test]
fn nothing_is_offered_without_a_library() {
    let host = Host::open(":memory:").unwrap();
    let capabilities = host.capabilities().unwrap();
    assert_eq!(capabilities.puzzles_v1, None);
    assert!(capabilities.analysis_v1 && capabilities.profiles_v1);
    assert_eq!(host.puzzles().unwrap(), []);
    assert!(matches!(
        try_start(&host, "me", WIN, "s"),
        Err(HostError::UnknownPuzzle)
    ));

    let host = with_puzzles(host);
    let capabilities = host.capabilities().unwrap();
    for puzzle in host.puzzles().unwrap() {
        assert!(capabilities.can_start(&puzzle));
    }
    assert!(matches!(
        try_start(&host, "me", "the-la", "s"),
        Err(HostError::UnknownPuzzle)
    ));
}

/// Từ lúc bắt đầu tới khi thắng, qua hai lần mở lại tệp.
#[test]
fn a_solved_attempt_survives_reopening() {
    let file = File::new("solved");
    let host = file.open();
    let first = start(&host, WIN, "s");
    assert_eq!(
        (first.attempt_rev, first.mode, first.phase),
        (0, AttemptMode::SelfSolve, AttemptPhase::Active)
    );
    let game = state(&host, &first);
    assert_eq!(game.setup.black.as_str(), ENGINE_ID);
    assert!(!game.setup.allow_undo && game.clock.is_none());
    // Ván của lượt giải không lẫn vào danh sách ván thường.
    assert_eq!(host.list().unwrap(), []);

    let half = play_all(&host, first, "f8f9 e9f9 i7f7");
    drop(host);
    let host = file.open();
    let paused = host.attempt(&me(), &half.attempt_id).unwrap();
    assert!(paused.updates(&half));
    assert_eq!(paused.state.status, Status::Paused);
    assert_eq!(paused.phase, AttemptPhase::Active);
    assert_eq!(paused.state.history, half.state.history);

    let go = game_command(&paused, "go", "resume", None);
    assert!(host.submit(&me(), go).unwrap().ok);
    let resumed = host.attempt(&me(), &half.attempt_id).unwrap();
    let done = play_all(&host, resumed, "e8f7 i6h8 f9f8 i9h7");
    assert_eq!(done.phase, AttemptPhase::Finished);
    assert_eq!(done.attempt_rev, 1);
    assert_eq!(done.state.winner, Some(Winner::Red));
    assert_eq!(
        error(&host, &done, "late", json!({ "op": "submit" })),
        ErrorCode::Finished
    );
    assert_eq!(
        error(&host, &done, "drop", json!({ "op": "cancel" })),
        ErrorCode::Finished
    );
    assert_eq!(
        error(&host, &done, "h", json!({ "op": "hint", "level": "move" })),
        ErrorCode::Finished
    );

    let report = assess_now(&host, &done);
    let grade = report.attempt_assessment.as_ref().unwrap();
    assert_eq!(
        (grade.status, grade.evidence, grade.comparison),
        (
            GoalStatus::SolvedVerified,
            GoalEvidence::Proven,
            Comparison::Matched
        )
    );
    assert!(grade.independent_eligible);
    assert_eq!(grade.points, Some(200));
    let profile = host.profile(&me()).unwrap();
    assert_eq!(profile.challenge_points, 200);
    assert_eq!(profile.independent_puzzles, 1);
    drop(host);

    let host = file.open();
    assert_eq!(host.attempt(&me(), &done.attempt_id).unwrap(), done);
    let saved = host.attempt_report(&me(), &done.attempt_id).unwrap();
    assert_eq!(saved, Some(report));
    assert_eq!(host.profile(&me()).unwrap(), profile);
}

/// Đánh giá lại, giải lại, giải kém hơn hay mượn hồ sơ người khác đều không thêm điểm.
#[test]
fn points_cannot_be_farmed() {
    let host = memory();
    let points = |who: &str| host.profile(&id(who)).unwrap().challenge_points;
    let helped = start(&host, WIN, "helped");
    let hint = json!({ "op": "hint", "level": "move" });
    let helped = play_all(&host, ok(&host, &helped, "h", hint), BOOK);
    let assess = |attempt: &AttemptView| {
        let report = assess_now(&host, attempt).attempt_assessment.unwrap();
        (report.points, report.independent_eligible)
    };
    assert_eq!(points("me"), 0, "chưa đánh giá thì chưa có điểm");
    assert_eq!(assess(&helped), (Some(120), false));
    assert_eq!(assess(&helped), (Some(120), false));
    assert_eq!(points("me"), 120);
    let alone = play_all(&host, start(&host, WIN, "alone"), BOOK);
    assert_eq!(assess(&alone), (Some(200), true));
    assert_eq!(assess(&helped), (Some(120), false));
    let profile = host.profile(&me()).unwrap();
    assert_eq!(profile.challenge_points, 200);
    assert_eq!(profile.independent_puzzles, 1);
    assert!(!profile.recommendations.contains(&alone.puzzle));
    assert_eq!(points("nguoi-khac"), 0);
}

#[test]
fn starting_twice_with_one_request_makes_one_attempt() {
    let file = File::new("start");
    let host = file.open();
    let first = start(&host, WIN, "s");
    assert_eq!(start(&host, WIN, "s"), first);
    assert_eq!(
        refused(try_start(&host, "me", DRAW, "s")),
        ErrorCode::IdConflict
    );
    // `profile_id` trong lệnh không thay được danh tính đã xác thực.
    assert_eq!(
        refused(try_start(&host, "other", WIN, "t")),
        ErrorCode::Forbidden
    );
    let second = start(&host, WIN, "t");
    assert_ne!(second.attempt_id, first.attempt_id);
    let all = host.attempts(&me()).unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(host.attempts(&id("other")).unwrap(), []);
    drop(host);
    assert_eq!((file.count("attempts"), file.count("matches")), (2, 2));
    // Gửi lại sau khi mở lại tệp cũng vậy.
    let host = file.open();
    assert_eq!(start(&host, WIN, "s").attempt_id, first.attempt_id);
}

#[test]
fn commands_are_checked_in_order_and_answered_once() {
    let host = memory();
    let fresh = start(&host, WIN, "s");
    let idea = json!({ "op": "hint", "level": "idea" });
    let hinted = ok(&host, &fresh, "h", idea.clone());
    assert_eq!(
        (hinted.highest_hint, hinted.attempt_rev),
        (HintLevel::Idea, 1)
    );

    // Lệnh trùng nhận biên nhận cũ dù rev đã khác, và không ghi thêm lần nào.
    let again = act_as(&host, "me", &fresh, "h", idea.clone()).unwrap();
    assert_eq!(again.receipt.applied_rev, Some(1));
    assert_eq!(again.attempt, hinted);
    let conflict = act_as(&host, "me", &fresh, "h", reveal()).unwrap();
    assert_eq!(conflict.receipt.error, Some(ErrorCode::IdConflict));
    assert!(!conflict.attempt.solution_seen);

    // Cả hai rev đều phải khớp.
    for (attempt_rev, match_rev) in [(0, 0), (1, 1), (2, 0)] {
        let mut old = hinted.clone();
        old.attempt_rev = attempt_rev;
        old.state.rev = match_rev;
        let request = format!("stale-{attempt_rev}-{match_rev}");
        let reply = act_as(&host, "me", &old, &request, reveal()).unwrap();
        assert_eq!(reply.receipt.error, Some(ErrorCode::StaleRev));
        assert_eq!(reply.attempt, hinted);
    }

    // Người khác không đọc và không ra lệnh được, kể cả ghế máy.
    for who in ["other", ENGINE_ID] {
        let attempt_id = &hinted.attempt_id;
        assert_eq!(
            refused(act_as(&host, who, &hinted, "x", reveal())),
            ErrorCode::Forbidden
        );
        assert_eq!(
            refused(host.attempt(&id(who), attempt_id)),
            ErrorCode::Forbidden
        );
        assert_eq!(
            refused(host.study(&id(who), attempt_id)),
            ErrorCode::Forbidden
        );
        assert_eq!(
            refused(host.assess(&id(who), attempt_id)),
            ErrorCode::Forbidden
        );
        assert_eq!(
            refused(host.attempt_report(&id(who), attempt_id)),
            ErrorCode::Forbidden
        );
    }
    assert!(matches!(
        host.attempt(&me(), &id("none")),
        Err(HostError::UnknownAttempt)
    ));
}

#[test]
fn hints_are_recorded_before_they_are_searched() {
    let host = memory();
    let fresh = start(&host, WIN, "s");
    let attempt_id = &fresh.attempt_id;
    // Không có đường vòng nào lấy gợi ý mà không bị ghi lại.
    assert_eq!(
        refused(host.attempt_hint(&me(), attempt_id)),
        ErrorCode::Forbidden
    );
    let level = dt_engine::Level::Easy;
    assert_eq!(
        refused(host.hint(&me(), &fresh.state.match_id, level)),
        ErrorCode::Forbidden
    );

    let hint = |level: &str| json!({ "op": "hint", "level": level });
    let moved = ok(&host, &fresh, "m", hint("move"));
    assert_eq!(moved.highest_hint, HintLevel::Move);
    assert!(!moved.independent());
    // Xin mức thấp hơn không hạ mức đã dùng và không tăng rev.
    assert_eq!(ok(&host, &moved, "i", hint("idea")), moved);

    let job = host.attempt_hint(&me(), attempt_id).unwrap();
    let mut asked = moved.state.clone();
    let request = json!(job.request);
    assert_eq!(request["state"], json!(asked));
    // Gợi ý không ghi vào ván được, và bị hủy khi ván đổi.
    let next = play_all(&host, moved, "f8f9");
    assert!(job.cancel.is_cancelled());
    asked = next.state.clone();
    assert_eq!(asked.turn, Side::Black);
    assert_eq!(error(&host, &next, "b", hint("move")), ErrorCode::WrongTurn);
    assert_eq!(
        refused(host.attempt_hint(&me(), attempt_id)),
        ErrorCode::WrongTurn
    );

    // Trợ giúp đã dùng còn trong báo cáo.
    let done = play_all(&host, next, "e9f9 i7f7 e8f7 i6h8 f9f8 i9h7");
    let grade = assess_now(&host, &done).attempt_assessment.unwrap();
    assert_eq!(grade.status, GoalStatus::SolvedVerified);
    assert!(!grade.independent_eligible);
    assert_eq!(grade.points, Some(120));
}

/// Ván đã nộp, đã hủy hoặc đang học thì không ai làm nó chạy tiếp hay kết thúc được.
#[test]
fn a_closed_attempt_freezes_its_game() {
    for (op, phase, mode) in [
        ("submit", AttemptPhase::Submitted, AttemptMode::SelfSolve),
        ("cancel", AttemptPhase::Cancelled, AttemptMode::SelfSolve),
        ("reveal_solution", AttemptPhase::Active, AttemptMode::Study),
    ] {
        let host = memory();
        let half = play_all(&host, start(&host, WIN, "s"), "f8f9");
        // Máy đang nghĩ dở: việc tìm phải bị hủy và kết quả của nó không vào ván.
        let job = host.engine_turn(&me(), &half.state.match_id).unwrap();
        let closed = ok(&host, &half, "close", json!({ "op": op }));
        assert!(job.cancel.is_cancelled(), "{op}");
        assert_eq!((closed.phase, closed.mode), (phase, mode));
        assert_eq!(closed.state.status, Status::Paused);
        assert_eq!(closed.state.history.len(), 1);
        for (n, command) in ["resume", "resign"].into_iter().enumerate() {
            let command = game_command(&closed, &format!("g{n}"), command, None);
            let receipt = host.submit(&me(), command).unwrap();
            assert_eq!(receipt.error, Some(ErrorCode::Forbidden), "{op}");
        }
        assert_eq!(
            refused(host.engine_turn(&me(), &half.state.match_id)),
            ErrorCode::Paused
        );
        // Lệnh đi đã nhận trước đó vẫn trả lời như cũ.
        let old = Command {
            expected_rev: 0,
            ..game_command(&closed, "move-0", "move", Some("f8f9"))
        };
        assert_eq!(host.submit(&me(), old).unwrap().applied_rev, Some(1));
        assert_eq!(host.attempt(&me(), &closed.attempt_id).unwrap(), closed);
        let hint = json!({ "op": "hint", "level": "idea" });
        assert_eq!(error(&host, &closed, "h", hint), ErrorCode::Forbidden);
    }
}

#[test]
fn the_solution_stays_hidden_until_it_is_asked_for() {
    let host = memory();
    let fresh = start(&host, WIN, "s");
    let attempt_id = &fresh.attempt_id;
    assert_eq!(refused(host.study(&me(), attempt_id)), ErrorCode::Forbidden);

    // Mọi thứ giao diện và engine nhận được trước khi xem đều không có dấu vết lời giải.
    let hint = json!({ "op": "hint", "level": "move" });
    let hinted = ok(&host, &fresh, "h", hint);
    let job = host.attempt_hint(&me(), attempt_id).unwrap();
    let submitted = ok(&host, &hinted, "submit", json!({ "op": "submit" }));
    let waiting = host.assess(&me(), attempt_id).unwrap();
    let public = json!([
        host.puzzles().unwrap(),
        hinted,
        submitted,
        job.request,
        waiting.job,
        host.history(&fresh.state.match_id).unwrap(),
        host.attempts(&me()).unwrap(),
    ])
    .to_string();

    let study = ok(&host, &submitted, "r", reveal());
    assert!(waiting.cancel.is_cancelled());
    assert_eq!(
        (study.mode, study.solution_seen),
        (AttemptMode::Study, true)
    );
    let answer = host.study(&me(), attempt_id).unwrap().view;
    answer.validate_for(&study).unwrap();
    let book: Vec<String> = answer.lines[0].moves.iter().map(|&m| m.into()).collect();
    assert_eq!(book.join(" "), BOOK);
    assert!(!public.contains(answer.solution_sha256.as_str()));
    assert!(!public.contains(answer.solution_version.as_str()));
    // So cả từ: mã ngẫu nhiên viết bằng hệ 16 có thể tình cờ chứa "f9f8".
    let words: Vec<&str> = public.split(|c: char| !c.is_alphanumeric()).collect();
    for mv in &book[2..] {
        // Hai nước đầu có thể nằm trong danh sách nước hợp lệ của thế gốc.
        let legal = json!(fresh.state.legal).to_string();
        assert!(legal.contains(mv) || !words.contains(&mv.as_str()), "{mv}");
    }

    // Đã học thì không chấm được nữa, và kết quả của việc đang dở bị bỏ.
    assert_eq!(
        refused(host.assess(&me(), attempt_id)),
        ErrorCode::Forbidden
    );
    let late = host.finish_assessment(&waiting.job.analysis_id, None);
    assert_eq!(late.unwrap(), None);
    // Xem lại lần nữa không đổi gì.
    assert_eq!(ok(&host, &study, "r2", reveal()), study);
}

/// Dấu đã xem theo người và thế: qua giải lại, bắt đầu lại, mở lại tệp, và cả lượt đang dở khác.
#[test]
fn having_seen_the_solution_is_never_forgotten() {
    let file = File::new("seen");
    let host = file.open();
    let before = play_all(&host, start(&host, WIN, "done"), BOOK);
    let other = start(&host, WIN, "open");
    let reader = start(&host, WIN, "reader");
    let study = ok(&host, &reader, "r", reveal());

    // Lượt đang dở bị đánh dấu, nên không giải tiếp bằng trí nhớ rồi tính là độc lập được.
    let marked = host.attempt(&me(), &other.attempt_id).unwrap();
    assert!(marked.solution_seen && marked.updates(&other));
    assert_eq!(marked.attempt_rev, other.attempt_rev + 1);
    // Lượt đã xong trước khi xem thì giữ nguyên.
    let kept = host.attempt(&me(), &before.attempt_id).unwrap();
    assert_eq!(kept, before);

    let again = ok(&host, &study, "again", json!({ "op": "retry" }));
    assert_ne!(again.attempt_id, study.attempt_id);
    assert_eq!((again.attempt_rev, again.phase), (0, AttemptPhase::Active));
    assert!(again.solution_seen && !again.independent());
    // Lượt cũ còn đó và đã đóng.
    let old = host.attempt(&me(), &study.attempt_id).unwrap();
    assert_eq!(
        (old.phase, old.mode),
        (AttemptPhase::Cancelled, AttemptMode::Study)
    );
    // Gửi lại lệnh giải lại không tạo thêm lượt nào.
    let twice = act_as(&host, "me", &study, "again", json!({ "op": "retry" })).unwrap();
    assert_eq!(twice.attempt.attempt_id, again.attempt_id);
    // Thế khác không bị ảnh hưởng.
    assert!(!start(&host, DRAW, "draw").solution_seen);
    drop(host);

    let host = file.open();
    let later = start(&host, WIN, "later");
    assert!(later.solution_seen);
    let done = play_all(&host, later, BOOK);
    let grade = assess_now(&host, &done).attempt_assessment.unwrap();
    assert_eq!(grade.status, GoalStatus::SolvedVerified);
    assert!(!grade.independent_eligible);
    assert_eq!(grade.points, None);
    let profile = host.profile(&me()).unwrap();
    assert_eq!(
        (profile.challenge_points, profile.independent_puzzles),
        (0, 0)
    );
    assert!(!profile.recommendations.contains(&done.puzzle));
}

#[test]
fn retry_starts_over_and_closes_the_old_attempt() {
    let host = memory();
    let half = play_all(&host, start(&host, DRAW, "s"), "e2g4");
    let new = ok(&host, &half, "again", json!({ "op": "retry" }));
    assert_eq!(new.puzzle, half.puzzle);
    assert_eq!((new.state.ply, new.state.rev), (0, 0));
    assert_eq!(new.highest_hint, HintLevel::None);
    let old = host.attempt(&me(), &half.attempt_id).unwrap();
    assert_eq!(old.phase, AttemptPhase::Cancelled);
    assert_eq!(old.state.status, Status::Paused);
    assert_eq!(old.state.history, half.state.history);
    // Giải lại từ lượt đã đóng thì lượt đó không đổi nữa.
    let third = ok(&host, &old, "more", json!({ "op": "retry" }));
    assert_ne!(third.attempt_id, new.attempt_id);
    assert_eq!(host.attempt(&me(), &half.attempt_id).unwrap(), old);
}

#[test]
fn resigning_ends_the_attempt_without_solving_it() {
    let host = memory();
    let fresh = start(&host, WIN, "s");
    let resign = game_command(&fresh, "q", "resign", None);
    assert!(host.submit(&me(), resign).unwrap().ok);
    let done = host.attempt(&me(), &fresh.attempt_id).unwrap();
    assert!(done.updates(&fresh));
    assert_eq!(done.phase, AttemptPhase::Finished);
    let grade = assess_now(&host, &done).attempt_assessment.unwrap();
    assert_eq!(grade.status, GoalStatus::NotSolved);
}

#[test]
fn only_the_latest_assessment_counts() {
    let host = memory();
    let fresh = start(&host, WIN, "s");
    assert_eq!(
        refused(host.assess(&me(), &fresh.attempt_id)),
        ErrorCode::Forbidden
    );
    let done = play_all(&host, fresh, BOOK);
    let first = host.assess(&me(), &done.attempt_id).unwrap();
    let second = host.assess(&me(), &done.attempt_id).unwrap();
    assert!(first.cancel.is_cancelled() && !second.cancel.is_cancelled());
    assert_eq!(assess(&first.job, &first.cancel).unwrap(), None);
    let late = host.finish_assessment(&first.job.analysis_id, None);
    assert_eq!(late.unwrap(), None);

    // Hủy thì có báo cáo hủy nhưng không lưu, và việc đó không dùng lại được.
    let analysis_id = &second.job.analysis_id;
    let cancelled = host.finish_assessment(analysis_id, None).unwrap().unwrap();
    assert_eq!(cancelled.status, ReportState::Cancelled);
    assert_eq!(host.finish_assessment(analysis_id, None).unwrap(), None);
    let saved = |host: &Host| host.attempt_report(&me(), &done.attempt_id).unwrap();
    assert_eq!(saved(&host), None);
    let report = assess_now(&host, &done);
    assert_eq!(saved(&host), Some(report));
}

/// Mất điện: không có gì được dọn dẹp. Chép tệp cùng WAL trong lúc Host còn mở.
#[test]
fn a_crash_keeps_whole_steps_only() {
    let file = File::new("crash");
    let host = file.open();
    let half = play_all(&host, start(&host, WIN, "s"), "f8f9 e9f9");
    let hint = json!({ "op": "hint", "level": "move" });
    let hinted = ok(&host, &half, "h", hint);
    let reader = start(&host, WIN, "reader");
    let study = ok(&host, &reader, "r", reveal());
    let marked = host.attempt(&me(), &hinted.attempt_id).unwrap();

    let copy = File::new("crash-copy");
    for name in ["games.sqlite", "games.sqlite-wal"] {
        fs::write(copy.0.join(name), fs::read(file.0.join(name)).unwrap()).unwrap();
    }
    drop(host);
    let host = copy.open();
    assert_eq!(host.attempt(&me(), &study.attempt_id).unwrap(), study);
    assert!(host.study(&me(), &study.attempt_id).is_ok());
    let after = host.attempt(&me(), &hinted.attempt_id).unwrap();
    assert!(after.updates(&marked) && after.solution_seen);
    assert_eq!(after.attempt_rev, marked.attempt_rev);
    assert_eq!(after.highest_hint, HintLevel::Move);
    assert_eq!(after.state.status, Status::Paused);
    let again = act_as(
        &host,
        "me",
        &half,
        "h",
        json!({ "op": "hint", "level": "move" }),
    )
    .unwrap();
    assert_eq!(again.receipt.applied_rev, Some(1));
}

/// Lượt giải của bản kho không còn đi kèm vẫn mở được, chỉ không học, chấm hay giải lại được.
#[test]
fn an_attempt_outlives_its_catalog() {
    let file = File::new("old-catalog");
    let host = file.open();
    let done = play_all(&host, start(&host, WIN, "s"), BOOK);
    drop(host);
    let host = Host::open(file.path()).unwrap();
    assert_eq!(host.attempt(&me(), &done.attempt_id).unwrap(), done);
    assert!(matches!(
        host.assess(&me(), &done.attempt_id),
        Err(HostError::UnknownPuzzle)
    ));
    let retry = act_as(&host, "me", &done, "again", json!({ "op": "retry" }));
    assert!(matches!(retry, Err(HostError::UnknownPuzzle)));
    // Lần từ chối đó không ghi gì, nên gửi lại sau khi có kho thì được.
    let host = with_puzzles(host);
    ok(&host, &done, "again", json!({ "op": "retry" }));
}

/// Engine thật cầm quân Đen, theo đúng vòng mà giao diện sẽ chạy.
#[test]
fn the_real_engine_answers_in_an_attempt() {
    let host = memory();
    let engine = Engine::start(1 << 20).unwrap();
    let mut seen = start(&host, WIN, "s");
    for mv in ["f8f9", "i7f7"] {
        assert_eq!(play(&host, &seen, mv).error, None);
        let job = host.engine_turn(&me(), &seen.state.match_id).unwrap();
        let (events, inbox) = std::sync::mpsc::channel();
        engine
            .search(job, move |event| drop(events.send(event)))
            .unwrap();
        let best = thread::spawn(move || inbox.iter().last().unwrap());
        let receipt = host.submit_best(best.join().unwrap()).unwrap();
        assert!(receipt.unwrap().ok);
        seen = host.attempt(&me(), &seen.attempt_id).unwrap();
    }
    assert_eq!(seen.state.ply, 4);
    assert_eq!(seen.phase, AttemptPhase::Active);
}
