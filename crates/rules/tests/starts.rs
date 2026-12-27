//! Thế bắt đầu khác khai cuộc: FEN, chấp quân, chấp nước.

use dt_rules::{Color, FenError, HandicapError, Move, Position, PositionError, parse_square};

const INITIAL: &str = "rnbakabnr/9/1c5c1/p1p1p1p1p/9/9/P1P1P1P1P/1C5C1/9/RNBAKABNR";

fn moves(list: &[&str]) -> Vec<Move> {
    list.iter().map(|mv| mv.parse().unwrap()).collect()
}

fn squares(list: &[&str]) -> Vec<u8> {
    list.iter().map(|sq| parse_square(sq).unwrap()).collect()
}

#[test]
fn reads_and_writes_the_opening() {
    let mut pos = Position::initial();
    assert_eq!(pos.fen(), format!("{INITIAL} w - - 0 1"));
    let wxf = INITIAL.replace('n', "h").replace('b', "e");
    let wxf = wxf.replace('N', "H").replace('B', "E");
    for fen in [
        format!("{INITIAL} w"),
        format!("{INITIAL} r - - 7 9"),
        format!("{wxf} w - - 0 1"),
    ] {
        assert_eq!(Position::from_fen(&fen).as_ref(), Ok(&pos), "{fen}");
    }
    for (mv, tail) in [
        ("h2e2", " b - - 1 1"),
        ("h7e7", " w - - 2 2"),
        ("e2e6", " b - - 0 2"),
    ] {
        pos.try_make(mv.parse().unwrap()).unwrap();
        assert!(pos.fen().ends_with(tail), "{}", pos.fen());
        let read = Position::from_fen(&pos.fen()).unwrap();
        assert_eq!((read.key(), read.board()), (pos.key(), pos.board()));
    }
    let mut black = Position::from_fen(&format!("{INITIAL} b")).unwrap();
    assert!(black.fen().ends_with(" b - - 0 1"));
    black.try_make("h7e7".parse().unwrap()).unwrap();
    assert!(black.fen().ends_with(" w - - 1 2"));
}

#[test]
fn rejects_bad_fen() {
    let read = |fen: &str| Position::from_fen(fen).unwrap_err();
    for fen in ["", "9/9 w", "rnbakabnr1/9/9/9/9/9/9/9/9/4K4 w"] {
        assert_eq!(read(fen), FenError::Shape, "{fen}");
    }
    // Thừa hàng, thiếu cột, số 0, chữ lạ, và chữ ngoài ASCII.
    assert_eq!(read(&format!("{INITIAL}/9 w")), FenError::Shape);
    for (row, error) in [
        ("8", FenError::Shape),
        ("90", FenError::Letter('0')),
        ("q8", FenError::Letter('q')),
        ("車8", FenError::Letter('車')),
    ] {
        let fen = format!("{} w", INITIAL.replacen('9', row, 1));
        assert_eq!(read(&fen), error, "{fen}");
    }
    assert_eq!(read(INITIAL), FenError::Turn);
    assert_eq!(read(&format!("{INITIAL} W")), FenError::Turn);
    assert_eq!(
        read("4k4/9/9/9/9/9/9/9/9/4K4 w"),
        FenError::Position(PositionError::WaitingSideInCheck)
    );
}

#[test]
fn piece_odds_remove_only_the_givers_pieces() {
    let odds =
        |giver, list: &[&str], first| Position::with_piece_odds(giver, &squares(list), first);
    let pos = odds(Color::Red, &["b0"], Color::Red).unwrap();
    assert!(pos.fen().ends_with("/R1BAKABNR w - - 0 1"), "{}", pos.fen());
    // Chấp chín quân: năm Tốt, hai Sĩ, hai Tượng.
    let nine = ["a6", "c6", "e6", "g6", "i6", "d9", "f9", "c9", "g9"];
    let pos = odds(Color::Black, &nine, Color::Red).unwrap();
    assert!(
        pos.fen().starts_with("rn2k2nr/9/1c5c1/9/9/9/"),
        "{}",
        pos.fen()
    );

    assert_eq!(
        odds(Color::Red, &[], Color::Red),
        Err(HandicapError::NoPieces)
    );
    // Tướng, quân bên kia, ô trống, ô lặp lại.
    for list in [&["e0"][..], &["b9"], &["e4"], &["b0", "b0"]] {
        let last = *squares(list).last().unwrap();
        assert_eq!(
            odds(Color::Red, list, Color::Red),
            Err(HandicapError::NotRemovable(last))
        );
    }
    assert_eq!(
        Position::with_piece_odds(Color::Red, &[90], Color::Red),
        Err(HandicapError::NotRemovable(90))
    );
}

#[test]
fn move_odds_follow_the_customary_limits() {
    let pos = Position::with_move_odds(&moves(&["h2e2", "h0g2", "i0h0"])).unwrap();
    assert_eq!((pos.turn(), pos.ply()), (Color::Black, 0));
    assert!(
        pos.fen().contains("/1C2C1N2/9/RNBAKABR1 b "),
        "{}",
        pos.fen()
    );

    for n in [0, 1, 4] {
        let list = moves(&["h2e2", "h0g2", "b0c2", "c3c4"][..n]);
        assert_eq!(
            Position::with_move_odds(&list),
            Err(HandicapError::MoveCount(n))
        );
    }
    // Đi lại quân cũ, bắt quân, qua sông, sai luật, đi quân bên kia.
    for list in [
        ["h2e2", "e2f2"],
        ["c3c4", "h2h9"],
        ["c3c4", "h2h5"],
        ["c3c4", "a0a5"],
        ["c3c4", "h7e7"],
    ] {
        let list = moves(&list);
        assert_eq!(
            Position::with_move_odds(&list),
            Err(HandicapError::Move(list[1]))
        );
    }
}

/// Mọi cặp nước chấp hợp lệ đều dựng được thế, không bên nào bị chiếu.
#[test]
fn every_pair_of_free_moves_is_playable() {
    let mut count = 0;
    let opening = Position::initial();
    for a in opening.legal_moves() {
        let mut board = *opening.board();
        board[usize::from(a.to())] = board[usize::from(a.from())];
        board[usize::from(a.from())] = 0;
        // Nước đầu bắt Mã có thể chiếu Tướng Đen, khi đó không đi liền được.
        let Ok(pos) = Position::from_board(board, Color::Red) else {
            continue;
        };
        for b in pos.legal_moves() {
            if let Ok(pos) = Position::with_move_odds(&[a, b]) {
                assert!(!pos.in_check() && !pos.legal_moves().is_empty());
                count += 1;
            }
        }
    }
    assert!(count > 500, "{count}");
}
