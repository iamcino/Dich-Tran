//! Phân tích ván thường qua Host: quyền xem, gắn đúng ván, đúng người, và không cộng lặp.

use std::fs;

use dt_engine::{review, CancelToken, Level, Review};
use dt_host::{EngineSeat, Host, HostError, Setup, ENGINE_ID};
use dt_protocol::{
    analysis::{AnalysisSource, ReportState},
    Command, EngineEvent, ErrorCode, Id, Score, Side,
};
use serde_json::{json, Value};

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn setup(red: &str, black: &str) -> Setup {
    let setup = json!({ "red": red, "black": black, "ruleset": "casual-v1" });
    serde_json::from_value(setup).unwrap()
}

fn send(host: &Host, who: &str, match_id: &str, mut command: Value) {
    let rev = host.state(&id(match_id)).unwrap().snapshot.rev;
    command["v"] = json!(1);
    command["match_id"] = json!(match_id);
    command["expected_rev"] = json!(rev);
    command["request_id"] = json!(format!("r{rev}"));
    let command: Command = serde_json::from_value(command).unwrap();
    assert!(host.submit(&id(who), command).unwrap().ok);
}

/// Ván `red` gặp `black`: bốn nước rồi Đỏ xin thua.
fn finished(host: &Host, match_id: &str, red: &str, black: &str) {
    host.create(&id(match_id), setup(red, black)).unwrap();
    for (who, mv) in [
        (red, "h2e2"),
        (black, "h9g7"),
        (red, "h0g2"),
        (black, "i9h9"),
    ] {
        send(host, who, match_id, json!({ "op": "move", "move": mv }));
    }
    send(host, red, match_id, json!({ "op": "resign" }));
}

fn run(waiting: &dt_host::Assessment) -> Review {
    review(&waiting.job, &waiting.cancel, |_, _| {}).unwrap()
}

fn refused<T: std::fmt::Debug>(result: Result<T, HostError>) -> ErrorCode {
    match result {
        Err(HostError::Refused(why)) => why,
        other => panic!("phải bị từ chối: {other:?}"),
    }
}

#[test]
fn a_reviewed_game_counts_once_and_survives_reopening() {
    let dir = std::env::temp_dir().join(format!("dt-review-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("games.sqlite");
    let host = Host::open(&path).unwrap();
    let (me, game) = (id("me"), id("van"));
    finished(&host, "van", "me", "ban");
    let before = host.state(&game).unwrap();

    let waiting = host.review_game(&me, &game, Side::Red).unwrap();
    let AnalysisSource::Game { profile_id, .. } = &waiting.job.source else {
        panic!("phải là ván thường");
    };
    assert_eq!(profile_id.as_ref(), Some(&me));
    let first = run(&waiting);
    let report = host.finish_review(first.clone()).unwrap().unwrap();
    assert_eq!(report.status, ReportState::Complete);
    assert_eq!(report.moves.len(), 2);
    let once = host.profile(&me).unwrap();
    assert_eq!((once.games_assessed, once.scored_moves), (1, 2));
    assert_eq!(once.quality, report.game_quality);
    assert_eq!(once.estimate, None);

    // Chấm lại thì thay báo cáo cũ, không thành ván thứ hai. Dùng lại kết quả đầu, vì máy chậm
    // chạm giới hạn giờ ở độ sâu khác nhau mỗi lần.
    let again = host.review_game(&me, &game, Side::Red).unwrap();
    let mut second = first;
    second.report.job = again.job;
    let report = host.finish_review(second).unwrap().unwrap();
    assert_eq!(host.profile(&me).unwrap(), once);
    // Bên kia thuộc hồ sơ của người bên kia.
    let other = host.review_game(&me, &game, Side::Black).unwrap();
    host.finish_review(run(&other)).unwrap().unwrap();
    assert_eq!(host.profile(&me).unwrap(), once);
    assert_eq!(host.profile(&id("ban")).unwrap().games_assessed, 1);
    // Phân tích không đổi gì trong ván.
    assert_eq!(host.state(&game).unwrap(), before);
    drop(host);

    let host = Host::open(&path).unwrap();
    assert_eq!(host.profile(&me).unwrap(), once);
    let saved = host.game_report(&me, &game, Side::Red).unwrap();
    assert_eq!(saved, Some(report));
    drop(host);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn only_players_review_and_only_finished_games() {
    let host = Host::open(":memory:").unwrap();
    let game = id("van");
    host.create(&game, setup("me", "ban")).unwrap();
    let ask = |who: &str| host.review_game(&id(who), &game, Side::Red);
    assert_eq!(refused(ask("me")), ErrorCode::Forbidden);
    send(&host, "me", "van", json!({ "op": "resign" }));
    assert_eq!(refused(ask("nguoi-la")), ErrorCode::Forbidden);
    assert_eq!(refused(ask(ENGINE_ID)), ErrorCode::Forbidden);
    let peek = host.game_report(&id("nguoi-la"), &game, Side::Red);
    assert_eq!(refused(peek), ErrorCode::Forbidden);

    // Chưa đi nước nào thì báo cáo trống, và ván đó không tính vào hồ sơ.
    let report = host.finish_review(run(&ask("me").unwrap())).unwrap();
    assert_eq!(report.unwrap().game_quality, None);
    assert_eq!(host.profile(&id("me")).unwrap().games_assessed, 0);
}

/// Hai người chung một danh tính thì không biết nước nào của ai.
#[test]
fn a_shared_seat_feeds_no_profile() {
    let host = Host::open(":memory:").unwrap();
    finished(&host, "van", "me", "me");
    let waiting = host.review_game(&id("me"), &id("van"), Side::Red).unwrap();
    let report = host.finish_review(run(&waiting)).unwrap().unwrap();
    assert_eq!(report.assessed_moves, 2);
    assert_eq!(host.profile(&id("me")).unwrap().games_assessed, 0);
}

#[test]
fn stale_cancelled_or_altered_reviews_are_dropped() {
    let host = Host::open(":memory:").unwrap();
    finished(&host, "van", "me", "ban");
    let (me, game) = (id("me"), id("van"));
    let ask = || host.review_game(&me, &game, Side::Red).unwrap();
    let first = ask();
    let done = review(&first.job, &CancelToken::default(), |_, _| {}).unwrap();
    let second = ask();
    assert!(first.cancel.is_cancelled());
    assert_eq!(host.finish_review(done.clone()).unwrap(), None);

    let mut altered = done;
    altered.report.job.analysis_id = second.job.analysis_id.clone();
    altered.report.job.limits.nodes = std::num::NonZeroU64::MIN;
    assert_eq!(host.finish_review(altered).unwrap(), None);

    second.cancel.cancel();
    let report = host.finish_review(run(&second)).unwrap().unwrap();
    assert_eq!(report.status, ReportState::Cancelled);
    assert_eq!(host.game_report(&me, &game, Side::Red).unwrap(), None);
    assert_eq!(host.profile(&me).unwrap().scored_moves, 0);
}

/// Ván với máy: nước của máy phân tích được nhưng không vào hồ sơ của ai.
#[test]
fn the_machine_has_no_profile() {
    let host = Host::open(":memory:").unwrap();
    let game = id("van");
    let seat = EngineSeat {
        side: Side::Black,
        level: Level::Easy,
    };
    host.create_vs_engine(&game, setup("me", "me"), seat)
        .unwrap();
    send(&host, "me", "van", json!({ "op": "move", "move": "h2e2" }));
    let job = host.engine_turn(&id("me"), &game).unwrap();
    let request = serde_json::to_value(&job.request).unwrap();
    let mv: dt_protocol::Move = serde_json::from_value(json!("h9g7")).unwrap();
    let best = EngineEvent::Best {
        search_id: serde_json::from_value(request["search_id"].clone()).unwrap(),
        match_id: game.clone(),
        rev: 1,
        mv: Some(mv),
        reason: None,
        score: Score::Cp(0),
        depth: 1,
        nodes: 1,
        elapsed_ms: 1,
        pv: vec![mv],
        model: serde_json::from_value(request["model"].clone()).unwrap(),
    };
    assert!(host.submit_best(best).unwrap().unwrap().ok);
    send(&host, "me", "van", json!({ "op": "resign" }));
    for (side, games) in [(Side::Black, 0), (Side::Red, 1)] {
        let waiting = host.review_game(&id("me"), &game, side).unwrap();
        host.finish_review(run(&waiting)).unwrap().unwrap();
        assert_eq!(host.profile(&id("me")).unwrap().games_assessed, games);
    }
    assert_eq!(host.profile(&id(ENGINE_ID)).unwrap().games_assessed, 0);
}
