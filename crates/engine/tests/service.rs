//! Đường đi của desktop: yêu cầu theo giao ước vào, sự kiện theo giao ước ra.

use std::{
    sync::mpsc::{self, Receiver},
    time::Duration,
};

use dt_engine::{CancelToken, Engine, EngineJob, JobError, MODEL, Model};
use dt_protocol::{EngineEvent, EngineRequest, Id, Snapshot, from_slice};
use dt_rules::{Pace, Ruleset, Terms};

const TABLE: usize = 1 << 20;

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn states() -> Vec<Snapshot> {
    from_slice(include_bytes!("../../../contracts/states.json")).unwrap()
}

fn job(name: &str, state: Snapshot, time_ms: u64, nodes: u64) -> EngineJob {
    let limits = serde_json::json!({ "time_ms": time_ms, "nodes": nodes, "threads": 1 });
    EngineJob {
        model: Model::default(),
        request: EngineRequest::Search {
            search_id: id(name),
            match_id: state.match_id.clone(),
            rev: state.rev,
            state: Box::new(state),
            limits: serde_json::from_value(limits).unwrap(),
            model: id(MODEL),
        },
        terms: Terms::new(Ruleset::CasualV1, Pace::Standard),
        cancel: CancelToken::default(),
    }
}

fn run(engine: &Engine, job: EngineJob) -> Receiver<EngineEvent> {
    let (events, inbox) = mpsc::channel();
    engine
        .search(job, move |event| {
            let _ = events.send(event);
        })
        .unwrap();
    inbox
}

fn cancelled(name: &str) -> EngineEvent {
    EngineEvent::Cancelled {
        search_id: id(name),
    }
}

#[test]
fn answers_the_contract_with_info_then_one_best() {
    let engine = Engine::start(TABLE).unwrap();
    for state in states().into_iter().filter(|s| !s.legal.is_empty()) {
        let job = job("s1", state.clone(), 60_000, 5_000);
        let request = job.request.clone();
        let events: Vec<_> = run(&engine, job).iter().collect();
        let (last, infos) = events.split_last().unwrap();
        assert!(!infos.is_empty());
        for info in infos {
            assert!(matches!(info, EngineEvent::Info { .. }));
            assert!(info.matches_active_search(&state, Some(&request)));
            assert_eq!(info.candidate_for(&state, Some(&request)), None);
        }
        let mv = last.candidate_for(&state, Some(&request)).unwrap();
        assert!(state.legal.contains(&mv));
        // Đi qua JSON rồi đọc lại vẫn nguyên vẹn.
        let json = serde_json::to_vec(last).unwrap();
        assert_eq!(&from_slice::<EngineEvent>(&json).unwrap(), last);
    }
}

#[test]
fn a_new_search_replaces_the_old_and_cancel_is_repeatable() {
    let engine = Engine::start(TABLE).unwrap();
    let state = states().remove(0);
    let first = run(&engine, job("s1", state.clone(), 60_000, u64::MAX));
    // Đợi tìm thật sự chạy.
    assert!(matches!(first.recv().unwrap(), EngineEvent::Info { .. }));
    let second = run(&engine, job("s2", state.clone(), 60_000, u64::MAX));
    assert_eq!(first.iter().last(), Some(cancelled("s1")));
    // Mã cũ không được hủy nhầm lần tìm mới.
    engine.cancel(&id("s1"));
    assert!(matches!(second.recv().unwrap(), EngineEvent::Info { .. }));
    engine.cancel(&id("s2"));
    engine.cancel(&id("s2"));
    assert_eq!(second.iter().last(), Some(cancelled("s2")));

    // Token của Host dừng được lần tìm mà không qua Engine.
    let third = job("s3", state.clone(), 60_000, u64::MAX);
    let token = third.cancel.clone();
    let third = run(&engine, third);
    token.cancel();
    assert_eq!(third.iter().last(), Some(cancelled("s3")));

    let last = run(&engine, job("s4", state, 60_000, u64::MAX));
    drop(engine);
    assert_eq!(last.iter().last(), Some(cancelled("s4")));
}

#[test]
fn a_panic_in_the_receiver_does_not_kill_the_engine() {
    let engine = Engine::start(TABLE).unwrap();
    let state = states().remove(0);
    let (events, inbox) = mpsc::channel();
    let mut fail = true;
    engine
        .search(job("s1", state.clone(), 60_000, 1_000), move |event| {
            if std::mem::take(&mut fail) {
                panic!("lỗi cố ý của test");
            }
            events.send(event).unwrap();
        })
        .unwrap();
    let wait = Duration::from_secs(30);
    assert_eq!(inbox.recv_timeout(wait), Ok(cancelled("s1")));
    let next = run(&engine, job("s2", state, 60_000, 1_000));
    assert!(matches!(next.iter().last(), Some(EngineEvent::Best { .. })));
}

#[test]
fn refuses_requests_it_cannot_answer_correctly() {
    let engine = Engine::start(TABLE).unwrap();
    let state = states().remove(1);
    let good = || job("s1", state.clone(), 100, 100);
    let refuse = |job| {
        engine
            .search(job, |_| panic!("không được chạy"))
            .unwrap_err()
    };

    let mut newer = good();
    newer.terms.edition = Terms::EDITION + 1;
    assert!(matches!(refuse(newer), JobError::UnsupportedRules(_)));
    let mut other = good();
    other.terms.ruleset = Ruleset::Wxf2018;
    assert!(matches!(refuse(other), JobError::BadRequest(_)));

    type Edit = fn(&mut EngineRequest);
    let edits: [Edit; 3] = [
        |r| {
            let EngineRequest::Search { rev, .. } = r else {
                return;
            };
            *rev += 1;
        },
        |r| {
            let EngineRequest::Search { state, .. } = r else {
                return;
            };
            state.board = states().remove(0).board;
        },
        |r| {
            *r = EngineRequest::Cancel {
                search_id: id("s1"),
            }
        },
    ];
    for edit in edits {
        let mut job = good();
        edit(&mut job.request);
        assert!(matches!(refuse(job), JobError::BadRequest(_)));
    }
    let mut unknown = good();
    if let EngineRequest::Search { model, .. } = &mut unknown.request {
        *model = id("nnue-1");
    }
    assert!(matches!(refuse(unknown), JobError::UnknownModel(_)));
}

#[test]
fn several_threads_answer_like_one_and_stop_on_time() {
    let engine = Engine::start(TABLE).unwrap();
    for (n, state) in states()
        .into_iter()
        .filter(|s| !s.legal.is_empty())
        .enumerate()
    {
        let mut job = job(&format!("s{n}"), state.clone(), 60_000, 20_000);
        let EngineRequest::Search { limits, .. } = &mut job.request else {
            unreachable!()
        };
        limits.threads = 3.try_into().unwrap();
        let request = job.request.clone();
        let last = run(&engine, job).iter().last().unwrap();
        let mv = last.candidate_for(&state, Some(&request)).unwrap();
        assert!(state.legal.contains(&mv));
    }
    let state = states().remove(0);
    let mut job = job("lau", state, 600_000, u64::MAX);
    let EngineRequest::Search { limits, .. } = &mut job.request else {
        unreachable!()
    };
    limits.threads = 3.try_into().unwrap();
    let cancel = job.cancel.clone();
    let events = run(&engine, job);
    events.recv().unwrap();
    cancel.cancel();
    assert_eq!(events.iter().last().unwrap(), cancelled("lau"));
}
