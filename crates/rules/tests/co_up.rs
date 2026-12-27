//! Cờ úp: so với bộ sinh nước viết riêng ở đây, và các ván dựng sẵn quân bốc ra.

use dt_rules::{CoUpPosition, Color, DrawError, Drawn, Move, Outcome, Position, Reason, Winner};

const DARK: i8 = 8;

fn mv(s: &str) -> Move {
    s.parse().unwrap()
}

/// Dựng ván từ các dòng `nước` hoặc `nước lật` hoặc `nước lật ăn`, 0 là không có.
fn play(pos: &mut CoUpPosition, plies: &[(&str, i8, i8)]) {
    for &(text, revealed, captured) in plies {
        let some = |piece: i8| (piece != 0).then_some(piece);
        let drawn = Drawn {
            revealed: some(revealed),
            captured: some(captured),
        };
        pos.try_make(mv(text), drawn)
            .unwrap_or_else(|e| panic!("{text}: {e}"));
    }
}

/// splitmix64, chỉ để test chạy giống nhau mỗi lần.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }

    /// Bốc một quân còn trong túi của `color`.
    fn draw(&mut self, pos: &CoUpPosition, color: Color) -> i8 {
        let bag: Vec<i8> = (2i8..)
            .zip(pos.pool(color))
            .flat_map(|(piece, count)| std::iter::repeat_n(piece, count.into()))
            .collect();
        bag[self.below(bag.len())] * color.sign()
    }

    fn drawn(&mut self, pos: &CoUpPosition, mv: Move) -> Drawn {
        let (reveals, captures) = pos.uncovers(mv);
        Drawn {
            revealed: reveals.then(|| self.draw(pos, pos.turn())),
            captured: captures.then(|| self.draw(pos, pos.turn().opposite())),
        }
    }
}

/// Quân `piece` ở `from` tới được `to` không, viết theo từng cặp ô thay vì theo hướng.
fn reaches(board: &[i8; 90], from: usize, to: usize) -> bool {
    let cell = board[from];
    let red = cell > 0;
    let dark = cell.abs() == DARK;
    let piece = if dark {
        Position::initial().board()[from].abs()
    } else {
        cell.abs()
    };
    let (r0, c0) = ((from / 9) as i32, (from % 9) as i32);
    let (r1, c1) = ((to / 9) as i32, (to % 9) as i32);
    let (dr, dc) = (r1 - r0, c1 - c0);
    let at = |r: i32, c: i32| board[(r * 9 + c) as usize];
    let palace = (3..=5).contains(&c1) && if red { r1 >= 7 } else { r1 <= 2 };
    let between = || {
        let steps = dr.abs().max(dc.abs());
        (1..steps)
            .filter(|i| at(r0 + dr.signum() * i, c0 + dc.signum() * i) != 0)
            .count()
    };
    let straight = (dr == 0) != (dc == 0);
    match piece {
        1 => palace && dr.abs() + dc.abs() == 1,
        2 => dr.abs() == 1 && dc.abs() == 1 && (!dark || palace),
        3 => dr.abs() == 2 && dc.abs() == 2 && between() == 0,
        4 => match (dr.abs(), dc.abs()) {
            (2, 1) => at(r0 + dr / 2, c0) == 0,
            (1, 2) => at(r0, c0 + dc / 2) == 0,
            _ => false,
        },
        5 => straight && between() == 0,
        6 => straight && between() == usize::from(board[to] != 0),
        _ => {
            let ahead = if red { -1 } else { 1 };
            let crossed = if red { r0 <= 4 } else { r0 >= 5 };
            (dr, dc) == (ahead, 0) || crossed && dr == 0 && dc.abs() == 1
        }
    }
}

fn attacked(board: &[i8; 90], sign: i8) -> bool {
    let find = |cell| board.iter().position(|&c| c == cell).unwrap();
    let (own, other) = (find(sign), find(-sign));
    let (low, high) = (own.min(other), own.max(other));
    let facing = own % 9 == other % 9 && (low + 9..high).step_by(9).all(|sq| board[sq] == 0);
    facing || (0..90).any(|sq| board[sq] * sign < 0 && reaches(board, sq, own))
}

fn expected_moves(pos: &CoUpPosition) -> Vec<Move> {
    let (board, sign) = (pos.board(), pos.turn().sign());
    let mut moves = Vec::new();
    for from in (0..90).filter(|&sq| board[sq] * sign > 0) {
        for to in (0..90).filter(|&sq| board[sq] * sign <= 0) {
            if !reaches(board, from, to) {
                continue;
            }
            let mut next = *board;
            next[to] = next[from];
            next[from] = 0;
            if !attacked(&next, sign) {
                moves.push(Move::new(from as u8, to as u8).unwrap());
            }
        }
    }
    moves
}

#[test]
fn opening_has_the_same_moves_as_xiangqi() {
    let mut dark = CoUpPosition::initial().legal_moves();
    let mut open = Position::initial().legal_moves();
    dark.sort();
    open.sort();
    assert_eq!(dark, open);
}

#[test]
fn random_games_match_an_independent_move_generator() {
    let mut endings = std::collections::HashMap::new();
    let mut rng = Rng(1);
    // Số lần Tướng bị chiếu chỉ bởi Sĩ (2) hoặc Tượng (3) đã lật.
    let mut roaming_checks = [0; 2];
    for _ in 0..12 {
        let mut pos = CoUpPosition::initial();
        let end = loop {
            let mut moves = pos.legal_moves();
            moves.sort();
            assert_eq!(moves, expected_moves(&pos), "{:?}", pos.board());
            assert_eq!(pos.in_check(), attacked(pos.board(), pos.turn().sign()));
            if pos.in_check() {
                let sign = pos.turn().sign();
                for (count, piece) in roaming_checks.iter_mut().zip([2, 3]) {
                    let without = pos.board().map(|c| if c == -piece * sign { 0 } else { c });
                    *count += usize::from(!attacked(&without, sign));
                }
            }
            // Quân đã lộ, đã mất và còn trong túi luôn đủ 15 mỗi bên.
            for color in [Color::Red, Color::Black] {
                let dark = pos.board().iter().filter(|&&c| c == DARK * color.sign());
                let pool: u8 = pos.pool(color).iter().sum();
                assert_eq!(dark.count(), usize::from(pool));
            }
            if let Some(end) = pos.outcome() {
                break end;
            }
            let next = moves[rng.below(moves.len())];
            let before = pos.clone();
            let drawn = rng.drawn(&pos, next);
            pos.try_make(next, drawn).unwrap();
            let mut back = pos.clone();
            assert_eq!(back.unmake(), Some(next));
            assert_eq!(back, before);
        };
        *endings.entry(end.reason).or_insert(0) += 1;
    }
    assert!(endings.contains_key(&Reason::Checkmate), "{endings:?}");
    assert!(roaming_checks.iter().all(|&n| n > 0), "{roaming_checks:?}");
}

/// Ván chỉ khác danh tính quân úp bị ăn thì bàn, nước hợp lệ, chiếu và kết quả như nhau.
#[test]
fn a_captured_dark_piece_changes_nothing_public() {
    let game = |captured| {
        let mut pos = CoUpPosition::initial();
        play(&mut pos, &[("b2e2", 4, 0), ("h7h0", -5, captured)]);
        pos
    };
    let (a, b) = (game(7), game(4));
    assert_eq!(a.board(), b.board());
    assert_eq!(a.legal_moves(), b.legal_moves());
    assert_eq!((a.in_check(), a.outcome()), (b.in_check(), b.outcome()));
    assert_ne!(a.pool(Color::Red), b.pool(Color::Red));
}

#[test]
fn rejects_wrong_draws_and_leaves_the_position_alone() {
    let mut pos = CoUpPosition::initial();
    let before = pos.clone();
    let make = |pos: &mut CoUpPosition, text, revealed, captured| {
        pos.try_make(mv(text), Drawn { revealed, captured })
    };
    for (text, revealed, captured, want) in [
        ("a0a5", Some(5), None, DrawError::IllegalMove(mv("a0a5"))),
        ("a0a1", None, None, DrawError::Mismatch),
        ("a0a1", Some(5), Some(-5), DrawError::Mismatch),
        ("a0a1", Some(-5), None, DrawError::NotInPool),
        ("a0a1", Some(1), None, DrawError::NotInPool),
        ("a0a1", Some(8), None, DrawError::NotInPool),
        ("a0a1", Some(i8::MIN), None, DrawError::NotInPool),
    ] {
        assert_eq!(make(&mut pos, text, revealed, captured), Err(want));
        assert_eq!(pos, before);
    }
    play(&mut pos, &[("a0a1", 5, 0), ("a9a8", -5, 0), ("i0i1", 5, 0)]);
    play(&mut pos, &[("i9i8", -5, 0)]);
    assert_eq!(
        make(&mut pos, "c3c4", Some(5), None),
        Err(DrawError::NotInPool)
    );
}

#[test]
fn third_repetition_is_a_draw_without_checks() {
    let mut pos = CoUpPosition::initial();
    play(&mut pos, &[("a0a1", 5, 0), ("a9a8", -5, 0)]);
    let cycle = [
        ("a1a2", 0, 0),
        ("a8a7", 0, 0),
        ("a2a1", 0, 0),
        ("a7a8", 0, 0),
    ];
    play(&mut pos, &cycle);
    assert_eq!(pos.outcome(), None);
    play(&mut pos, &cycle);
    assert_eq!(
        pos.outcome(),
        Some(Outcome {
            winner: Winner::Draw,
            reason: Reason::Repetition
        })
    );
}

#[test]
fn perpetual_check_loses_on_the_third_repetition() {
    let mut pos = CoUpPosition::initial();
    // Mã Đỏ vào c8 chiếu, Tướng Đen lên e8.
    let opening = [
        ("b2b6", 4, 0),
        ("b7g7", -2, 0),
        ("b6c8", 0, 0),
        ("e9e8", 0, 0),
    ];
    play(&mut pos, &opening);
    let cycle = [
        ("c8d6", 0, 0),
        ("e8e7", 0, 0),
        ("d6c8", 0, 0),
        ("e7e8", 0, 0),
    ];
    play(&mut pos, &cycle);
    assert_eq!(pos.outcome(), None);
    play(&mut pos, &cycle);
    assert_eq!(
        pos.outcome(),
        Some(Outcome {
            winner: Winner::Black,
            reason: Reason::PerpetualCheck
        })
    );
}

#[test]
fn a_quiet_game_is_drawn_after_120_plies_and_flips_do_not_reset() {
    let mut rng = Rng(7);
    let mut pos = CoUpPosition::initial();
    let mut last_flip = 0;
    while pos.ply() < 120 {
        assert_eq!(pos.outcome(), None, "lượt {}", pos.ply());
        let quiet: Vec<Move> = pos
            .legal_moves()
            .into_iter()
            .filter(|m| pos.board()[usize::from(m.to())] == 0)
            .filter(|&m| {
                let mut next = pos.clone();
                let drawn = rng.drawn(&next, m);
                next.try_make(m, drawn).unwrap();
                next.outcome()
                    .is_none_or(|end| end.reason == Reason::NoCapture)
            })
            .collect();
        let next = quiet[rng.below(quiet.len())];
        let drawn = rng.drawn(&pos, next);
        if drawn.revealed.is_some() {
            last_flip = pos.ply();
        }
        pos.try_make(next, drawn).unwrap();
    }
    assert!(last_flip > 0);
    assert_eq!(pos.outcome().map(|end| end.reason), Some(Reason::NoCapture));
}
