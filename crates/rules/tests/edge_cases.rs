//! Bộ thế biên trong `fixtures/edge-cases.json` và các luật phụ thuộc lịch sử.

mod common;

use common::Oracle;
use dt_rules::{
    Board, Color, IllegalMove, Move, Outcome, Piece, Position, PositionError, Reason, Ruleset,
    Winner,
};
use serde_json::Value;

const CASUAL: Ruleset = Ruleset::CasualV1;

/// Chữ hoa là Đỏ, chữ thường là Đen, theo ký hiệu FEN.
fn board(rows: &[&str]) -> Board {
    let cells: Vec<i8> = rows
        .iter()
        .flat_map(|row| row.chars())
        .map(|ch| {
            let Some(kind) = ".KABNRCP".find(ch.to_ascii_uppercase()) else {
                panic!("ký hiệu lạ {ch}")
            };
            if ch.is_ascii_uppercase() {
                kind as i8
            } else {
                -(kind as i8)
            }
        })
        .collect();
    cells.try_into().expect("đủ 90 ô")
}

fn at(pieces: &[(&str, i8)]) -> Board {
    let mut board = [0; 90];
    for &(square, cell) in pieces {
        let mv: Move = format!("{square}{square}").parse().unwrap();
        board[mv.from() as usize] = cell;
    }
    board
}

fn play(pos: &mut Position, moves: &str) {
    for mv in moves.split_whitespace() {
        pos.try_make(mv.parse().unwrap()).unwrap();
    }
}

#[test]
fn edge_case_file() {
    let cases: Value = serde_json::from_str(include_str!("../fixtures/edge-cases.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let name = case["name"].as_str().unwrap();
        let rows: Vec<&str> = case["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r.as_str().unwrap())
            .collect();
        let turn = if case["turn"] == "red" {
            Color::Red
        } else {
            Color::Black
        };
        let pos = Position::from_board(board(&rows), turn)
            .unwrap_or_else(|error| panic!("{name}: {error}"));

        let mut legal: Vec<String> = pos.legal_moves().iter().map(|m| m.to_string()).collect();
        legal.sort();
        assert_eq!(legal, Oracle::new(&pos).legal(), "{name}");
        assert_eq!(pos.in_check(), case["check"], "{name}");
        if let Some(count) = case["legal_count"].as_u64() {
            assert_eq!(legal.len() as u64, count, "{name}");
        }
        if let Some(squares) = case["destinations"].as_object() {
            for (from, expected) in squares {
                let found: Vec<&str> = legal
                    .iter()
                    .filter(|m| m.starts_with(from))
                    .map(|m| &m[2..])
                    .collect();
                assert_eq!(Value::from(found), *expected, "{name}: {from}");
            }
        }
        let outcome = pos.outcome(CASUAL).map_or(
            Value::Null,
            |o| serde_json::json!({ "winner": o.winner.as_str(), "reason": o.reason.as_str() }),
        );
        assert_eq!(outcome, case["outcome"], "{name}");
    }
}

#[test]
fn third_occurrence_is_a_draw() {
    let mut pos = Position::initial();
    let cycle = "h0g2 h9g7 g2h0 g7h9";
    play(&mut pos, cycle);
    assert_eq!((pos.repetitions(), pos.outcome(CASUAL)), (2, None));
    play(&mut pos, "h0g2 h9g7 g2h0");
    assert_eq!(pos.outcome(CASUAL), None);
    play(&mut pos, "g7h9");
    let draw = Outcome {
        winner: Winner::Draw,
        reason: Reason::Repetition,
    };
    assert_eq!((pos.repetitions(), pos.outcome(CASUAL)), (3, Some(draw)));
    pos.unmake();
    assert_eq!((pos.repetitions(), pos.outcome(CASUAL)), (2, None));
}

#[test]
fn same_board_with_other_side_to_move_is_not_a_repetition() {
    let pieces = at(&[("d9", -1), ("e0", 1), ("a3", 5), ("i6", -5)]);
    let red = Position::from_board(pieces, Color::Red).unwrap();
    let black = Position::from_board(pieces, Color::Black).unwrap();
    assert_ne!(red.key(), black.key());

    // Đỏ đi vòng ba nước, Đen hai nước rồi một nước: bàn trở lại, lượt thì khác.
    let mut pos = red;
    play(&mut pos, "a3a4 i6i5 a4a5 i5i6 a5a3");
    assert_eq!(pos.board(), &pieces);
    assert_eq!(pos.turn(), Color::Black);
    assert_eq!(pos.repetitions(), 1);
}

#[test]
fn quiet_draw_at_120_and_reset_by_capture() {
    let start = at(&[("d9", -1), ("e0", 1), ("a3", 5), ("i6", -5), ("b9", -4)]);
    let mut pos = Position::from_board(start, Color::Red).unwrap();
    while pos.quiet_plies() < 120 {
        assert_eq!(pos.outcome(CASUAL), None, "lượt {}", pos.ply());
        let next = pos.legal_moves().into_iter().find(|&mv| {
            if pos.board()[mv.to() as usize] != 0 {
                return false;
            }
            pos.make(mv);
            let fresh = pos.repetitions() == 1 && !pos.legal_moves().is_empty();
            pos.unmake();
            fresh
        });
        pos.make(next.expect("còn nước chưa lặp"));
    }
    assert_eq!(pos.ply(), 120);
    let draw = Outcome {
        winner: Winner::Draw,
        reason: Reason::NoCapture,
    };
    assert_eq!(pos.outcome(CASUAL), Some(draw));

    let taken = at(&[("d9", -1), ("e0", 1), ("a3", 5), ("a6", -5)]);
    let mut pos = Position::from_board(taken, Color::Red).unwrap();
    play(&mut pos, "e0e1 d9d8");
    assert_eq!(pos.quiet_plies(), 2);
    play(&mut pos, "a3a6");
    assert_eq!(pos.quiet_plies(), 0);
    pos.unmake();
    assert_eq!(pos.quiet_plies(), 2);
}

#[test]
fn rejected_moves_leave_the_position_alone() {
    let mut pos = Position::initial();
    // Ô trống, quân của Đen, ăn quân mình, sai cách đi, đứng yên.
    for text in ["e5e6", "a9a8", "a0b0", "h2g3", "a0a0"] {
        let mv: Move = text.parse().unwrap();
        assert_eq!(pos.try_make(mv), Err(IllegalMove(mv)));
        assert_eq!(pos, Position::initial());
    }
    for text in ["", "h2e", "h2e22", "j2e2", "H2E2", "h2e:", "é2e"] {
        assert!(text.parse::<Move>().is_err(), "{text}");
    }
    assert!("chase-v1".parse::<Ruleset>().is_err());
}

#[test]
fn bad_boards_are_rejected() {
    use PositionError::*;
    let try_board = |pieces: &[(&str, i8)]| Position::from_board(at(pieces), Color::Red).err();
    assert_eq!(try_board(&[("e0", 1)]), Some(MissingGeneral(Color::Black)));
    assert_eq!(
        try_board(&[("e0", 1), ("d9", -1), ("a5", 9)]),
        Some(UnknownPiece(36))
    );
    assert_eq!(
        try_board(&[("e0", 1), ("d9", -1), ("e3", 2)]),
        Some(Misplaced(58))
    );
    assert_eq!(
        try_board(&[("e0", 1), ("d9", -1), ("b3", 7)]),
        Some(Misplaced(55))
    );
    assert_eq!(
        try_board(&[("e0", 1), ("d9", -1), ("d1", 1)]),
        Some(TooMany(Piece::General, Color::Red))
    );
    // Hai Tướng lộ mặt.
    assert_eq!(
        try_board(&[("e0", 1), ("e9", -1)]),
        Some(WaitingSideInCheck)
    );
}

#[test]
fn passing_only_changes_the_turn_and_undoes_cleanly() {
    let mut pos = Position::initial();
    play(&mut pos, "h2e2 h9g7");
    let before = pos.clone();
    pos.pass();
    assert_eq!(pos.board(), before.board());
    assert_eq!(pos.turn(), Color::Black);
    assert_eq!((pos.quiet_plies(), pos.repetitions()), (0, 1));
    assert_ne!(pos.key(), before.key());
    let reply = pos.legal_moves()[0];
    pos.make(reply);
    pos.unmake();
    pos.unmake();
    assert_eq!(pos, before);
}
