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

#[test]
fn idle_repetition_is_a_draw() {
    let cycle = "h0g2 h9g7 g2h0 g7h9";
    for ruleset in [WXF, CXA] {
        assert_eq!(repeat(&mut Position::initial(), cycle, ruleset), (DRAW, 4));
    }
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
