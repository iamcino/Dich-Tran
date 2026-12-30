//! Luật WXF 2018 và Trung Quốc 2020 qua API công khai.

use dt_rules::{Board, Color, Move, Outcome, Pace, Position, Reason, Ruleset, Winner};

const WXF: Ruleset = Ruleset::Wxf2018;
const CXA: Ruleset = Ruleset::Cxa2020;

const DRAW: Outcome = Outcome {
    winner: Winner::Draw,
    reason: Reason::Repetition,
};

fn at(pieces: &[(&str, i8)], turn: Color) -> Position {
    let mut board: Board = [0; 90];
    for &(square, cell) in pieces {
        let mv: Move = format!("{square}{square}").parse().unwrap();
        board[usize::from(mv.from())] = cell;
    }
    Position::from_board(board, turn).unwrap()
}

/// Đi lần lượt theo vòng `cycle` cho tới khi có kết quả. Trả kết quả cùng số lần
/// thế hiện tại đã xuất hiện.
fn repeat(pos: &mut Position, cycle: &str, ruleset: Ruleset) -> (Outcome, usize) {
    for mv in cycle.split(' ').cycle().take(200) {
        pos.try_make(mv.parse().unwrap()).unwrap();
        if let Some(outcome) = pos.outcome(ruleset) {
            return (outcome, pos.repetitions());
        }
    }
    panic!("không có kết quả sau 200 lượt");
}

/// Xe Đỏ chiếu dai Tướng Đen.
fn checking() -> Position {
    at(&[("e9", -1), ("d0", 1), ("a8", 5), ("i4", -5)], Color::Red)
}
const CHECKING: &str = "a8a9 e9e8 a9a8 e8e9";

/// Xe Đỏ đuổi dai Mã Đen không gốc.
fn chasing() -> Position {
    at(&[("e9", -1), ("d0", 1), ("a3", 5), ("c5", -4)], Color::Red)
}
const CHASING: &str = "a3a5 c5b3 a5a3 b3c5";

fn black_wins(reason: Reason) -> Outcome {
    Outcome {
        winner: Winner::Black,
        reason,
    }
}

#[test]
fn codes_round_trip() {
    for (ruleset, code) in [
        (Ruleset::CasualV1, "casual-v1"),
        (WXF, "wxf-2018"),
        (CXA, "cxa-2020"),
    ] {
        assert_eq!(ruleset.as_str(), code);
        assert_eq!(code.parse(), Ok(ruleset));
    }
    assert!("wxf".parse::<Ruleset>().is_err());
}

#[test]
fn perpetual_check_loses() {
    let loss = black_wins(Reason::PerpetualCheck);
    assert_eq!(repeat(&mut checking(), CHECKING, WXF), (loss, 4));
    // 23.5.1: luật Trung Quốc xử ngay ở lần thứ ba.
    assert_eq!(repeat(&mut checking(), CHECKING, CXA), (loss, 3));
    assert_eq!(
        repeat(&mut checking(), CHECKING, Ruleset::CasualV1),
        (DRAW, 3)
    );
}

#[test]
fn perpetual_chase_loses() {
    let loss = black_wins(Reason::PerpetualChase);
    assert_eq!(repeat(&mut chasing(), CHASING, WXF), (loss, 4));
    assert_eq!(repeat(&mut chasing(), CHASING, CXA), (loss, 4));
}

/// Ngay sau vòng đầu đã biết bên nào phải đổi nước.
#[test]
fn one_loop_shows_who_must_deviate() {
    let once = |mut pos: Position, cycle: &str| {
        for mv in cycle.split(' ') {
            assert_eq!(pos.loop_offender(WXF), None);
            pos.try_make(mv.parse().unwrap()).unwrap();
        }
        [Ruleset::CasualV1, WXF, CXA].map(|ruleset| pos.loop_offender(ruleset))
    };
    let red = [None, Some(Color::Red), Some(Color::Red)];
    assert_eq!(once(checking(), CHECKING), red);
    assert_eq!(once(chasing(), CHASING), red);
    let idle = "h0g2 h9g7 g2h0 g7h9";
    assert_eq!(once(Position::initial(), idle), [None; 3]);
}

#[test]
fn idle_repetition_is_a_draw() {
    let cycle = "h0g2 h9g7 g2h0 g7h9";
    assert_eq!(repeat(&mut Position::initial(), cycle, WXF), (DRAW, 4));
    // Cờ thế không tính là 25 hiệp đầu, nên luật Trung Quốc cũng xử hòa.
    let mut puzzle = at(&[("d9", -1), ("e0", 1), ("a3", 5), ("i6", -5)], Color::Red);
    let cycle = "a3a4 i6i7 a4a3 i7i6";
    assert_eq!(repeat(&mut puzzle, cycle, CXA), (DRAW, 4));
}

/// Đi `idle` lượt không lặp từ khai cuộc rồi lặp một vòng nhàn.
fn repeat_after(mut pos: Position, idle: usize) -> (Outcome, usize) {
    let mut random = Random(11);
    while pos.ply() < idle {
        let mut moves = pos.legal_moves();
        moves.retain(|&mv| {
            pos.make(mv);
            let fresh = pos.repetitions() == 1 && !pos.in_check();
            pos.unmake();
            // Hai Xe ở góc phải đứng yên để dành cho vòng lặp.
            fresh && ![mv.from(), mv.to()].iter().any(|sq| sq % 9 == 8)
        });
        pos.make(moves[random.below(moves.len())]);
        assert_eq!(pos.outcome(CXA), None);
    }
    let cycle = match pos.turn() {
        Color::Red => "i0i1 i9i8 i1i0 i8i9",
        Color::Black => "i9i8 i0i1 i8i9 i1i0",
    };
    let (outcome, _) = repeat(&mut pos, cycle, CXA);
    (outcome, pos.ply())
}

/// CXA 4.3: trong 25 hiệp đầu, lặp mà không ai phạm thì Đỏ phải đổi nước.
#[test]
fn red_loses_an_idle_repetition_in_the_first_25_rounds() {
    let early = black_wins(Reason::EarlyRepetition);
    assert_eq!(repeat_after(Position::initial(), 0), (early, 12));
    assert_eq!(repeat_after(Position::initial(), 38), (early, 50));
    assert_eq!(repeat_after(Position::initial(), 39), (DRAW, 51));

    // Đỏ chấp Mã vẫn là khai cuộc. Bên phạm luật thì vẫn thua theo lỗi của mình.
    let mut odds = *Position::initial().board();
    odds[82] = 0;
    let odds = Position::from_board(odds, Color::Red).unwrap();
    assert!(odds.from_opening() && !checking().from_opening());
    assert_eq!(repeat_after(odds, 0), (early, 12));
}

/// Hết quân tấn công thì hòa ngay, nhưng `casual-v1` giữ như cũ.
#[test]
fn no_attacking_piece_left_is_a_draw() {
    let bare = [("d9", -1), ("e8", -2), ("e0", 1), ("e2", 3)];
    let draw = Outcome {
        winner: Winner::Draw,
        reason: Reason::NoWinningChance,
    };
    for ruleset in [WXF, CXA] {
        for (piece, square) in [(4, "a5"), (5, "a5"), (6, "a5"), (7, "a5")] {
            for sign in [1, -1] {
                let mut pieces = bare.to_vec();
                pieces.push((square, piece * sign));
                assert_eq!(at(&pieces, Color::Red).outcome(ruleset), None);
            }
        }
        // Tướng bắt quân tấn công cuối cùng.
        let mut pieces = bare.to_vec();
        pieces.push(("e1", -7));
        let mut pos = at(&pieces, Color::Red);
        pos.try_make("e0e1".parse().unwrap()).unwrap();
        assert_eq!(pos.outcome(ruleset), Some(draw));
        assert_eq!(pos.outcome(Ruleset::CasualV1), None);
    }
}

/// Vét mọi cách đứng của Tướng, Sĩ, Tượng: không bên nào chiếu được hay hết nước đi,
/// nên xử hòa khi hết quân tấn công không bao giờ sai. Quân Đỏ chỉ có thể đứng giữa
/// hai Tướng, khi đó Đen có thêm nước, nên chỉ cần xét Đỏ còn một Tướng.
#[test]
fn generals_advisors_and_elephants_can_never_win() {
    let subsets = |squares: &[&'static str], piece: i8| -> Vec<Vec<(&'static str, i8)>> {
        (0u32..1 << squares.len())
            .filter(|set| set.count_ones() <= 2)
            .map(|set| {
                (0..squares.len())
                    .filter(|i| set >> i & 1 == 1)
                    .map(|i| (squares[i], piece))
                    .collect()
            })
            .collect()
    };
    let advisors = subsets(&["d9", "f9", "e8", "d7", "f7"], -2);
    let elephants = subsets(&["c9", "g9", "a7", "e7", "i7", "c5", "g5"], -3);
    let mut seen = 0;
    for black in ["d9", "e9", "f9", "d8", "e8", "f8", "d7", "e7", "f7"] {
        for red in ["d0", "e0", "f0"] {
            for a in &advisors {
                for e in &elephants {
                    let mut pieces = vec![(black, -1), (red, 1)];
                    pieces.extend(a.iter().chain(e));
                    let mut squares: Vec<_> = pieces.iter().map(|p| p.0).collect();
                    squares.sort_unstable();
                    squares.dedup();
                    if squares.len() < pieces.len() {
                        continue;
                    }
                    let mut board: Board = [0; 90];
                    for (square, cell) in pieces {
                        let mv: Move = format!("{square}{square}").parse().unwrap();
                        board[usize::from(mv.from())] = cell;
                    }
                    // Hai Tướng đối mặt là thế không thể có.
                    if let Ok(pos) = Position::from_board(board, Color::Black) {
                        assert!(!pos.in_check() && !pos.legal_moves().is_empty());
                        seen += 1;
                    }
                }
            }
        }
    }
    assert!(seen > 5_000, "{seen}");
}

/// Đi một vòng nhàn rồi mới chiếu dai thì vẫn thua, chỉ chậm hơn một vòng.
#[test]
fn an_idle_cycle_does_not_excuse_later_checks() {
    for (ruleset, times) in [(WXF, 5), (CXA, 4)] {
        let mut pos = checking();
        for mv in ["a8a7", "i4i5", "a7a8", "i5i4"] {
            pos.try_make(mv.parse().unwrap()).unwrap();
        }
        assert_eq!(
            repeat(&mut pos, CHECKING, ruleset),
            (black_wins(Reason::PerpetualCheck), times)
        );
    }
}

/// Xe Đỏ chiếu 12 nước liền trên bốn ô, chưa thế nào lặp đủ ba lần.
#[test]
fn circling_checks_lose_before_the_position_repeats() {
    const CHECKS: &str = "a8e8 e9f9 e8f8 f9e9 f8e8 e9d9 e8d8 d9e9 d8d9 e9e8 d9d8 e8e9 \
                          d8d9 e9e8 d9d8 e8e7 d8e8 e7f7 e8f8 f7e7 f8e8 e7d7";
    let start = [
        ("e9", -1),
        ("d0", 1),
        ("a8", 5),
        ("i5", -5),
        ("d3", -7),
        ("g3", -7),
    ];
    for ruleset in [WXF, CXA] {
        let mut pos = at(&start, Color::Red);
        for mv in CHECKS.split_whitespace() {
            pos.try_make(mv.parse().unwrap()).unwrap();
            assert_eq!(pos.outcome(ruleset), None, "{mv}");
        }
        // Một nước nhàn là đủ để không bị xử.
        pos.try_make("e8e5".parse().unwrap()).unwrap();
        assert_eq!(pos.outcome(ruleset), None);
        pos.unmake();
        pos.try_make("e8d8".parse().unwrap()).unwrap();
        assert!(pos.repetitions() < 3);
        assert_eq!(
            pos.outcome(ruleset),
            Some(black_wins(Reason::PerpetualCheck))
        );
        assert_eq!(pos.outcome(Ruleset::CasualV1), None);
    }
}

/// Số bất kỳ nhưng cố định.
struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Đi ngẫu nhiên không lặp, trả số lượt không bắt quân lúc hòa.
fn quiet_draw(pieces: &[(&str, i8)], ruleset: Ruleset, pace: Pace) -> u32 {
    let mut pos = at(pieces, Color::Red);
    let mut random = Random(7);
    loop {
        if let Some(outcome) = pos.outcome_at(ruleset, pace) {
            assert_eq!(outcome.reason, Reason::NoCapture);
            return pos.quiet_plies();
        }
        let mut moves = pos.legal_moves();
        moves.retain(|&mv| {
            let quiet = pos.board()[usize::from(mv.to())] == 0;
            pos.make(mv);
            let fresh = pos.repetitions() == 1 && !pos.legal_moves().is_empty();
            pos.unmake();
            quiet && fresh
        });
        pos.make(moves[random.below(moves.len())]);
    }
}

#[test]
fn natural_limit_without_captures() {
    let pieces = [("d9", -1), ("e0", 1), ("a3", 4), ("i6", -4), ("b9", -4)];
    for (ruleset, pace, plies) in [
        (WXF, Pace::Standard, 100),
        (WXF, Pace::Rapid, 100),
        (CXA, Pace::Standard, 120),
        (CXA, Pace::Rapid, 100),
    ] {
        assert_eq!(quiet_draw(&pieces, ruleset, pace), plies);
    }
}

/// Chơi ngẫu nhiên từ khai cuộc, hay đi lùi lại để tạo thế lặp: không được lỗi,
/// và hỏi kết quả không được làm đổi thế cờ.
#[test]
fn random_games_always_finish() {
    let mut random = Random(0x5eed);
    let mut seen = std::collections::HashMap::new();
    for game in 0..60 {
        let ruleset = [WXF, CXA][game % 2];
        let mut pos = Position::initial();
        let outcome = loop {
            let before = pos.clone();
            let outcome = pos.outcome(ruleset);
            assert_eq!(pos, before);
            if let Some(outcome) = outcome {
                break outcome;
            }
            let legal = pos.legal_moves();
            let own_last = pos.ply().checked_sub(2).and_then(|i| pos.moves().nth(i));
            let back = own_last.and_then(|mv| Move::new(mv.to(), mv.from()));
            let mv = match back {
                Some(mv) if pos.is_legal(mv) && random.below(3) > 0 => mv,
                _ => legal[random.below(legal.len())],
            };
            pos.make(mv);
        };
        *seen.entry(outcome.reason.as_str()).or_insert(0) += 1;
    }
    println!("{seen:?}");
}
