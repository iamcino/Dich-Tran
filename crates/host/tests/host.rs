use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Child, Command as Process, Stdio},
    sync::atomic::{AtomicU32, Ordering},
    thread,
    time::Duration,
};

use dt_host::{Change, Host, HostError, Setup, TimeControl};
use dt_protocol::{
    Command, DrawOffer, ErrorCode, Id, Receipt, Ruleset, Side, Status, Winner, WireCommand,
};
use dt_storage::Store;
use serde_json::{from_value, json, Value};

const OPENING: [&str; 4] = ["h2e2", "h7e7", "b0c2", "b9c7"];

/// Thư mục riêng cho mỗi test, tự xóa khi xong.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("dt-host-{}-{n}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn db(&self) -> PathBuf {
        self.0.join("games.sqlite")
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn setup(control: Option<TimeControl>) -> Setup {
    Setup {
        red: id("r"),
        black: id("b"),
        ruleset: Ruleset::CasualV1,
        control,
        allow_undo: false,
        initial_board: None,
        initial_turn: None,
    }
}

fn command(op: &str, rev: u64, request: &str, mv: Option<&str>) -> Command {
    let mut value = json!({
        "v": 1, "op": op, "match_id": "DT01", "expected_rev": rev, "request_id": request
    });
    if let Some(mv) = mv {
        value["move"] = json!(mv);
    }
    from_value(value).unwrap()
}

/// Đi nước khai cuộc thứ `ply` bằng đúng người và đúng rev.
fn play(host: &Host, ply: usize) -> Result<Receipt, HostError> {
    let who = if ply.is_multiple_of(2) { "r" } else { "b" };
    let request = format!("m{ply}");
    host.submit(
        &id(who),
        command("move", ply as u64, &request, Some(OPENING[ply])),
    )
}

fn error(receipt: Receipt) -> Option<ErrorCode> {
    receipt.validate().unwrap();
    receipt.error
}

#[test]
fn rejects_in_contract_order_and_leaves_the_game_alone() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let (r, b) = (id("r"), id("b"));
    let before = host.create(&id("DT01"), setup(None)).unwrap();
    let send = |who: &Id, cmd| error(host.submit(who, cmd).unwrap());

    let mv = |rev, request, mv| command("move", rev, request, Some(mv));
    for (who, cmd, want) in [
        (&id("guest"), mv(9, "x", "h2e2"), ErrorCode::Forbidden),
        (&r, command("undo", 0, "x", None), ErrorCode::Forbidden),
        (&b, mv(9, "x", "h2e2"), ErrorCode::StaleRev),
        (&b, mv(0, "x", "h7e7"), ErrorCode::WrongTurn),
        (&r, mv(0, "x", "a0a9"), ErrorCode::IllegalMove),
    ] {
        let mut cmd = cmd;
        cmd.request_id = id(&format!("{want:?}{}", cmd.expected_rev));
        assert_eq!(send(who, cmd), Some(want));
    }
    assert_eq!(host.state(&id("DT01")).unwrap(), before);
    assert!(host.history(&id("DT01")).unwrap().is_empty());

    assert_eq!(send(&r, command("pause", 0, "p", None)), None);
    assert_eq!(send(&r, mv(1, "x", "h2e2")), Some(ErrorCode::Paused));
    assert_eq!(send(&r, command("resign", 1, "q", None)), None);
    assert_eq!(send(&r, mv(2, "y", "h2e2")), Some(ErrorCode::Finished));
    assert_eq!(
        host.state(&id("DT01")).unwrap().snapshot.winner,
        Some(Winner::Black)
    );

    assert!(matches!(
        host.state(&id("none")),
        Err(HostError::UnknownMatch)
    ));
    assert!(matches!(
        host.create(&id("DT01"), setup(None)),
        Err(HostError::Storage(dt_storage::Error::MatchExists))
    ));
}

#[test]
fn a_repeated_request_is_answered_from_its_receipt() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    let first = play(&host, 0).unwrap();
    assert_eq!(first.applied_rev, Some(1));
    play(&host, 1).unwrap();
    assert_eq!(play(&host, 0).unwrap(), first);
    assert_eq!(host.state(&id("DT01")).unwrap().snapshot.ply, 2);

    let changed = command("move", 0, "m0", Some("h2d2"));
    assert_eq!(
        error(host.submit(&id("r"), changed.clone()).unwrap()),
        Some(ErrorCode::IdConflict)
    );
    // Lệnh bị từ chối cũng giữ biên nhận: gửi lại không thành công muộn, đổi nội dung
    // thì trùng mã.
    let early = command("move", 3, "early", Some("b9c7"));
    let refused = host.submit(&id("b"), early.clone()).unwrap();
    assert_eq!(refused.error, Some(ErrorCode::StaleRev));
    play(&host, 2).unwrap();
    assert_eq!(host.submit(&id("b"), early.clone()).unwrap(), refused);
    let other = command("move", 3, "early", Some("h9g7"));
    let other = host.submit(&id("b"), other).unwrap();
    assert_eq!(other.error, Some(ErrorCode::IdConflict));

    // Mã yêu cầu tính riêng cho từng người.
    assert_eq!(
        error(host.submit(&id("b"), changed).unwrap()),
        Some(ErrorCode::StaleRev)
    );
    drop(host);
    let host = Host::open(dir.db()).unwrap();
    assert_eq!(play(&host, 0).unwrap(), first);
    assert_eq!(host.submit(&id("b"), early).unwrap(), refused);
}

#[test]
fn only_one_of_many_commands_wins_a_rev() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    let moves = [
        "h2e2", "h2d2", "b0c2", "c3c4", "g3g4", "h0g2", "b2e2", "a0a1",
    ];
    let results: Vec<_> = thread::scope(|s| {
        let threads: Vec<_> = moves
            .iter()
            .map(|mv| s.spawn(|| host.submit(&id("r"), command("move", 0, mv, Some(mv)))))
            .collect();
        threads
            .into_iter()
            .map(|t| error(t.join().unwrap().unwrap()))
            .collect()
    });
    assert_eq!(results.iter().filter(|e| e.is_none()).count(), 1);
    assert!(results.iter().flatten().all(|e| *e == ErrorCode::StaleRev));
    assert_eq!(host.history(&id("DT01")).unwrap().len(), 1);
}

#[test]
fn a_running_game_reopens_paused_and_can_go_on() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(Some(TimeControl::BLITZ)))
        .unwrap();
    for ply in 0..3 {
        play(&host, ply).unwrap();
    }
    assert!(matches!(
        Host::open(dir.db()),
        Err(HostError::Storage(dt_storage::Error::InUse))
    ));
    drop(host);

    let host = Host::open(dir.db()).unwrap();
    let state = host.state(&id("DT01")).unwrap();
    assert_eq!(
        (
            state.snapshot.status,
            state.snapshot.rev,
            state.snapshot.ply
        ),
        (Status::Paused, 4, 3)
    );
    let log = host.history(&id("DT01")).unwrap();
    assert_eq!((log[3].change, log[3].by.clone()), (Change::Pause, None));
    assert_eq!(state.clock, log[3].clock);

    let resume = command("resume", 4, "go", None);
    assert_eq!(error(host.submit(&id("b"), resume).unwrap()), None);
    let next = command("move", 5, "m3", Some(OPENING[3]));
    assert_eq!(error(host.submit(&id("b"), next).unwrap()), None);
    let list = host.list().unwrap();
    assert_eq!((list.len(), list[0].ply), (1, 4));
}

#[test]
fn time_runs_out_without_any_command() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let control: TimeControl = from_value(json!({"base_s": 2, "increment_s": 0})).unwrap();
    host.create(&id("DT01"), setup(Some(control))).unwrap();
    let events = host.subscribe(&id("DT01"), 0).unwrap();
    play(&host, 0).unwrap();
    let wait = || events.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(wait().rev, 1);
    let end = wait();
    assert!(matches!(end.change, Change::Timeout { .. }));
    assert_eq!(end.clock.unwrap().black_ms, 0);

    // Nước đến trễ bị từ chối vì ván đã sang rev khác.
    assert_eq!(error(play(&host, 1).unwrap()), Some(ErrorCode::StaleRev));
    let state = host.state(&id("DT01")).unwrap().snapshot;
    assert_eq!(state.winner, Some(Winner::Red));
    drop(host);
    let host = Host::open(dir.db()).unwrap();
    assert_eq!(host.state(&id("DT01")).unwrap().snapshot, state);
}

/// Bản sao tệp ván lúc Host còn chạy, đúng như những gì còn lại nếu nó tắt đột ngột.
fn crash(dir: &Dir) -> Dir {
    let copy = Dir::new();
    fs::write(copy.db(), fs::read(dir.db()).unwrap()).unwrap();
    let wal = fs::read(dir.0.join("games.sqlite-wal")).unwrap();
    fs::write(copy.0.join("games.sqlite-wal"), wal).unwrap();
    copy
}

#[test]
fn think_time_is_charged_on_a_clean_close_but_not_after_a_crash() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(Some(TimeControl::BLITZ)))
        .unwrap();
    play(&host, 0).unwrap();
    let moved = host.history(&id("DT01")).unwrap()[0].clock.unwrap();
    thread::sleep(Duration::from_millis(60));
    let crashed = crash(&dir);
    drop(host);

    let clock = |dir: &Dir| {
        let host = Host::open(dir.db()).unwrap();
        host.state(&id("DT01")).unwrap().clock.unwrap()
    };
    assert_eq!(clock(&crashed), moved);
    let closed = clock(&dir);
    assert!(closed.black_ms <= moved.black_ms - 60);
    assert_eq!(closed.red_ms, moved.red_ms);
    // Mở rồi đóng nhiều lần khi đang tạm dừng thì giờ và rev không đổi.
    for _ in 0..3 {
        assert_eq!(clock(&dir), closed);
    }
    let host = Host::open(dir.db()).unwrap();
    assert_eq!(host.history(&id("DT01")).unwrap().len(), 2);
}

#[test]
fn constant_queries_do_not_delay_a_timeout() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let control: TimeControl = from_value(json!({"base_s": 1, "increment_s": 0})).unwrap();
    host.create(&id("DT01"), setup(Some(control))).unwrap();
    let start = std::time::Instant::now();
    loop {
        let state = host.state(&id("DT01")).unwrap();
        if state.snapshot.status == Status::Finished {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(20));
    }
    assert!(start.elapsed() >= Duration::from_millis(900));
}

/// Lặp thế phải được đếm qua cả lần tắt đột ngột, và ván đã hòa mở lại vẫn hòa.
#[test]
fn repetition_is_counted_across_a_crash() {
    let mut dir = Dir::new();
    let mut host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    let mut rev = 0;
    let shuffle = ["h2h3", "h7h6", "h3h2", "h6h7"];
    for (ply, mv) in shuffle.iter().cycle().take(8).enumerate() {
        if ply == 5 {
            let copy = crash(&dir);
            drop(host);
            host = Host::open(copy.db()).unwrap();
            dir = copy;
            rev += 1;
            let resume = command("resume", rev, "resume", None);
            assert_eq!(error(host.submit(&id("r"), resume).unwrap()), None);
            rev += 1;
        }
        let who = ["r", "b"][ply % 2];
        let step = command("move", rev, &format!("s{ply}"), Some(mv));
        assert_eq!(error(host.submit(&id(who), step).unwrap()), None);
        rev += 1;
    }
    let state = host.state(&id("DT01")).unwrap();
    assert_eq!(state.snapshot.winner, Some(Winner::Draw));
    assert_eq!(state.snapshot.reason.as_deref(), Some("repetition"));
    let copy = crash(&dir);
    let again = Host::open(copy.db()).unwrap();
    assert_eq!(again.state(&id("DT01")).unwrap(), state);
    drop((again, host));
}

/// Chiếu dai và đuổi dai phải xử đúng theo bộ luật đã chọn lúc tạo ván, kể cả khi
/// Host tắt đột ngột giữa vòng lặp.
#[test]
fn tournament_rules_judge_perpetuals_across_a_crash() {
    // Bên phạm luật là Đỏ. `plies` là số lượt đến khi có kết quả.
    let check = ("a8", -5, "i4", "a8a9 e9e8 a9a8 e8e9", "perpetual_check");
    let chase = ("a3", -4, "c5", "a3a5 c5b3 a5a3 b3c5", "perpetual_chase");
    for (ruleset, (chariot, target, at, cycle, reason), plies) in [
        ("wxf-2018", check, 12),
        ("cxa-2020", check, 8),
        ("wxf-2018", chase, 12),
        ("cxa-2020", chase, 12),
    ] {
        let mut cells = [0i8; 90];
        for (square, piece) in [("e9", -1), ("d0", 1), (chariot, 5), (at, target)] {
            let [file, rank] = square.as_bytes() else {
                unreachable!()
            };
            cells[usize::from((b'9' - rank) * 9 + file - b'a')] = piece;
        }
        let setup: Setup = from_value(json!({
            "red": "r", "black": "b", "ruleset": ruleset,
            "initial_board": cells.to_vec(), "initial_turn": "red"
        }))
        .unwrap();
        let dir = Dir::new();
        let mut host = Host::open(dir.db()).unwrap();
        host.create(&id("DT01"), setup).unwrap();
        let mut copy = None;
        let mut rev = 0;
        for (ply, mv) in cycle.split(' ').cycle().take(plies).enumerate() {
            let state = host.state(&id("DT01")).unwrap().snapshot;
            assert_eq!(state.status, Status::Active, "{ruleset} {reason} {ply}");
            if ply == 5 {
                let crashed = crash(&dir);
                host = Host::open(crashed.db()).unwrap();
                copy = Some(crashed);
                let resume = command("resume", rev + 1, "resume", None);
                assert_eq!(error(host.submit(&id("r"), resume).unwrap()), None);
                rev += 2;
            }
            let who = ["r", "b"][ply % 2];
            let step = command("move", rev, &format!("s{ply}"), Some(mv));
            assert_eq!(error(host.submit(&id(who), step).unwrap()), None);
            rev += 1;
        }
        let state = host.state(&id("DT01")).unwrap();
        assert_eq!(state.snapshot.winner, Some(Winner::Black), "{ruleset}");
        assert_eq!(state.snapshot.reason.as_deref(), Some(reason));
        drop(host);
        let host = Host::open(copy.unwrap().db()).unwrap();
        assert_eq!(host.state(&id("DT01")).unwrap(), state);
    }
}

fn offer(rev: u64, request: &str) -> WireCommand {
    from_value(json!({
        "v": 1, "op": "offer_draw", "match_id": "DT01", "expected_rev": rev, "request_id": request
    }))
    .unwrap()
}

fn answer(rev: u64, request: &str, accept: bool) -> WireCommand {
    from_value(json!({
        "v": 1, "op": "answer_draw", "match_id": "DT01", "expected_rev": rev,
        "request_id": request, "accept": accept
    }))
    .unwrap()
}

/// Chạy đúng các lệnh mẫu của giao ước và so với kết quả mẫu.
#[test]
fn draw_offers_match_the_contract_fixture() {
    let data: Value =
        serde_json::from_str(include_str!("../../../contracts/draw-negotiation.json")).unwrap();
    for (reply, result) in [
        ("accept", "accepted_result"),
        ("decline", "rejected_result"),
    ] {
        let dir = Dir::new();
        let host = Host::open(dir.db()).unwrap();
        host.create(&id("DT01"), setup(Some(TimeControl::BLITZ)))
            .unwrap();
        for ply in 0..4 {
            play(&host, ply).unwrap();
        }
        let send = |who, name: &str| {
            let command = from_value(data[name].clone()).unwrap();
            error(host.submit_wire(&id(who), command).unwrap())
        };
        let before = host.state(&id("DT01")).unwrap();
        assert_eq!(send("r", "offer"), None);
        let pending = host.state(&id("DT01")).unwrap();
        assert_eq!(json!(pending.draw_offer), data["pending"]);
        assert_eq!(pending.snapshot.board, before.snapshot.board);
        assert_eq!(pending.snapshot.legal, before.snapshot.legal);
        // Không ai được cộng giờ, và chỉ bên đang đi mất giờ.
        let (old, new) = (before.clock.unwrap(), pending.clock.unwrap());
        assert!(new.red_ms <= old.red_ms && new.black_ms == old.black_ms);

        assert_eq!(send("b", reply), None);
        let end = host.state(&id("DT01")).unwrap();
        for (key, want) in data[result].as_object().unwrap() {
            assert_eq!(json!(end.snapshot)[key], *want, "{reply} {key}");
        }
        assert_eq!(end.draw_offer, None);
        assert_eq!(end.snapshot.legal.is_empty(), reply == "accept");
        if reply == "accept" {
            thread::sleep(Duration::from_millis(20));
            assert_eq!(host.state(&id("DT01")).unwrap(), end);
        }
        // Gửi lại lệnh cũ thì nhận biên nhận cũ, đổi nội dung thì trùng mã.
        assert_eq!(send("r", "offer"), None);
        let other = answer(4, "draw-offer-01", true);
        assert_eq!(
            error(host.submit_wire(&id("r"), other).unwrap()),
            Some(ErrorCode::IdConflict)
        );
    }
}

#[test]
fn only_the_opponent_can_answer_a_draw_offer() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    let send = |who, command| error(host.submit_wire(&id(who), command).unwrap());
    let forbidden = Some(ErrorCode::Forbidden);
    let pending = || host.state(&id("DT01")).unwrap().draw_offer;

    assert_eq!(send("guest", offer(0, "1")), forbidden);
    assert_eq!(send("b", answer(0, "2", true)), forbidden);
    assert_eq!(send("r", offer(7, "3")), Some(ErrorCode::StaleRev));
    // Ngoài luật Trung Quốc, đề nghị được cả khi chưa đến lượt.
    assert_eq!(send("b", offer(0, "4")), None);
    let offered = Some(DrawOffer {
        offered_by: Side::Black,
        offer_rev: 1,
    });
    assert_eq!(pending(), offered);
    assert_eq!(send("r", offer(1, "5")), forbidden);
    assert_eq!(send("b", offer(1, "6")), forbidden);
    assert_eq!(send("b", answer(1, "7", true)), forbidden);
    assert_eq!(send("guest", answer(1, "8", true)), forbidden);

    // Nước sai không từ chối lời đề nghị, nước đúng của bên nhận thì có.
    let mv = |rev, request, mv| WireCommand::Game(command("move", rev, request, Some(mv)));
    assert_eq!(send("r", mv(1, "9", "a0a9")), Some(ErrorCode::IllegalMove));
    assert_eq!(pending(), offered);
    assert_eq!(send("r", mv(1, "10", "h2e2")), None);
    assert_eq!(pending(), None);

    // Bên đề nghị đi tiếp thì lời đề nghị vẫn chờ.
    assert_eq!(send("b", offer(2, "11")), None);
    assert_eq!(send("b", mv(3, "12", "h9g7")), None);
    assert!(pending().is_some());
    let pause = WireCommand::Game(command("pause", 4, "13", None));
    assert_eq!(send("r", pause), None);
    assert_eq!(send("r", answer(5, "14", true)), Some(ErrorCode::Paused));
    // Hết ván vì lý do khác cũng xóa lời đề nghị.
    let resign = WireCommand::Game(command("resign", 5, "15", None));
    assert_eq!(send("r", resign), None);
    assert_eq!(pending(), None);
    assert_eq!(send("b", offer(6, "16")), Some(ErrorCode::Finished));
}

#[test]
fn a_draw_offer_and_its_answer_survive_a_crash() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(Some(TimeControl::RAPID)))
        .unwrap();
    play(&host, 0).unwrap();
    let asked = host.submit_wire(&id("b"), offer(1, "ask")).unwrap();
    let pending = host.state(&id("DT01")).unwrap().draw_offer;
    assert_eq!(pending.unwrap().offer_rev, 2);

    let copy = crash(&dir);
    let again = Host::open(copy.db()).unwrap();
    let state = again.state(&id("DT01")).unwrap();
    assert_eq!(
        (state.snapshot.rev, state.snapshot.status),
        (3, Status::Paused)
    );
    assert_eq!(state.draw_offer, pending);
    assert_eq!(again.submit_wire(&id("b"), offer(1, "ask")).unwrap(), asked);
    again
        .submit(&id("r"), command("resume", 3, "go", None))
        .unwrap();
    let yes = answer(4, "yes", true);
    assert_eq!(
        error(again.submit_wire(&id("r"), yes.clone()).unwrap()),
        None
    );
    let end = again.state(&id("DT01")).unwrap();
    assert_eq!(end.snapshot.winner, Some(Winner::Draw));

    let last = crash(&copy);
    let last_host = Host::open(last.db()).unwrap();
    assert_eq!(last_host.state(&id("DT01")).unwrap(), end);
    let receipt = last_host.submit_wire(&id("r"), yes).unwrap();
    assert_eq!(receipt.applied_rev, Some(5));
}

#[test]
fn undo_withdraws_the_draw_offer() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let mut with_undo = setup(None);
    with_undo.allow_undo = true;
    host.create(&id("DT01"), with_undo).unwrap();
    play(&host, 0).unwrap();
    host.submit_wire(&id("r"), offer(1, "ask")).unwrap();
    let undo = command("undo", 2, "undo", None);
    assert_eq!(error(host.submit(&id("r"), undo).unwrap()), None);
    assert_eq!(host.state(&id("DT01")).unwrap().draw_offer, None);
}

/// Ván lưu trước khi có luật lặp sớm mở lại vẫn hòa như cũ.
#[test]
fn a_game_saved_before_the_early_repetition_rule_stays_a_draw() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let mut cxa = setup(None);
    cxa.ruleset = Ruleset::Cxa2020;
    host.create(&id("DT01"), cxa).unwrap();
    let cycle = ["h0g2", "h9g7", "g2h0", "g7h9"];
    for (ply, mv) in cycle.iter().cycle().take(12).enumerate() {
        let step = command("move", ply as u64, &format!("s{ply}"), Some(mv));
        let who = ["r", "b"][ply % 2];
        assert_eq!(error(host.submit(&id(who), step).unwrap()), None);
    }
    let result = |host: &Host| {
        let state = host.state(&id("DT01")).unwrap().snapshot;
        (state.winner.unwrap(), state.reason.unwrap())
    };
    assert_eq!(result(&host), (Winner::Black, "early_repetition".into()));
    drop(host);
    let host = Host::open(dir.db()).unwrap();
    assert_eq!(result(&host), (Winner::Black, "early_repetition".into()));
    drop(host);

    let db = rusqlite::Connection::open(dir.db()).unwrap();
    db.execute("UPDATE matches SET edition = 1", []).unwrap();
    drop(db);
    let host = Host::open(dir.db()).unwrap();
    assert_eq!(result(&host), (Winner::Draw, "repetition".into()));
}

#[test]
fn undo_survives_a_crash() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    let mut with_undo = setup(Some(TimeControl::RAPID));
    with_undo.allow_undo = true;
    host.create(&id("DT01"), with_undo).unwrap();
    for ply in 0..3 {
        play(&host, ply).unwrap();
    }
    // Đen xin hoãn: gỡ nước Đỏ vừa đáp và nước của chính mình.
    let undo = command("undo", 3, "undo", None);
    assert_eq!(error(host.submit(&id("b"), undo.clone()).unwrap()), None);
    let before = host.state(&id("DT01")).unwrap().snapshot;
    assert_eq!((before.rev, before.ply), (4, 1));

    let copy = crash(&dir);
    let again = Host::open(copy.db()).unwrap();
    let after = again.state(&id("DT01")).unwrap();
    assert_eq!((after.snapshot.rev, after.snapshot.ply), (5, 1));
    assert_eq!(after.snapshot.board, before.board);
    assert_eq!(after.clock.unwrap().turn, before.turn);
    let receipt = again.submit(&id("b"), undo).unwrap();
    assert_eq!(receipt.applied_rev, Some(4));
}

#[test]
fn subscribers_get_every_later_event_once() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    play(&host, 0).unwrap();
    play(&host, 1).unwrap();
    let all = host.subscribe(&id("DT01"), 0).unwrap();
    let later = host.subscribe(&id("DT01"), 1).unwrap();
    let future = host.subscribe(&id("DT01"), 2).unwrap();
    play(&host, 2).unwrap();
    drop(host);
    let revs = |rx: std::sync::mpsc::Receiver<dt_host::Event>| -> Vec<u64> {
        rx.iter().map(|e| e.rev).collect()
    };
    // rev 4 là lần tạm dừng khi Host đóng.
    assert_eq!(revs(all), [1, 2, 3, 4]);
    assert_eq!(revs(later), [2, 3, 4]);
    assert_eq!(revs(future), [3, 4]);
}

#[test]
fn a_full_disk_keeps_the_old_rev() {
    let dir = Dir::new();
    let store = Store::open(dir.db()).unwrap();
    store.set_max_pages(1).unwrap(); // SQLite nâng lên đúng số trang đang dùng.
    let host = Host::start(store).unwrap();
    // Tạo ván đến khi đầy, rồi đi nước trên ván cuối cùng tạo được.
    let mut last = None;
    for n in 0..100 {
        let name = id(&format!("game-{n}"));
        match host.create(&name, setup(None)) {
            Ok(_) => last = Some(name),
            Err(HostError::Storage(_)) => break,
            Err(e) => panic!("{e}"),
        }
    }
    let name = last.unwrap();
    let mut rev = 0;
    let failed = loop {
        let op = if rev % 2 == 0 { "pause" } else { "resume" };
        let mut cmd = command(op, rev, &format!("q{rev}"), None);
        cmd.match_id = name.clone();
        match host.submit(&id("r"), cmd.clone()) {
            Ok(receipt) => rev = receipt.applied_rev.unwrap(),
            Err(HostError::Storage(_)) => break cmd,
            Err(e) => panic!("{e}"),
        }
        assert!(rev < 10_000, "đĩa giả lập không đầy");
    };
    assert_eq!(host.state(&name).unwrap().snapshot.rev, rev);
    assert_eq!(host.history(&name).unwrap().len() as u64, rev);
    drop(host);

    // Có chỗ trống trở lại thì gửi lại đúng lệnh cũ là được.
    let host = Host::open(dir.db()).unwrap();
    let state = host.state(&name).unwrap().snapshot;
    let mut retry = failed;
    if state.rev != rev {
        // Lúc đầy đĩa ván đang chạy, nên mở lại có thêm một lần tạm dừng.
        assert_eq!((state.rev, state.status), (rev + 1, Status::Paused));
        retry = command("resume", state.rev, "again", None);
        retry.match_id = name.clone();
    }
    let receipt = host.submit(&id("r"), retry).unwrap();
    assert_eq!(receipt.applied_rev, Some(state.rev + 1));
}

/// Giả lập mất điện: phần cuối của WAL chưa kịp xuống đĩa. Dù cắt ở đâu, ván mở lại
/// vẫn phải là một rev trọn vẹn, và lệnh gửi lại không đi hai lần.
#[test]
fn a_torn_wal_reopens_at_a_whole_rev() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    let wal_path = dir.0.join("games.sqlite-wal");
    let start = fs::metadata(&wal_path).unwrap().len() as usize;
    for ply in 0..4 {
        play(&host, ply).unwrap();
    }
    let main = fs::read(dir.db()).unwrap();
    let wal = fs::read(&wal_path).unwrap();
    drop(host);

    let mut seen = Vec::new();
    for cut in (start..wal.len()).step_by(1999).chain([wal.len()]) {
        let copy = Dir::new();
        fs::write(copy.db(), &main).unwrap();
        fs::write(copy.0.join("games.sqlite-wal"), &wal[..cut]).unwrap();
        let host = Host::open(copy.db()).unwrap();
        let state = host.state(&id("DT01")).unwrap().snapshot;
        let ply = state.ply as usize;
        assert_eq!(state.rev, ply as u64 + 1, "cắt ở {cut}");
        assert_eq!(state.status, Status::Paused);
        for old in 0..ply {
            let receipt = play(&host, old).unwrap();
            assert_eq!(receipt.applied_rev, Some(old as u64 + 1));
        }
        assert_eq!(host.state(&id("DT01")).unwrap().snapshot, state);
        seen.push(ply);
    }
    assert!(seen.is_sorted());
    seen.dedup();
    assert_eq!(seen, [0, 1, 2, 3, 4]);
}

#[test]
fn a_damaged_match_does_not_block_the_others() {
    let dir = Dir::new();
    let host = Host::open(dir.db()).unwrap();
    host.create(&id("DT01"), setup(None)).unwrap();
    play(&host, 0).unwrap();
    host.create(&id("bad"), setup(None)).unwrap();
    let mut mv = command("move", 0, "m", Some("h2e2"));
    mv.match_id = id("bad");
    host.submit(&id("r"), mv).unwrap();
    drop(host);

    let db = rusqlite::Connection::open(dir.db()).unwrap();
    db.execute_batch(
        "UPDATE matches SET snapshot = '{}' WHERE match_id = 'DT01';
         UPDATE matches SET status = 'active' WHERE match_id = 'bad';
         UPDATE events SET event = replace(event, 'h2e2', 'a0a9') WHERE match_id = 'bad';",
    )
    .unwrap();
    drop(db);

    let host = Host::open(dir.db()).unwrap();
    assert!(matches!(host.state(&id("bad")), Err(HostError::Corrupt(_))));
    // Ảnh trạng thái hỏng thì dựng lại được từ nhật ký.
    assert_eq!(host.state(&id("DT01")).unwrap().snapshot.ply, 1);
    drop(host);
    let store = Store::open(dir.db()).unwrap();
    let saved = store.load(&id("DT01")).unwrap().unwrap();
    assert!(saved.snapshot.contains("h2e2"));
}

struct Headless {
    child: Child,
    out: BufReader<std::process::ChildStdout>,
}

impl Headless {
    fn start(dir: &Dir) -> Self {
        let mut child = Process::new(env!("CARGO_BIN_EXE_cino-host"))
            .arg(dir.db())
            .arg("me")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        Self { child, out }
    }

    fn send(&mut self, request: &Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{request}").unwrap();
    }

    fn ask(&mut self, request: &Value) -> Value {
        self.send(request);
        let mut line = String::new();
        self.out.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }
}

/// Tắt hẳn tiến trình ngay sau khi gửi lệnh, không đọc trả lời, rồi gửi lại.
#[test]
fn killing_the_process_never_loses_or_doubles_a_move() {
    let dir = Dir::new();
    let mut host = Headless::start(&dir);
    let state = host.ask(&json!({
        "op": "create", "match_id": "DT01",
        "setup": {"red": "me", "black": "me", "ruleset": "casual-v1",
                  "control": {"base_s": 600, "increment_s": 5}}
    }));
    assert_eq!(state["snapshot"]["rev"], 0);
    let get = json!({"op": "get_state", "match_id": "DT01"});
    let mut rev = 0;
    for (ply, mv) in OPENING.iter().enumerate() {
        let request = json!({"v": 1, "op": "move", "match_id": "DT01",
            "expected_rev": rev, "request_id": format!("m{ply}"), "move": mv});
        host.send(&request);
        thread::sleep(Duration::from_millis(3 * ply as u64));
        host.child.kill().unwrap();
        host.child.wait().unwrap();

        host = Headless::start(&dir);
        let state = host.ask(&get)["snapshot"].clone();
        assert_eq!(state["status"], "paused");
        let saved = state["ply"] == ply + 1;
        assert!(saved || state["ply"] == ply);
        rev = state["rev"].as_u64().unwrap();
        let again = host.ask(&request);
        if saved {
            assert_eq!(
                again["applied_rev"],
                request["expected_rev"].as_u64().unwrap() + 1
            );
        } else {
            assert_eq!(again["error"], "stale_rev");
        }
        let resume = json!({"v": 1, "op": "resume", "match_id": "DT01",
            "expected_rev": rev, "request_id": format!("r{ply}")});
        assert_eq!(host.ask(&resume)["applied_rev"], rev + 1);
        rev += 1;
        if !saved {
            let retry = json!({"v": 1, "op": "move", "match_id": "DT01",
                "expected_rev": rev, "request_id": format!("again{ply}"), "move": mv});
            assert_eq!(host.ask(&retry)["applied_rev"], rev + 1);
            rev += 1;
        }
    }
    // Một người giữ cả hai ghế tự đề nghị rồi tự xác nhận cho ghế kia.
    let mut draw = json!({"v": 1, "op": "offer_draw", "match_id": "DT01",
        "expected_rev": rev, "request_id": "offer"});
    assert_eq!(host.ask(&draw)["applied_rev"], rev + 1);
    assert_eq!(host.ask(&get)["draw_offer"]["offer_rev"], rev + 1);
    draw["op"] = json!("answer_draw");
    draw["expected_rev"] = json!(rev + 1);
    draw["request_id"] = json!("answer");
    assert!(host.ask(&draw)["failed"].is_string());
    draw["accept"] = json!(true);
    assert_eq!(host.ask(&draw)["applied_rev"], rev + 2);
    let state = host.ask(&get);
    assert_eq!(state["snapshot"]["reason"], "agreement");
    assert_eq!(state["snapshot"]["history"], json!(OPENING));
    assert!(host.ask(&json!({"op": "nonsense"}))["failed"].is_string());
    // Dòng không phải UTF-8 cũng chỉ là một lệnh sai, Host vẫn chạy.
    let stdin = host.child.stdin.as_mut().unwrap();
    stdin.write_all(b"\xff\xfe\n").unwrap();
    assert!(host.ask(&get)["failed"].is_string());
    let mut line = String::new();
    host.out.read_line(&mut line).unwrap();
    assert_eq!(serde_json::from_str::<Value>(&line).unwrap(), state);
    drop(host.child.stdin.take());
    assert!(host.child.wait().unwrap().success());
}

/// Cờ chấp và cờ thế đi hết đường: tạo, tắt máy, mở lại, chơi đến hết.
#[test]
fn handicaps_and_puzzles_survive_a_restart() {
    let dir = Dir::new();
    let starts = [
        (
            json!({"kind": "piece_odds", "giver": "red", "remove": ["b0", "h0"]}),
            "red",
            "h2e2",
        ),
        (
            json!({"kind": "piece_odds", "giver": "red", "remove": ["a0"], "first": "black"}),
            "black",
            "h7e7",
        ),
        (
            json!({"kind": "move_odds", "moves": ["h2e2", "h0g2"]}),
            "black",
            "h7e7",
        ),
        (
            json!({"kind": "fen", "fen": "4k4/R8/1R7/9/9/9/9/9/9/3K5 w - - 0 1"}),
            "red",
            "b7b9",
        ),
    ];
    let state = |id: &str| json!({"op": "get_state", "match_id": id});
    let mut host = Headless::start(&dir);
    let mut created = Vec::new();
    for (i, (start, turn, _)) in starts.iter().enumerate() {
        let made = host.ask(&json!({
            "op": "create", "match_id": format!("G{i}"), "start": start,
            "setup": {"red": "me", "black": "me", "ruleset": "wxf-2018",
                      "control": {"base_s": 600, "increment_s": 5}}
        }));
        assert_eq!(made["snapshot"]["turn"], *turn, "{made}");
        assert_eq!(made["clock"]["turn"], *turn);
        assert_eq!(made["snapshot"]["board"], made["setup"]["initial_board"]);
        created.push(made["snapshot"].clone());
    }
    host.child.kill().unwrap();
    host.child.wait().unwrap();

    let mut host = Headless::start(&dir);
    for (i, (_, _, mv)) in starts.iter().enumerate() {
        let id = format!("G{i}");
        let opened = host.ask(&state(&id));
        assert_eq!(opened["snapshot"]["board"], created[i]["board"]);
        for (rev, op) in [(1, "resume"), (2, "move")] {
            let mut request = json!({"v": 1, "op": op, "match_id": id,
                "expected_rev": rev, "request_id": op});
            if op == "move" {
                request["move"] = json!(mv);
            }
            assert_eq!(host.ask(&request)["applied_rev"], rev + 1);
        }
    }
    let solved = host.ask(&state("G3"));
    assert_eq!(solved["snapshot"]["winner"], "red");
    assert_eq!(solved["snapshot"]["reason"], "checkmate");

    for start in [
        json!({"kind": "piece_odds", "giver": "red", "remove": ["z0"]}),
        json!({"kind": "move_odds", "moves": ["h2e2"]}),
        json!({"kind": "fen", "fen": "9 w"}),
        // Đen đã bị chiếu hết.
        json!({"kind": "fen", "fen": "1R2k4/R8/9/9/9/9/9/9/9/3K5 b"}),
    ] {
        let reply = host.ask(&json!({
            "op": "create", "match_id": "bad", "start": start,
            "setup": {"red": "me", "black": "me", "ruleset": "casual-v1"}
        }));
        assert!(reply["failed"].is_string(), "{reply}");
    }
}
