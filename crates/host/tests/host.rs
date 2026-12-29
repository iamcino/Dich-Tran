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
    // Đồng hồ của ván tính từ lúc gọi `create`, kể cả lúc ghi tệp.
    let start = std::time::Instant::now();
    host.create(&id("DT01"), setup(Some(control))).unwrap();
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

mod engine {
    //! Ghế máy: chỉ Host cấp, chỉ nhận nước của đúng lần tìm đang chờ.

    use super::*;
    use dt_engine::{Engine, EngineJob, Level, Model, Net, MODEL};
    use dt_host::{EngineSeat, ENGINE_ID};
    use dt_protocol::{EngineEvent, EngineRequest};
    use std::sync::mpsc;

    const BLACK: EngineSeat = EngineSeat {
        side: Side::Black,
        level: Level::Easy,
    };

    fn alone(control: Option<TimeControl>) -> Setup {
        Setup {
            black: id("r"),
            ..setup(control)
        }
    }

    fn think(engine: &Engine, job: EngineJob) -> EngineEvent {
        let (events, inbox) = mpsc::channel();
        engine
            .search(job, move |event| {
                let _ = events.send(event);
            })
            .unwrap();
        inbox.iter().last().unwrap()
    }

    fn play(host: &Host, rev: u64, request: &str, mv: &str) -> Receipt {
        host.submit(&id("r"), command("move", rev, request, Some(mv)))
            .unwrap()
    }

    fn refused<T: std::fmt::Debug>(result: Result<T, HostError>) -> ErrorCode {
        match result {
            Err(HostError::Refused(code)) => code,
            other => panic!("{other:?}"),
        }
    }

    /// Máy cẩn thận tới đâu ở nước kế tiếp của ván `name`, hoặc `None` khi dùng hết sức.
    fn effort(host: &Host, name: &str) -> Option<u64> {
        let job = host.engine_turn(&id("r"), &id(name)).unwrap();
        let care = |m: dt_engine::gentle::Manner| m.nodes + 1_000 - u64::from(m.lapse);
        job.manner.map(care)
    }

    #[test]
    fn the_machine_follows_the_player() {
        let dir = Dir::new();
        let start = |host: &Host, name: &str, level| {
            let seat = EngineSeat {
                side: Side::Red,
                level,
            };
            host.create_vs_engine(&id(name), alone(None), seat).unwrap();
            effort(host, name)
        };
        let later;
        {
            let host = Host::open(dir.db()).unwrap();
            assert_eq!(host.rating(&id("r")).unwrap().games(), 0);
            let new = start(&host, "auto-0", Level::Auto).unwrap();
            let [easy, medium, hard] = [Level::Easy, Level::Medium, Level::Hard]
                .map(|level| start(&host, level.as_str(), level).unwrap());
            assert!(easy < medium && medium < hard, "{easy} {medium} {hard}");
            // Kiện tướng luôn dùng hết sức, dù người chơi mới tới đâu.
            assert_eq!(start(&host, "master", Level::Master), None);

            // Bỏ ván ngay từ đầu thì không tính.
            play_out(&host, "easy", 0);
            assert_eq!(host.rating(&id("r")).unwrap().games(), 0);
            // Thua liền mấy ván thì máy nhẹ tay dần, nhưng ván đang đánh thì không đổi.
            for name in ["auto-0", "medium", "hard"] {
                play_out(&host, name, 12);
            }
            let rating = host.rating(&id("r")).unwrap();
            assert_eq!(rating.games(), 3);
            later = start(&host, "auto-1", Level::Auto).unwrap();
            assert!(later < new, "{later} {new}");
        }
        // Mở lại thì ván cũ vẫn đúng sức cũ.
        let host = Host::open(dir.db()).unwrap();
        let mut on = command(
            "resume",
            host.state(&id("auto-1")).unwrap().snapshot.rev,
            "on",
            None,
        );
        on.match_id = id("auto-1");
        assert!(host.submit(&id("r"), on).unwrap().ok);
        assert_eq!(effort(&host, "auto-1"), Some(later));
        assert_eq!(host.rating(&id("r")).unwrap().games(), 3);
        assert_eq!(host.rating(&id("ai-khac")).unwrap().games(), 0);
    }

    /// Đi `plies` lượt đầu rồi người chơi xin thua.
    fn play_out(host: &Host, name: &str, plies: u64) {
        let engine = Engine::start(1 << 20).unwrap();
        let state = |host: &Host| host.state(&id(name)).unwrap().snapshot;
        for ply in 0..plies {
            let now = state(host);
            if now.turn == Side::Red {
                let job = host.engine_turn(&id("r"), &id(name)).unwrap();
                let best = think(&engine, job);
                assert!(host.submit_best(best).unwrap().unwrap().ok);
            } else {
                let job = host.hint(&id("r"), &id(name), Level::Easy).unwrap();
                let EngineEvent::Best { mv: Some(mv), .. } = think(&engine, job) else {
                    panic!("không có gợi ý");
                };
                let mut mine = command("pause", now.rev, &format!("m{ply}"), None);
                mine.match_id = id(name);
                mine.action = dt_protocol::Action::Move { mv };
                assert!(host.submit(&id("r"), mine).unwrap().ok);
            }
        }
        let mut end = command("resign", state(host).rev, "end", None);
        end.match_id = id(name);
        assert!(host.submit(&id("r"), end).unwrap().ok);
    }

    #[test]
    fn a_new_model_only_serves_games_opened_after_it() {
        let dir = Dir::new();
        let host = Host::open(dir.db()).unwrap();
        let red = EngineSeat {
            side: Side::Red,
            level: Level::Hard,
        };
        let model_of = |host: &Host, name: &str| {
            let job = host.engine_turn(&id("r"), &id(name)).unwrap();
            assert!(job.request.validate().is_ok());
            job.model.id().to_owned()
        };
        host.create_vs_engine(&id("old"), alone(None), red).unwrap();
        let model = Model::new(Net::zero().into());
        host.use_model(model.clone()).unwrap();
        host.create_vs_engine(&id("new"), alone(None), red).unwrap();
        assert_eq!(model_of(&host, "old"), MODEL);
        assert_eq!(model_of(&host, "new"), model.id());
        let easy = EngineSeat {
            level: Level::Easy,
            ..red
        };
        // Mức nào của ván mới cũng dùng bản đang có, chỉ khác sức.
        host.create_vs_engine(&id("easy"), alone(None), easy)
            .unwrap();
        assert_eq!(model_of(&host, "easy"), model.id());

        // Một engine phục vụ cả hai ván, và chỉ nhận đúng bản ghi trong yêu cầu.
        let engine = Engine::start(1 << 20).unwrap();
        for name in ["old", "new"] {
            let best = think(&engine, host.engine_turn(&id("r"), &id(name)).unwrap());
            assert!(host.submit_best(best).unwrap().unwrap().ok);
        }
        host.use_model(Model::default()).unwrap();
        host.create_vs_engine(&id("back"), alone(None), red)
            .unwrap();
        let mut job = host.engine_turn(&id("r"), &id("back")).unwrap();
        assert_eq!(job.model.id(), MODEL);
        job.model = model;
        assert!(engine.search(job, |_| {}).is_err());
    }

    #[test]
    fn a_person_plays_the_engine_and_the_seat_survives_a_restart() {
        let dir = Dir::new();
        let engine = Engine::start(1 << 20).unwrap();
        let name = id("DT01");
        let host = Host::open(dir.db()).unwrap();
        let state = host.create_vs_engine(&name, alone(None), BLACK).unwrap();
        assert_eq!(state.engine, Some(BLACK));
        assert_eq!(state.setup.black.as_str(), ENGINE_ID);
        assert_eq!(state.rules.pace, "standard");

        for turn in 0..3u64 {
            let rev = turn * 2;
            assert_eq!(
                refused(host.engine_turn(&id("r"), &name)),
                ErrorCode::WrongTurn
            );
            let legal = host.state(&name).unwrap().snapshot.legal;
            let mv = String::from(legal[turn as usize]);
            assert!(play(&host, rev, &format!("m{turn}"), &mv).ok);
            let job = host.engine_turn(&id("r"), &name).unwrap();
            let best = think(&engine, job);
            let receipt = host.submit_best(best.clone()).unwrap().unwrap();
            assert_eq!(receipt.applied_rev, Some(rev + 2));
            // Đã dùng thì không dùng lại được.
            assert_eq!(host.submit_best(best).unwrap(), None);
        }
        assert_eq!(host.history(&name).unwrap()[1].by, Some(id(ENGINE_ID)));
        let before = host.state(&name).unwrap().snapshot;
        drop(host);

        let host = Host::open(dir.db()).unwrap();
        let state = host.state(&name).unwrap();
        assert_eq!(state.engine, Some(BLACK));
        assert_eq!(state.snapshot.board, before.board);
        assert_eq!(host.list().unwrap()[0].engine, Some(BLACK));
        assert_eq!(
            refused(host.engine_turn(&id("r"), &name)),
            ErrorCode::Paused
        );
        host.submit(&id("r"), command("resume", 7, "go", None))
            .unwrap();
        assert!(play(&host, 8, "next", &String::from(before.legal[0])).ok);
        let job = host.engine_turn(&id("r"), &name).unwrap();
        assert!(host.submit_best(think(&engine, job)).unwrap().unwrap().ok);
    }

    #[test]
    fn nobody_can_use_the_engine_identity() {
        let host = Host::start(Store::open(":memory:").unwrap()).unwrap();
        let name = id("DT01");
        let mut stolen = setup(None);
        stolen.red = id(ENGINE_ID);
        assert!(matches!(
            host.create(&name, stolen.clone()),
            Err(HostError::BadSetup(_))
        ));
        assert!(host.create_vs_engine(&name, stolen, BLACK).is_err());

        let red = EngineSeat {
            side: Side::Red,
            level: Level::Easy,
        };
        host.create_vs_engine(&name, alone(None), red).unwrap();
        for (who, error) in [
            (ENGINE_ID, ErrorCode::Forbidden),
            ("r", ErrorCode::WrongTurn),
        ] {
            let receipt = host
                .submit(&id(who), command("move", 0, who, Some("h2e2")))
                .unwrap();
            assert_eq!(receipt.error, Some(error));
        }
        for who in [ENGINE_ID, "stranger"] {
            assert_eq!(
                refused(host.engine_turn(&id(who), &name)),
                ErrorCode::Forbidden
            );
        }
        // Ván không có máy thì không có lượt máy.
        host.create(&id("DT02"), alone(None)).unwrap();
        let asked = host.engine_turn(&id("r"), &id("DT02"));
        assert_eq!(refused(asked), ErrorCode::Forbidden);
    }

    #[test]
    fn a_change_of_rev_cancels_the_search_and_drops_its_answer() {
        let engine = Engine::start(1 << 20).unwrap();
        let host = Host::start(Store::open(":memory:").unwrap()).unwrap();
        let name = id("DT01");
        let mut casual = alone(None);
        casual.allow_undo = true;
        host.create_vs_engine(&name, casual, BLACK).unwrap();
        assert!(play(&host, 0, "a", "h2e2").ok);

        // Xin lại ở cùng rev: chỉ lần sau còn hiệu lực.
        let old = host.engine_turn(&id("r"), &name).unwrap();
        let old_best = think(&engine, old.clone());
        let new = host.engine_turn(&id("r"), &name).unwrap();
        assert!(old.cancel.is_cancelled() && !new.cancel.is_cancelled());
        assert_eq!(host.submit_best(old_best).unwrap(), None);

        // Tạm dừng và hoãn nước đều đổi rev.
        let best = think(&engine, new.clone());
        host.submit(&id("r"), command("pause", 1, "p", None))
            .unwrap();
        assert!(new.cancel.is_cancelled());
        assert_eq!(host.submit_best(best.clone()).unwrap(), None);
        host.submit(&id("r"), command("resume", 2, "q", None))
            .unwrap();
        assert_eq!(host.submit_best(best).unwrap(), None);

        // Nước sai luật bị từ chối, và lần tìm đó không dùng lại được.
        let job = host.engine_turn(&id("r"), &name).unwrap();
        let mut wrong = think(&engine, job);
        let right = wrong.clone();
        if let EngineEvent::Best { mv, pv, .. } = &mut wrong {
            *mv = Some("e9e5".parse().unwrap());
            pv.clear();
        }
        let receipt = host.submit_best(wrong).unwrap().unwrap();
        assert_eq!(receipt.error, Some(ErrorCode::IllegalMove));
        assert_eq!(host.submit_best(right).unwrap(), None);

        let job = host.engine_turn(&id("r"), &name).unwrap();
        host.submit(&id("r"), command("undo", 3, "u", None))
            .unwrap();
        assert!(job.cancel.is_cancelled());
        let state = host.state(&name).unwrap().snapshot;
        assert_eq!((state.rev, state.ply), (4, 0));
    }

    #[test]
    fn a_hint_never_becomes_a_move() {
        let engine = Engine::start(1 << 20).unwrap();
        let host = Host::start(Store::open(":memory:").unwrap()).unwrap();
        let name = id("DT01");
        host.create_vs_engine(&name, alone(None), BLACK).unwrap();
        let job = host.hint(&id("r"), &name, Level::Easy).unwrap();
        let hint = think(&engine, job.clone());
        assert!(matches!(&hint, EngineEvent::Best { mv: Some(_), .. }));
        assert_eq!(host.submit_best(hint).unwrap(), None);
        assert_eq!(host.state(&name).unwrap().snapshot.rev, 0);
        assert!(play(&host, 0, "a", "h2e2").ok);
        assert!(job.cancel.is_cancelled());
        let late = host.hint(&id("r"), &name, Level::Easy);
        assert_eq!(refused(late), ErrorCode::WrongTurn);

        // Hai người khác nhau thì không ai được nhờ máy.
        host.create(&id("DT02"), setup(None)).unwrap();
        let asked = host.hint(&id("r"), &id("DT02"), Level::Easy);
        assert_eq!(refused(asked), ErrorCode::Forbidden);
        host.create(&id("DT03"), alone(None)).unwrap();
        assert!(host.hint(&id("r"), &id("DT03"), Level::Easy).is_ok());
    }

    /// Nhịp và bản cài luật phải lấy từ ván đã lưu, không lấy từ bản đang chạy.
    #[test]
    fn the_engine_gets_the_rules_the_match_was_created_with() {
        let dir = Dir::new();
        let name = id("DT01");
        let mut rapid = alone(Some(TimeControl::RAPID));
        rapid.ruleset = Ruleset::Cxa2020;
        let red = EngineSeat {
            side: Side::Red,
            level: Level::Hard,
        };
        let host = Host::open(dir.db()).unwrap();
        host.create_vs_engine(&name, rapid, red).unwrap();
        drop(host);
        let db = rusqlite::Connection::open(dir.db()).unwrap();
        db.execute("UPDATE matches SET edition = 1", []).unwrap();
        drop(db);

        let host = Host::open(dir.db()).unwrap();
        host.submit(&id("r"), command("resume", 1, "go", None))
            .unwrap();
        let state = host.state(&name).unwrap();
        assert_eq!((state.rules.pace, state.rules.rule_edition), ("rapid", 1));
        let job = host.engine_turn(&id("r"), &name).unwrap();
        assert_eq!(job.terms.ruleset, dt_rules::Ruleset::Cxa2020);
        assert_eq!(job.terms.pace, dt_rules::Pace::Rapid);
        assert_eq!(job.terms.edition, 1);
        let EngineRequest::Search {
            state: sent,
            limits,
            ..
        } = job.request
        else {
            panic!("phải là lệnh search");
        };
        assert_eq!(*sent, state.snapshot);
        assert!(limits.time_ms.get() <= 5_000);
    }

    /// Nước ép cho máy đi, qua đúng đường ghi của Host.
    fn force(host: &Host, name: &Id, mv: &str) -> Receipt {
        let job = host.engine_turn(&id("r"), name).unwrap();
        let EngineRequest::Search {
            search_id,
            match_id,
            rev,
            model,
            ..
        } = job.request
        else {
            panic!("phải là lệnh search");
        };
        let best = EngineEvent::Best {
            search_id,
            match_id,
            rev,
            mv: Some(mv.parse().unwrap()),
            reason: None,
            score: dt_protocol::Score::Cp(0),
            pv: Vec::new(),
            depth: 0,
            nodes: 0,
            elapsed_ms: 0,
            model,
        };
        host.submit_best(best).unwrap().unwrap()
    }

    /// Đưa ván tới sát lúc luật xử rồi để máy tự đi nước quyết định. Host phải ghi đúng
    /// kết quả, không cho đi tiếp, và mở lại vẫn thế.
    #[test]
    fn the_engine_ends_games_on_the_edge_of_the_rules() {
        const RETURN: [&str; 4] = ["h0g2", "h9g7", "g2h0", "g7h9"];
        const CHECKS: [&str; 4] = ["a8a9", "e9e8", "a9a8", "e8e9"];
        const CHECKER: &str = "4k4/R8/8b/9/6b2/9/9/p1p1p1p2/6p2/5K3 w";
        let cases = [
            // Lặp sớm: Đỏ không đổi nước thì Đen được.
            (
                Ruleset::Cxa2020,
                "",
                RETURN,
                11,
                Winner::Black,
                "early_repetition",
            ),
            // Đỏ chiếu dai: CXA xử ở lần thứ ba, WXF ở lần thứ tư.
            (
                Ruleset::Cxa2020,
                CHECKER,
                CHECKS,
                7,
                Winner::Black,
                "perpetual_check",
            ),
            (
                Ruleset::Wxf2018,
                CHECKER,
                CHECKS,
                11,
                Winner::Black,
                "perpetual_check",
            ),
            // Vây hết nước mà không chiếu.
            (
                Ruleset::Wxf2018,
                "3k5/9/3P5/9/9/9/9/9/9/4K4 w",
                RETURN,
                0,
                Winner::Red,
                "no_moves",
            ),
            // Bắt quân tấn công cuối cùng.
            (
                Ruleset::Cxa2020,
                "3k5/9/9/9/9/9/9/9/5p3/5K3 w",
                RETURN,
                0,
                Winner::Draw,
                "no_winning_chance",
            ),
        ];
        let engine = Engine::start(1 << 20).unwrap();
        for (ruleset, fen, line, plies, winner, reason) in cases {
            let dir = Dir::new();
            let name = id("DT01");
            let mut setup = alone(None);
            setup.ruleset = ruleset;
            if !fen.is_empty() {
                let start = dt_host::Start::Fen { fen: fen.into() };
                setup = setup.starting_from(&start).unwrap();
            }
            let side = if plies % 2 == 0 {
                Side::Red
            } else {
                Side::Black
            };
            let level = Level::Easy;
            let host = Host::open(dir.db()).unwrap();
            host.create_vs_engine(&name, setup, EngineSeat { side, level })
                .unwrap();
            for (ply, mv) in line.iter().cycle().take(plies).enumerate() {
                let engines = (ply % 2 == 0) == (side == Side::Red);
                let receipt = if engines {
                    force(&host, &name, mv)
                } else {
                    play(&host, ply as u64, &format!("m{ply}"), mv)
                };
                assert!(receipt.ok, "{reason} {ply}: {receipt:?}");
            }
            let mut job = host.engine_turn(&id("r"), &name).unwrap();
            // Ở đây cần nước đúng nhất, không cần nương tay.
            (job.manner, job.cunning) = (None, false);
            assert!(host.submit_best(think(&engine, job)).unwrap().unwrap().ok);
            let state = host.state(&name).unwrap().snapshot;
            assert_eq!(state.status, Status::Finished, "{reason}");
            assert_eq!(
                (state.winner, state.reason.as_deref()),
                (Some(winner), Some(reason))
            );
            assert_eq!(
                refused(host.engine_turn(&id("r"), &name)),
                ErrorCode::Finished
            );
            drop(host);
            let host = Host::open(dir.db()).unwrap();
            assert_eq!(host.state(&name).unwrap().snapshot, state);
        }
    }

    #[test]
    fn cino_host_plays_a_whole_exchange() {
        let dir = Dir::new();
        let mut child = Headless::start(&dir);
        let state = child.ask(&json!({
            "op": "create", "match_id": "DT01",
            "setup": { "red": "me", "black": "me", "ruleset": "casual-v1" },
            "engine": { "side": "black", "level": "easy" },
        }));
        assert_eq!(state["setup"]["black"], ENGINE_ID);
        let hint = child.ask(&json!({ "op": "hint", "match_id": "DT01", "level": "easy" }));
        let mv = hint["hint"]["move"].clone();
        let sent = child.ask(&json!({
            "v": 1, "op": "move", "match_id": "DT01", "expected_rev": 0,
            "request_id": "1", "move": mv,
        }));
        assert_eq!(sent["ok"], true);
        let reply = child.ask(&json!({ "op": "engine_move", "match_id": "DT01" }));
        assert_eq!(reply["receipt"]["applied_rev"], 2);
        let again = child.ask(&json!({ "op": "engine_move", "match_id": "DT01" }));
        assert!(again["failed"].is_string());
    }
}
