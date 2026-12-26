//! Đối chiếu với bảy ảnh trạng thái mẫu của giao ước v1.

use dt_rules::{Board, Color, Move, Position, Ruleset};
use serde_json::Value;

fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect()
}

#[test]
fn replays_every_snapshot() {
    let states: Value =
        serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
    let states = states.as_array().unwrap();
    assert_eq!(states.len(), 7);
    for state in states {
        let rev = &state["rev"];
        let history: Vec<Move> = strings(&state["history"])
            .iter()
            .map(|m| m.parse().unwrap())
            .collect();
        let pos = Position::replay(*Position::initial().board(), Color::Red, &history).unwrap();

        let board: Board = serde_json::from_value::<Vec<i8>>(state["board"].clone())
            .unwrap()
            .try_into()
            .unwrap();
        assert_eq!(pos.board(), &board, "rev {rev}");
        assert_eq!(pos.turn().as_str(), state["turn"], "rev {rev}");
        assert_eq!(pos.ply() as u64, state["ply"], "rev {rev}");
        assert_eq!(pos.in_check(), state["check"], "rev {rev}");
        assert_eq!(pos.moves().collect::<Vec<_>>(), history, "rev {rev}");
        let ruleset: Ruleset = state["ruleset"].as_str().unwrap().parse().unwrap();
        assert_eq!(pos.outcome(ruleset), None, "rev {rev}");

        // Khi tạm dừng, danh sách rỗng là việc của Host, không phải của luật.
        if state["status"] == "active" {
            let mut legal: Vec<String> = pos.legal_moves().iter().map(|m| m.to_string()).collect();
            legal.sort();
            assert_eq!(legal, strings(&state["legal"]), "rev {rev}");
        }
    }
}
