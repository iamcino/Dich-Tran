//! Tệp ván do bản cũ ghi phải mở được bằng bản này, đủ ván và đúng kết quả cũ.
//!
//! `fixtures/games-v1.sql` và `games-v2.sql` là bản chép từ tệp thật do `cino-host` ở
//! commit dbd589b và 176bbc3 tạo ra, bị tắt đột ngột khi ván `running` còn đang chạy.
//! Tệp `.json` cùng tên là ảnh trạng thái mà chính bản cũ trả về ngay trước khi tắt.

use std::{collections::BTreeMap, fs, path::PathBuf};

use dt_engine::Level;
use dt_host::{EngineSeat, Host, HostError, Setup};
use dt_protocol::{Command, ErrorCode, Id, Side, Status, Winner};
use rusqlite::Connection;
use serde_json::{json, Value};

const VERSIONS: [(u32, &str, &str); 2] = [
    (
        1,
        include_str!("fixtures/games-v1.sql"),
        include_str!("fixtures/games-v1.json"),
    ),
    (
        2,
        include_str!("fixtures/games-v2.sql"),
        include_str!("fixtures/games-v2.json"),
    ),
];

/// Tệp ván riêng cho một test, xóa khi xong.
struct File(PathBuf);

impl File {
    fn new(name: &str, sql: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("dt-upgrade-{}-{name}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let file = Self(dir);
        file.sql(sql);
        file
    }

    fn path(&self) -> PathBuf {
        self.0.join("games.sqlite")
    }

    fn sql(&self, sql: &str) {
        Connection::open(self.path())
            .unwrap()
            .execute_batch(sql)
            .unwrap();
    }

    fn read<T: rusqlite::types::FromSql>(&self, query: &str) -> T {
        Connection::open(self.path())
            .unwrap()
            .query_row(query, [], |row| row.get(0))
            .unwrap()
    }

    fn version(&self) -> u32 {
        self.read("PRAGMA user_version")
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

fn command(name: &str, rev: u64, request: &str, op: &str, mv: Option<&str>) -> Command {
    let mut value = json!({
        "v": 1, "op": op, "match_id": name, "expected_rev": rev, "request_id": request,
    });
    if let Some(mv) = mv {
        value["move"] = mv.into();
    }
    serde_json::from_value(value).unwrap()
}

/// Ván đang chạy được tạm dừng khi mở lại, còn mọi thứ khác giữ nguyên.
fn after_reopening(mut old: Value) -> Value {
    if old["status"] == "active" {
        old["status"] = "paused".into();
        old["rev"] = (old["rev"].as_u64().unwrap() + 1).into();
        old["legal"] = json!([]);
    }
    old
}

fn check_games(host: &Host, expected: &BTreeMap<String, Value>, version: u32) {
    for (name, old) in expected {
        let now = if name == "covered" {
            json!(host.view(&id("me"), &id(name), None).unwrap().snapshot)
        } else {
            let state = host.state(&id(name)).unwrap();
            // Bản 1 chưa lưu số bản cài luật, nên mọi ván của nó thuộc bản 1.
            assert_eq!(state.rules.rule_edition, version);
            assert_eq!(state.engine, None);
            json!(state.snapshot)
        };
        assert_eq!(now, after_reopening(old.clone()), "v{version} {name}");
    }
    let ordinary = expected.keys().filter(|name| *name != "covered").count();
    assert_eq!(host.list().unwrap().len(), ordinary);
    assert_eq!(host.list_co_up().unwrap().len(), expected.len() - ordinary);
}

#[test]
fn old_files_open_with_every_game_intact() {
    for (version, sql, states) in VERSIONS {
        let file = File::new(&format!("open-{version}"), sql);
        assert_eq!(file.version(), version);
        let expected: BTreeMap<String, Value> = serde_json::from_str(states).unwrap();
        // Lần đầu là nâng cấp, lần sau là mở bình thường.
        for _ in 0..2 {
            let host = Host::open(file.path()).unwrap();
            check_games(&host, &expected, version);
            drop(host);
            assert_eq!(file.version(), 3);
        }
        assert_eq!(file.read::<String>("PRAGMA integrity_check"), "ok");
        assert_eq!(
            file.read::<u32>("SELECT count(*) FROM pragma_foreign_key_check"),
            0
        );
    }
}

/// Cùng một chuỗi nước trong luật CXA: bản 1 xử hòa, bản 2 xử Đỏ thua.
#[test]
fn an_old_result_does_not_change_after_the_upgrade() {
    for ((version, sql, _), winner) in VERSIONS.into_iter().zip([Winner::Draw, Winner::Black]) {
        let file = File::new(&format!("early-{version}"), sql);
        let host = Host::open(file.path()).unwrap();
        let state = host.state(&id("early")).unwrap().snapshot;
        assert_eq!(state.winner, Some(winner));
    }
}

#[test]
fn an_upgraded_file_plays_on_and_takes_engine_games() {
    for (version, sql, _) in VERSIONS {
        let file = File::new(&format!("play-{version}"), sql);
        let host = Host::open(file.path()).unwrap();
        let me = id("me");
        // Gửi lại lệnh cũ vẫn nhận đúng biên nhận cũ.
        let late = command("undo", 0, "late", "move", Some("h2e2"));
        let receipt = host.submit(&me, late).unwrap();
        assert_eq!(receipt.error, Some(ErrorCode::StaleRev));

        assert!(
            host.submit(&me, command("running", 4, "go", "resume", None))
                .unwrap()
                .ok
        );
        let moved = host.submit(&me, command("running", 5, "on", "move", Some("b9c7")));
        assert_eq!(moved.unwrap().applied_rev, Some(6));

        let setup: Setup =
            serde_json::from_value(json!({ "red": "me", "black": "me", "ruleset": "casual-v1" }))
                .unwrap();
        let seat = EngineSeat {
            side: Side::Red,
            level: Level::Easy,
        };
        host.create_vs_engine(&id("new"), setup, seat).unwrap();
        host.engine_turn(&me, &id("new")).unwrap();
        // Ván cũ không tự có máy.
        assert!(matches!(
            host.engine_turn(&me, &id("running")),
            Err(HostError::Refused(ErrorCode::Forbidden))
        ));
        drop(host);
        let host = Host::open(file.path()).unwrap();
        assert_eq!(host.state(&id("new")).unwrap().engine, Some(seat));
        let state = host.state(&id("running")).unwrap().snapshot;
        assert_eq!((state.ply, state.status), (4, Status::Paused));
    }
}

/// Bước cuối hỏng thì tệp dừng ở phiên bản ngay trước, không mất ván, và lần mở sau
/// nâng tiếp được.
#[test]
fn a_failed_step_leaves_a_file_that_can_be_retried() {
    let (_, sql, states) = VERSIONS[0];
    let file = File::new("retry", sql);
    // Cột có sẵn làm bước 0003 báo lỗi trùng tên.
    file.sql("ALTER TABLE matches ADD COLUMN engine TEXT");
    let games: u32 = file.read("SELECT count(*) FROM matches");
    for _ in 0..2 {
        assert!(matches!(
            Host::open(file.path()),
            Err(HostError::Storage(_))
        ));
        assert_eq!(file.version(), 2);
        assert_eq!(file.read::<u32>("SELECT count(*) FROM matches"), games);
    }
    file.sql("ALTER TABLE matches DROP COLUMN engine");
    let host = Host::open(file.path()).unwrap();
    check_games(&host, &serde_json::from_str(states).unwrap(), 1);
}

/// Ghế máy ghi hỏng chỉ làm hỏng ván đó.
#[test]
fn a_damaged_engine_seat_stays_inside_its_game() {
    let (_, sql, _) = VERSIONS[1];
    let file = File::new("seat", sql);
    drop(Host::open(file.path()).unwrap());
    for seat in [
        "{",
        r#"{"side":"black","level":"godlike"}"#,
        // Đúng dạng, nhưng ghế Đen của ván này là người.
        r#"{"side":"black","level":"easy"}"#,
    ] {
        file.sql(&format!(
            "UPDATE matches SET engine = '{seat}' WHERE match_id = 'undo'"
        ));
        let host = Host::open(file.path()).unwrap();
        assert!(matches!(
            host.state(&id("undo")),
            Err(HostError::Corrupt(_))
        ));
        assert!(host.state(&id("running")).is_ok());
    }
}
