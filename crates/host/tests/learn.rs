//! Engine tự nâng cấp ở nền từ các ván của Host.

use std::{
    path::PathBuf,
    sync::{mpsc, Arc},
    time::Duration,
};

use dt_engine::learn::{Plan, Recipe, Step};
use dt_host::{AutoUpgrade, Host, Setup, UpgradeEvent};
use dt_protocol::{Command, Id};
use dt_rules::{Pace, Ruleset, Terms};
use serde_json::json;

fn id(s: &str) -> Id {
    s.to_owned().try_into().unwrap()
}

/// Hai người khác nhau đánh một nước rồi Đen xin thua. Ván `open` thì chưa xong.
fn play(host: &Host, name: &str, open: bool) {
    let setup: Setup =
        serde_json::from_value(json!({ "red": "an", "black": "binh", "ruleset": "wxf-2018" }))
            .unwrap();
    host.create(&id(name), setup).unwrap();
    let send = |who: &str, mut command: serde_json::Value| {
        let rev = host.state(&id(name)).unwrap().snapshot.rev;
        command["v"] = json!(1);
        command["match_id"] = json!(name);
        command["expected_rev"] = json!(rev);
        command["request_id"] = json!(format!("r{rev}"));
        let command: Command = serde_json::from_value(command).unwrap();
        assert!(host.submit(&id(who), command).unwrap().ok);
    };
    send("an", json!({ "op": "move", "move": "h2e2" }));
    if !open {
        send("binh", json!({ "op": "resign" }));
    }
}

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn small() -> Plan {
    let terms = Terms::new(Ruleset::CasualV1, Pace::Standard);
    Plan {
        puzzles: 0,
        games: 10,
        nodes: 50,
        keep_games: 10,
        recipe: Recipe {
            epochs: 1,
            threads: 1,
            ..Recipe::default()
        },
        pairs: 1,
        gate_nodes: 50,
        tactic_nodes: 0,
        ..Plan::new(terms, 1)
    }
}

#[test]
fn games_between_any_two_players_feed_the_engine() {
    let dir = std::env::temp_dir().join(format!("dt-host-learn-{}", std::process::id()));
    let dir = Dir(dir);
    let host = Arc::new(Host::open(":memory:").unwrap());
    play(&host, "xong", false);
    play(&host, "dang-choi", true);
    assert_eq!(host.played().unwrap().len(), 1);

    let (events, seen) = mpsc::channel();
    let learning = AutoUpgrade::start_with(&host, &dir.0, small(), move |event| {
        let _ = events.send(event);
    })
    .unwrap();
    let mut reviewed = 0;
    loop {
        match seen.recv_timeout(Duration::from_secs(120)).unwrap() {
            UpgradeEvent::Step(Step::Reviewing { of, .. }) => reviewed = of,
            UpgradeEvent::Step(_) => {}
            UpgradeEvent::Round(_) => break,
            UpgradeEvent::Failed(e) => panic!("{e}"),
        }
    }
    assert_eq!(reviewed, 1);

    // Đang nghỉ giữa hai đợt vẫn dừng ngay, và không giữ Host lại.
    drop(learning);
    assert_eq!(Arc::strong_count(&host), 1);
}
