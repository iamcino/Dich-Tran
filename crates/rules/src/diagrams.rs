//! Chạy hai bộ phân xử qua mọi hình có vòng lặp trong hai cuốn luật.

use serde_json::Value;

use crate::{
    cxa,
    judge::{Ply, cycle_pieces, plies},
    types::{Color, Move},
    wxf,
};

struct Diagram {
    id: String,
    data: Value,
    plies: Vec<Ply>,
}

fn load(text: &str) -> Vec<Diagram> {
    let all: Vec<Value> = serde_json::from_str(text).unwrap();
    all.into_iter()
        .map(|data| {
            let mut board = [0; 90];
            for (rank, row) in data["board"].as_array().unwrap().iter().enumerate() {
                for (file, cell) in row.as_str().unwrap().chars().enumerate() {
                    if let Some(kind) = "KABNRCP".find(cell.to_ascii_uppercase()) {
                        let sign = if cell.is_uppercase() { 1 } else { -1 };
                        board[rank * 9 + file] = (kind as i8 + 1) * sign;
                    }
                }
            }
            let moves: Vec<Move> = data["moves"]
                .as_str()
                .unwrap()
                .split(' ')
                .map(|mv| mv.parse().unwrap())
                .collect();
            Diagram {
                id: data["id"].to_string(),
                plies: plies(&board, Color::Red, &moves),
                data,
            }
        })
        .collect()
}

fn check_verdicts(diagrams: &[Diagram], offender: fn(&[Ply]) -> Option<Color>) {
    let wrong: Vec<String> = diagrams
        .iter()
        .filter_map(|d| {
            let bound = |i: usize| d.data["cycle"][i].as_u64().unwrap() as usize;
            let got = match offender(&d.plies[bound(0)..bound(1)]) {
                None => "draw",
                Some(Color::Red) => "red_loses",
                Some(Color::Black) => "black_loses",
            };
            (got != d.data["verdict"])
                .then(|| format!("{}: {got}, luật ghi {}", d.id, d.data["verdict"]))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn wxf_verdicts_match_the_book() {
    let diagrams = load(include_str!("../fixtures/wxf-diagrams.json"));
    assert_eq!(diagrams.len(), 110);
    check_verdicts(&diagrams, wxf::offender);
}

#[test]
fn cxa_verdicts_match_the_book() {
    let diagrams = load(include_str!("../fixtures/cxa-diagrams.json"));
    assert_eq!(diagrams.len(), 79);
    check_verdicts(&diagrams, cxa::offender);
}

/// Sách còn ghi tính chất từng nước. 19 trong 336 nước chưa khớp mà không làm
/// đổi kết luận nào. Con số này chỉ được giảm.
#[test]
fn cxa_move_labels_mostly_match_the_book() {
    let mut wrong = Vec::new();
    let mut total = 0;
    for d in load(include_str!("../fixtures/cxa-diagrams.json")) {
        let labels = d.data["labels"].as_str().unwrap().split(' ');
        for (ply, label) in d.plies.iter().zip(labels) {
            total += 1;
            let got = match cxa::nature(ply, cycle_pieces(&d.plies)) {
                cxa::Nature::Check => "check",
                cxa::Nature::Kill => "kill",
                cxa::Nature::Chase { .. } => "chase",
                cxa::Nature::Idle => "idle",
            };
            let want = match label {
                "exchange" | "block" => "idle",
                other => other,
            };
            if got != want {
                wrong.push(format!("{} {}: {got}, sách ghi {label}", d.id, ply.mv));
            }
        }
    }
    assert_eq!(total, 336);
    assert!(wrong.len() <= 19, "{} nước: {wrong:#?}", wrong.len());
}

/// Hai bộ phân xử không được lỗi ở thế bất kỳ.
#[test]
fn judges_accept_any_game() {
    let mut seed = 0x5eed_u64;
    for _ in 0..6 {
        let mut pos = crate::Position::initial();
        while pos.ply() < 160 {
            let legal = pos.legal_moves();
            if legal.is_empty() {
                break;
            }
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            pos.make(legal[(seed % legal.len() as u64) as usize]);
            if pos.ply().is_multiple_of(10) {
                let cycle = pos.last_plies(4);
                wxf::offender(&cycle);
                for ply in &cycle {
                    cxa::nature(ply, cycle_pieces(&cycle));
                }
            }
        }
    }
}
