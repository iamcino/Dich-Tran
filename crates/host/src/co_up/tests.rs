use std::{
    collections::VecDeque,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};

use dt_protocol::{Receipt, Ruleset};
use dt_storage::Store;
use serde_json::{from_value, json, Value};

use super::*;
use crate::{Host, HostError, Setup};

const VIEWERS: [Viewer; 3] = [Viewer::Red, Viewer::Black, Viewer::Public];

/// Thư mục riêng cho mỗi test, tự xóa khi xong.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("dt-co-up-{}-{n}", std::process::id()));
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

fn setup(red: &str, black: &str) -> CoUpSetup {
    CoUpSetup {
        red: id(red),
        black: id(black),
        ruleset: CoUpRuleset::CoUpV1,
        control: None,
        allow_undo: true,
    }
}

/// Bốc đúng các quân này theo thứ tự, rồi báo lỗi nếu bị hỏi thêm.
/// Số là vị trí trong túi: 0-1 Sĩ, 2-3 Tượng, 4-5 Mã, 6-7 Xe, 8-9 Pháo, 10-14 Tốt.
fn rolls(rolls: &[u64]) -> Dice {
    let mut rolls: VecDeque<u64> = rolls.iter().copied().collect();
    Box::new(move || rolls.pop_front().ok_or("hết số đã định".into()))
}

fn open(path: &Path, dice: Dice) -> Host {
    Host::start_with(Store::open(path).unwrap(), dice).unwrap()
}

fn send(host: &Host, who: &str, op: &str, rev: u64, mv: Option<&str>) -> Receipt {
    let mut command = json!({
        "v": 1, "op": op, "match_id": "CU01", "expected_rev": rev,
        "request_id": format!("{who}-{op}-{rev}-{}", mv.unwrap_or_default())
    });
    if let Some(mv) = mv {
        command["move"] = json!(mv);
    }
    let receipt = host.submit(&id(who), from_value(command).unwrap()).unwrap();
    receipt.validate().unwrap();
    receipt
}

fn bytes(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap()
}

/// Đỏ lật Mã ở e2, Đen lật Xe và ăn một quân úp do `captured` chọn.
fn capture_game(path: &Path, captured: u64) -> Host {
    let host = open(path, rolls(&[4, 6, captured]));
    host.create_co_up(&id("CU01"), setup("r", "b")).unwrap();
    host
}

/// Mọi thứ một người nhận được trong ván, ghép thành một dãy byte.
fn everything_seen(who: &str, captured: u64) -> Vec<u8> {
    let dir = Dir::new();
    let host = capture_game(&dir.db(), captured);
    let (me, game) = (id(who), id("CU01"));
    let asks = [
        None,
        Some(Viewer::Red),
        Some(Viewer::Black),
        Some(Viewer::Public),
    ];
    let streams: Vec<_> = asks
        .iter()
        .map(|&ask| host.view_subscribe(&me, &game, 0, ask).unwrap())
        .collect();
    let mut seen = Vec::new();
    for (player, op, rev, mv) in [
        ("r", "move", 0, Some("b2e2")),
        ("b", "move", 1, Some("h7h0")),
        ("r", "undo", 2, None),
        ("r", "move", 2, Some("a0a9")),
        ("b", "pause", 2, None),
        ("r", "resume", 3, None),
    ] {
        seen.extend(bytes(&send(&host, player, op, rev, mv)));
        for ask in asks {
            seen.extend(bytes(&host.view(&me, &game, ask).unwrap()));
            seen.extend(bytes(&host.view_history(&me, &game, ask).unwrap()));
        }
    }
    for summary in host.list_co_up().unwrap() {
        // Giờ hệ thống khác nhau giữa hai lần chạy.
        seen.extend(bytes(&(summary.setup, summary.status, summary.ply)));
    }
    drop(host);
    for stream in streams {
        let states: Vec<CoUpState> = stream.into_iter().collect();
        // Bốn thay đổi, rồi Host tự tạm dừng khi đóng.
        assert_eq!(states.len(), 5);
        seen.extend(bytes(&states));
    }
    seen
}

#[test]
fn only_the_capturer_can_tell_two_games_apart() {
    // Quân úp bị ăn là Tốt trong ván này, là Sĩ trong ván kia.
    for who in ["r", "guest"] {
        assert!(everything_seen(who, 13) == everything_seen(who, 0), "{who}");
    }
    assert!(everything_seen("b", 13) != everything_seen("b", 0));
}

#[test]
fn the_seat_decides_the_view_not_the_request() {
    use Viewer::{Black, Public, Red};
    let two = setup("r", "b");
    let one = setup("x", "x");
    for (setup, who, asked, want) in [
        (&two, "r", None, Red),
        (&two, "r", Some(Red), Red),
        (&two, "r", Some(Black), Public),
        (&two, "r", Some(Public), Public),
        (&two, "b", None, Black),
        (&two, "b", Some(Red), Public),
        (&two, "guest", None, Public),
        (&two, "guest", Some(Red), Public),
        (&two, "guest", Some(Black), Public),
        (&one, "x", None, Public),
        (&one, "x", Some(Red), Red),
        (&one, "x", Some(Black), Black),
    ] {
        assert_eq!(setup.viewer(&id(who), asked), want, "{who} {asked:?}");
    }
}

fn captured(host: &Host, who: &str) -> Option<i8> {
    let state = host.view(&id(who), &id("CU01"), None).unwrap();
    state.snapshot.plies[1].captured.unwrap().piece
}

#[test]
fn finishing_discloses_captures_to_everyone() {
    let dir = Dir::new();
    let host = capture_game(&dir.db(), 13);
    send(&host, "r", "move", 0, Some("b2e2"));
    send(&host, "b", "move", 1, Some("h7h0"));
    let seen = |who| captured(&host, who);
    assert_eq!((seen("r"), seen("b"), seen("guest")), (None, Some(7), None));
    send(&host, "r", "resign", 2, None);
    for who in ["r", "b", "guest"] {
        assert_eq!(seen(who), Some(7));
        let state = host.view(&id(who), &id("CU01"), None).unwrap().snapshot;
        assert_eq!(state.winner, Some(Winner::Black));
        // Quân chưa lật thì vẫn úp.
        let dark = state.board.cells().iter().filter(|c| c.abs() == 8).count();
        assert_eq!(dark, 27);
    }
}

#[test]
fn a_crash_keeps_the_drawn_pieces_and_every_view() {
    let dir = Dir::new();
    let host = capture_game(&dir.db(), 13);
    let first = send(&host, "r", "move", 0, Some("b2e2"));
    let second = send(&host, "b", "move", 1, Some("h7h0"));
    let view = |host: &Host, who| host.view(&id(who), &id("CU01"), None).unwrap().snapshot;
    let before = ["r", "b", "guest"].map(|who| view(&host, who));

    // Chép tệp khi Host còn đang chạy, giống lúc máy tắt đột ngột.
    let copy = Dir::new();
    for file in fs::read_dir(&dir.0).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), copy.0.join(file.file_name())).unwrap();
    }
    // Mở lại không được bốc thêm quân nào.
    let host = open(&copy.db(), rolls(&[]));
    for (who, old) in ["r", "b", "guest"].into_iter().zip(before) {
        let now = view(&host, who);
        assert_eq!((now.rev, now.status), (3, Status::Paused));
        assert_eq!((now.plies, now.unseen), (old.plies, old.unseen));
        assert_eq!(now.board, old.board);
    }
    // Gửi lại lệnh cũ nhận biên nhận cũ, không đi và không bốc lại.
    assert_eq!(send(&host, "r", "move", 0, Some("b2e2")), first);
    assert_eq!(send(&host, "b", "move", 1, Some("h7h0")), second);
    assert_eq!(view(&host, "r").rev, 3);
}

#[test]
fn only_the_journal_on_disk_knows_the_captured_piece() {
    let dir = Dir::new();
    let host = capture_game(&dir.db(), 13);
    send(&host, "r", "move", 0, Some("b2e2"));
    send(&host, "b", "move", 1, Some("h7h0"));
    drop(host);
    let conn = rusqlite::Connection::open(dir.db()).unwrap();
    let text = |sql: &str| -> String { conn.query_row(sql, [], |row| row.get(0)).unwrap() };
    let image = CoUpSnapshot::decode(text("SELECT snapshot FROM matches").as_bytes()).unwrap();
    assert_eq!(image.viewer, Viewer::Public);
    assert_eq!(image.plies[1].captured.unwrap().piece, None);
    let receipts = text("SELECT group_concat(command || receipt) FROM receipts");
    assert!(!receipts.contains("captured") && !receipts.contains("revealed"));
    let event: Value =
        serde_json::from_str(&text("SELECT event FROM events WHERE rev = 2")).unwrap();
    assert_eq!(
        (&event["revealed"], &event["captured_dark"]),
        (&json!(-5), &json!(7))
    );

    // Nhật ký bị sửa thành quân không thể có thì ván báo hỏng, không tự bốc lại.
    for bad in [json!(null), json!(-7), json!(1), json!(8)] {
        let mut event = event.clone();
        event["captured_dark"] = bad;
        conn.execute(
            "UPDATE events SET event = ?1 WHERE rev = 2",
            [event.to_string()],
        )
        .unwrap();
        // Tắt chế độ khóa để Host mở được, rồi mở lại cho vòng sau.
        conn.pragma_update(None, "journal_mode", "DELETE").unwrap();
        let host = open(&dir.db(), rolls(&[]));
        let view = host.view(&id("b"), &id("CU01"), None);
        assert!(matches!(view, Err(HostError::Corrupt(_))));
    }
}

#[test]
fn undo_cannot_take_back_what_was_seen() {
    let dir = Dir::new();
    // Bốn quân Xe: hai của Đỏ rồi hai của Đen xen kẽ.
    let host = open(&dir.db(), rolls(&[6, 6]));
    host.create_co_up(&id("CU01"), setup("r", "b")).unwrap();
    let forbidden = Some(ErrorCode::Forbidden);
    send(&host, "r", "move", 0, Some("a0a1"));
    assert_eq!(send(&host, "r", "undo", 1, None).error, forbidden);
    send(&host, "b", "move", 1, Some("a9a8"));
    assert_eq!(send(&host, "r", "undo", 2, None).error, forbidden);
    // Quân đã ngửa đi qua lại thì hoãn được, và rev vẫn tăng.
    send(&host, "r", "move", 2, Some("a1a2"));
    assert_eq!(send(&host, "r", "undo", 3, None).applied_rev, Some(4));
    let state = host.view(&id("r"), &id("CU01"), None).unwrap().snapshot;
    assert_eq!((state.rev, state.ply, state.turn), (4, 2, Side::Red));
    // Hoãn tiếp thì đụng hai nước lật.
    assert_eq!(send(&host, "r", "undo", 4, None).error, forbidden);
}

#[test]
fn ordinary_and_co_up_games_do_not_mix() {
    let dir = Dir::new();
    let host = open(&dir.db(), rolls(&[]));
    host.create_co_up(&id("CU01"), setup("r", "b")).unwrap();
    let ordinary = Setup {
        red: id("r"),
        black: id("b"),
        ruleset: Ruleset::CasualV1,
        control: None,
        allow_undo: false,
        initial_board: None,
        initial_turn: None,
    };
    host.create(&id("DT01"), ordinary).unwrap();
    let (co_up, common, r) = (id("CU01"), id("DT01"), id("r"));
    assert!(matches!(host.state(&co_up), Err(HostError::WrongView)));
    assert!(matches!(host.history(&co_up), Err(HostError::WrongView)));
    assert!(matches!(
        host.subscribe(&co_up, 0),
        Err(HostError::WrongView)
    ));
    assert!(matches!(
        host.view(&r, &common, None),
        Err(HostError::WrongView)
    ));
    let names = |ids: Vec<Id>| {
        ids.iter()
            .map(|i| i.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let list = host.list().unwrap();
    assert_eq!(
        names(list.into_iter().map(|s| s.match_id).collect()),
        ["DT01"]
    );
    let list = host.list_co_up().unwrap();
    assert_eq!(
        names(list.into_iter().map(|s| s.match_id).collect()),
        ["CU01"]
    );

    let offer = from_value(json!({
        "v": 1, "op": "offer_draw", "match_id": "CU01", "expected_rev": 0, "request_id": "d"
    }));
    let receipt = host.submit_wire(&r, offer.unwrap()).unwrap();
    assert_eq!(receipt.error, Some(ErrorCode::Forbidden));
    assert_eq!(
        send(&host, "guest", "resign", 0, None).error,
        Some(ErrorCode::Forbidden)
    );
    assert_eq!(
        send(&host, "b", "move", 0, Some("a9a8")).error,
        Some(ErrorCode::WrongTurn)
    );
    assert_eq!(
        send(&host, "r", "move", 0, Some("a0a9")).error,
        Some(ErrorCode::IllegalMove)
    );
}

/// Chơi ngẫu nhiên đến hết ván: mọi ảnh phải qua kiểm tra của giao ước, và nhật ký
/// phát lại phải ra đúng ván.
#[test]
fn random_games_fit_the_contract_and_replay() {
    let mut seed = 1u64;
    let mut next = move || {
        seed = seed
            .wrapping_mul(0x5851_f42d_4c95_7f2d)
            .wrapping_add(0x1405_7b7e_f767_814f);
        seed ^ (seed >> 32)
    };
    for _ in 0..6 {
        let mut table = Table::new(Game::new(id("CU01"), setup("r", "b")), None, Vec::new());
        let now = Instant::now();
        while table.game.status == Status::Active {
            let views = VIEWERS.map(|viewer| table.state(viewer, now).unwrap().snapshot);
            assert_eq!(views[0].legal, views[1].legal);
            assert_eq!(views[0].legal, views[2].legal);
            let mv = views[0].legal[(next() % views[0].legal.len() as u64) as usize];
            let change = Change::Move { mv };
            let roll = next();
            let mut dice: Dice = Box::new(move || Ok(roll >> 8));
            let drawn = table.game.draw(change, &mut dice).unwrap();
            let (game, record) = table.next(change, drawn, None, now, 0).unwrap();
            table.accept(game, record, now);
        }
        let text: Vec<String> = table
            .records
            .iter()
            .map(|r| serde_json::to_string(r).unwrap())
            .collect();
        let records: Vec<Record> = text
            .iter()
            .map(|t| serde_json::from_str(t).unwrap())
            .collect();
        let again = Game::replay(id("CU01"), setup("r", "b"), EDITION, &records).unwrap();
        for viewer in VIEWERS {
            let end = table.game.snapshot(viewer).unwrap();
            assert_eq!(again.snapshot(viewer).unwrap(), end);
            end.validate().unwrap();
        }
    }
}

#[test]
fn draws_are_uniform_over_the_remaining_pieces() {
    // Phần lẻ cuối dải bị bỏ, không gộp vào quân nào.
    assert_eq!(pick([2, 2, 2, 2, 2, 5], &mut rolls(&[u64::MAX, 14])), Ok(7));
    assert_eq!(pick([0, 0, 0, 1, 0, 0], &mut rolls(&[9])), Ok(5));
    assert!(pick([0; 6], &mut rolls(&[1])).is_err());

    let mut dice = system_dice();
    for pool in [[2u8, 2, 2, 2, 2, 5], [1, 0, 2, 0, 1, 3]] {
        let total: u32 = pool.iter().copied().map(u32::from).sum();
        let rounds = 6000 * total;
        let mut counts = [0u32; 6];
        for _ in 0..rounds {
            counts[pick(pool, &mut dice).unwrap() as usize - 2] += 1;
        }
        let chi: f64 = counts
            .iter()
            .zip(pool)
            .filter(|(_, n)| *n > 0)
            .map(|(&got, n)| {
                let want = f64::from(n) * 6000.0;
                (f64::from(got) - want).powi(2) / want
            })
            .sum();
        // Với tối đa 5 bậc tự do, vượt 45 có xác suất dưới một phần mười triệu.
        assert!(chi < 45.0, "{pool:?} {counts:?}");
        assert!(counts
            .iter()
            .zip(pool)
            .all(|(&got, n)| (got == 0) == (n == 0)));
    }
}

#[test]
fn a_timed_co_up_game_ends_by_the_clock() {
    let mut timed = setup("r", "b");
    timed.control = Some(TimeControl::BLITZ);
    let mut game = Game::new(id("CU01"), timed);
    let t0 = Instant::now();
    game.start_clock(t0);
    let end = game.deadline().unwrap();
    assert_eq!(end, t0 + Duration::from_secs(300));
    let side = game.timed_out(end).unwrap();
    game.apply(Change::Timeout { side }, Drawn::default(), end)
        .unwrap();
    let state = game.snapshot(Viewer::Public).unwrap();
    assert_eq!(state.winner, Some(Winner::Black));
    assert_eq!(state.reason, Some(EndReason::Timeout));
    assert_eq!(game.deadline(), None);
}

/// Ảnh từ Host thật khớp mẫu trong giao ước. Mẫu chỉ ghi một nước ở `legal`.
#[test]
fn matches_the_contract_fixture() {
    let data: Value =
        serde_json::from_str(include_str!("../../../../contracts/co-up-views.json")).unwrap();
    let dir = Dir::new();
    let host = capture_game(&dir.db(), 13);
    send(&host, "r", "move", 0, Some("b2e2"));
    send(&host, "b", "move", 1, Some("h7h0"));
    for (row, who) in data["views"]
        .as_array()
        .unwrap()
        .iter()
        .zip(["r", "b", "guest"])
    {
        let mut state = host.view(&id(who), &id("CU01"), None).unwrap().snapshot;
        let sample = CoUpSnapshot::decode(&bytes(row)).unwrap();
        assert!(sample.legal.iter().all(|mv| state.legal.contains(mv)));
        state.legal = sample.legal.clone();
        assert_eq!(state, sample);
    }
}

fn engine_seat(side: Side) -> EngineSeat {
    EngineSeat {
        side,
        level: dt_engine::Level::Easy,
    }
}

/// Đưa việc cho engine thật và chờ kết quả.
fn think(job: Job) -> dt_protocol::EngineEvent {
    let engine = dt_engine::Engine::start(1 << 20).unwrap();
    let (tx, rx) = mpsc::channel();
    engine
        .search_co_up(job, move |event| {
            let _ = tx.send(event);
        })
        .unwrap();
    rx.iter().last().unwrap()
}

#[test]
fn the_machine_plays_its_seat_from_its_own_view() {
    let dir = Dir::new();
    // Đỏ lật Mã, Đen ăn quân úp của Đỏ, rồi các lần bốc sau luôn lấy quân đầu túi.
    let mut first = vec![4u64, 6, 14].into_iter();
    let host = open(&dir.db(), Box::new(move || Ok(first.next().unwrap_or(0))));
    let (me, game) = (id("r"), id("CU01"));
    let state = host
        .create_co_up_vs_engine(&game, setup("r", "r"), engine_seat(Side::Black))
        .unwrap();
    assert_eq!(state.setup.black.as_str(), engine::ENGINE_ID);
    assert_eq!(
        host.view(&me, &game, None).unwrap().snapshot.viewer,
        Viewer::Red
    );
    // Chưa tới lượt máy, và người lạ không xin thay được.
    let refused = |who: &str| match host.co_up_engine_turn(&id(who), &game) {
        Err(HostError::Refused(code)) => code,
        other => panic!("{:?}", other.map(|_| ())),
    };
    assert_eq!(refused("r"), ErrorCode::WrongTurn);
    assert_eq!(refused("x"), ErrorCode::Forbidden);
    assert_eq!(refused(engine::ENGINE_ID), ErrorCode::Forbidden);

    assert!(send(&host, "r", "move", 0, Some("b2e2")).ok);
    let job = host.co_up_engine_turn(&me, &game).unwrap();
    assert_eq!(job.state.viewer, Viewer::Black);
    // Người không đi thay máy được.
    assert_eq!(
        send(&host, "r", "move", 1, Some("h7h0")).error,
        Some(ErrorCode::WrongTurn)
    );
    let best = think(job.clone());
    // Xin lại thì lần trước bị hủy và câu trả lời của nó không còn dùng được.
    let again = host.co_up_engine_turn(&me, &game).unwrap();
    assert!(job.cancel.is_cancelled());
    assert_eq!(host.submit_best(best).unwrap(), None);
    let best = think(again);
    let receipt = host.submit_best(best.clone()).unwrap().unwrap();
    assert_eq!((receipt.ok, receipt.applied_rev), (true, Some(2)));
    assert_eq!(host.submit_best(best).unwrap(), None);

    // Hai bên đi tiếp tới khi có quân úp bị ăn hoặc đủ dài. Góc nhìn của máy không bao giờ có
    // danh tính quân úp của nó đã bị người ăn.
    for _ in 0..40 {
        let view = host.view(&me, &game, None).unwrap().snapshot;
        if view.status != Status::Active {
            break;
        }
        if view.turn == Side::Black {
            let job = host.co_up_engine_turn(&me, &game).unwrap();
            for (index, ply) in job.state.plies.iter().enumerate() {
                if let Some(capture) = ply.captured.filter(|c| c.was_dark) {
                    assert_eq!(capture.piece.is_some(), index % 2 == 1);
                }
            }
            assert!(host.submit_best(think(job)).unwrap().unwrap().ok);
        } else {
            let capture = |mv: &&dt_protocol::Move| view.board.cells()[mv.to().index()] != 0;
            let mv = view.legal.iter().find(capture).unwrap_or(&view.legal[0]);
            assert!(
                send(
                    &host,
                    "r",
                    "move",
                    view.rev,
                    Some(&format!("{}{}", mv.from(), mv.to()))
                )
                .ok
            );
        }
    }
    drop(host);

    // Mở lại thì ghế máy còn nguyên, ván đang dừng nên chưa tìm được.
    let host = open(&dir.db(), Box::new(|| Ok(0)));
    let state = host.view(&me, &game, None).unwrap();
    assert_eq!(state.engine, Some(engine_seat(Side::Black)));
    assert_eq!(host.list_co_up().unwrap()[0].engine, state.engine);
    assert!(host.co_up_engine_turn(&me, &game).is_err());

    // Ván xong thì tính vào điểm cờ úp, không đụng tới điểm cờ thường, và ván sau máy nhẹ tay hơn.
    let machine = |host: &Host, name: &str| {
        let seat = EngineSeat {
            level: dt_engine::Level::Auto,
            ..engine_seat(Side::Red)
        };
        host.create_co_up_vs_engine(&id(name), setup("r", "r"), seat)
            .unwrap();
        host.co_up_engine_turn(&me, &id(name)).unwrap().manner
    };
    let before = machine(&host, "CU02").unwrap();
    if state.snapshot.status == Status::Paused {
        let rev = state.snapshot.rev;
        assert!(send(&host, "r", "resume", rev, None).ok);
        assert!(send(&host, "r", "resign", rev + 1, None).ok);
        assert_eq!(host.co_up_rating(&me).unwrap().games(), 1);
        assert!(machine(&host, "CU03").unwrap().lapse > before.lapse);
    }
    assert_eq!(host.rating(&me).unwrap().games(), 0);
}

#[test]
fn only_the_host_hands_out_the_machine_identity() {
    let dir = Dir::new();
    let host = open(&dir.db(), rolls(&[]));
    let bad = host.create_co_up(&id("CU01"), setup("r", engine::ENGINE_ID));
    assert!(matches!(bad, Err(HostError::BadSetup(_))));
    host.create_co_up(&id("CU01"), setup("r", "b")).unwrap();
    assert!(matches!(
        host.co_up_engine_turn(&id("r"), &id("CU01")),
        Err(HostError::Refused(ErrorCode::Forbidden))
    ));
}
