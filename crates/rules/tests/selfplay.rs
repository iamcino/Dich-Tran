//! Máy tự chơi ngẫu nhiên, đối chiếu từng thế với một bản luật viết riêng cho test.
//!
//! Mặc định chạy ít ván. Đặt `DT_SOAK=50` để chạy gấp 50 lần.

use std::{
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use dt_rules::{Board, Color, Move, Outcome, Pace, Position, Reason, Ruleset, Winner};

const RULES: [(Ruleset, Pace); 4] = [
    (Ruleset::CasualV1, Pace::Standard),
    (Ruleset::Wxf2018, Pace::Standard),
    (Ruleset::Cxa2020, Pace::Standard),
    (Ruleset::Cxa2020, Pace::Rapid),
];

fn games(base: u64) -> std::ops::Range<u64> {
    let times = std::env::var("DT_SOAK").map_or(1, |n| n.parse().expect("DT_SOAK là số"));
    0..base * times
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 20) % n as u64) as usize
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

/// Bản luật thứ hai: hỏi từng cặp ô bằng khoảng cách, không dùng chung gì với `dt-rules`.
mod plain {
    use super::*;

    fn between(b: &Board, from: usize, to: usize) -> usize {
        let step = if from / 9 == to / 9 { 1 } else { 9 };
        let (low, high) = (from.min(to), from.max(to));
        (low + step..high)
            .step_by(step)
            .filter(|&s| b[s] != 0)
            .count()
    }

    fn reaches(b: &Board, from: usize, to: usize) -> bool {
        let piece = b[from];
        let (r, c) = ((from / 9) as i32, (from % 9) as i32);
        let (tr, tc) = ((to / 9) as i32, (to % 9) as i32);
        let (dr, dc) = (tr - r, tc - c);
        let (long, short) = (dr.abs().max(dc.abs()), dr.abs().min(dc.abs()));
        let red = piece > 0;
        let palace = (3..=5).contains(&tc) && if red { tr >= 7 } else { tr <= 2 };
        let home = |row: i32| if red { row >= 5 } else { row <= 4 };
        let at = |row: i32, col: i32| b[(row * 9 + col) as usize];
        match piece.abs() {
            1 => palace && (long, short) == (1, 0),
            2 => palace && (long, short) == (1, 1),
            3 => home(tr) && (long, short) == (2, 2) && at(r + dr / 2, c + dc / 2) == 0,
            4 => (long, short) == (2, 1) && at(r + dr / 2, c + dc / 2) == 0,
            5 => short == 0 && between(b, from, to) == 0,
            6 => short == 0 && between(b, from, to) == usize::from(b[to] != 0),
            7 => {
                let ahead = if red { -1 } else { 1 };
                (dr, dc) == (ahead, 0) || dr == 0 && dc.abs() == 1 && !home(r)
            }
            _ => unreachable!(),
        }
    }

    fn sign(color: Color) -> i8 {
        if color == Color::Red { 1 } else { -1 }
    }

    pub fn in_check(b: &Board, color: Color) -> bool {
        let find = |cell| b.iter().position(|&c| c == cell).unwrap();
        let (own, other) = (find(sign(color)), find(-sign(color)));
        own % 9 == other % 9 && between(b, own, other) == 0
            || (0..90).any(|s| b[s] * sign(color) < 0 && reaches(b, s, own))
    }

    pub fn after(b: &Board, from: usize, to: usize) -> Board {
        let mut next = *b;
        next[to] = next[from];
        next[from] = 0;
        next
    }

    pub fn moves(b: &Board, color: Color) -> Vec<Move> {
        let mut out = Vec::new();
        for from in (0..90).filter(|&s| b[s] * sign(color) > 0) {
            for to in (0..90).filter(|&s| s != from && b[s] * sign(color) <= 0) {
                if reaches(b, from, to) && !in_check(&after(b, from, to), color) {
                    out.push(Move::new(from as u8, to as u8).unwrap());
                }
            }
        }
        out
    }
}

fn square(mv: Move) -> (usize, usize) {
    (mv.from().into(), mv.to().into())
}

/// Đổi màu và xoay bàn, hoặc soi gương trái phải. Luật không được phân biệt.
fn turned(b: &Board) -> Board {
    std::array::from_fn(|s| -b[89 - s])
}

fn mirrored(b: &Board) -> Board {
    std::array::from_fn(|s| b[s / 9 * 9 + 8 - s % 9])
}

fn swapped(end: Outcome) -> Outcome {
    let winner = match end.winner {
        Winner::Red => Winner::Black,
        Winner::Black => Winner::Red,
        Winner::Draw => Winner::Draw,
    };
    Outcome { winner, ..end }
}

/// Thế bày ngẫu nhiên. Ít quân thì ván hay đi vào lặp, chiếu dai và đuổi dai.
fn scattered(rng: &mut Rng, pieces: usize) -> Position {
    loop {
        let mut board = [0i8; 90];
        board[rng.pick(&[3, 4, 5, 12, 13, 14])] = -1;
        board[rng.pick(&[84, 85, 86, 75, 76, 77])] = 1;
        for _ in 0..pieces {
            let piece = rng.pick(&[5, 5, 4, 4, 6, 6, 7, 7, 2, 3]);
            board[rng.below(90)] = if rng.below(2) == 0 { piece } else { -piece };
        }
        let turn = rng.pick(&[Color::Red, Color::Black]);
        if let Ok(pos) = Position::from_board(board, turn) {
            return pos;
        }
    }
}

/// Hay quay lại nước cũ và hay chiếu hoặc nhằm vào quân, vì đi đều tay thì hiếm khi lặp.
/// `habit` từ 0 đến 9 là mức hay quay lại.
fn choose(rng: &mut Rng, pos: &Position, legal: &[Move], habit: usize) -> Move {
    let past: Vec<Move> = pos.moves().collect();
    if rng.below(10) < habit {
        for back in [4, 2] {
            if let Some(&old) = past.len().checked_sub(back).map(|i| &past[i]) {
                let mv = if back == 4 {
                    old
                } else {
                    Move::new(old.to(), old.from()).unwrap()
                };
                if legal.contains(&mv) {
                    return mv;
                }
            }
        }
    }
    if rng.below(2) == 0 {
        let checks: Vec<Move> = legal
            .iter()
            .copied()
            .filter(|&mv| {
                let (from, to) = square(mv);
                plain::in_check(&plain::after(pos.board(), from, to), pos.turn().opposite())
            })
            .collect();
        if !checks.is_empty() {
            return rng.pick(&checks);
        }
    }
    rng.pick(legal)
}

fn play(seed: u64, slowest: &mut Duration, ends: &mut Vec<(Ruleset, Reason)>) {
    let mut rng = Rng::new(seed);
    let (ruleset, pace) = RULES[seed as usize % 4];
    let start = match seed / 4 % 4 {
        0 => Position::initial(),
        1 => {
            let pieces = 10 + rng.below(8);
            scattered(&mut rng, pieces)
        }
        _ => {
            let pieces = 2 + rng.below(7);
            scattered(&mut rng, pieces)
        }
    };
    let habit = rng.pick(&[0, 3, 7, 9]);
    let (first, turn) = (*start.board(), start.turn());
    let mut pos = start.clone();
    let mut other = Position::from_board(turned(&first), turn.opposite()).unwrap();
    let mut mirror = Position::from_board(mirrored(&first), turn).unwrap();
    let mut seen = vec![(first, turn)];
    let mut quiet = 0;
    loop {
        let context = || format!("ván {seed}, lượt {}, {}", pos.ply(), pos.fen());
        let legal = pos.legal_moves();
        let mut sorted = legal.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            plain::moves(pos.board(), pos.turn()),
            "{}",
            context()
        );
        let check = plain::in_check(pos.board(), pos.turn());
        assert_eq!(pos.in_check(), check, "{}", context());

        let clock = Instant::now();
        let end = pos.outcome_at(ruleset, pace);
        *slowest = (*slowest).max(clock.elapsed());

        assert_eq!(mirror.outcome_at(ruleset, pace), end, "{}", context());
        // Chỉ CXA 4.3 phân biệt màu: Đỏ luôn là bên phải đổi nước.
        let same = match end {
            Some(end) if end.reason != Reason::EarlyRepetition => Some(swapped(end)),
            other => other,
        };
        assert_eq!(other.outcome_at(ruleset, pace), same, "{}", context());

        let now = seen.last().unwrap();
        let times = seen.iter().filter(|old| *old == now).count();
        assert_eq!(pos.repetitions(), times, "{}", context());
        let loser = |reason| Outcome {
            winner: match pos.turn() {
                Color::Red => Winner::Black,
                Color::Black => Winner::Red,
            },
            reason,
        };
        let draw = |reason| Outcome {
            winner: Winner::Draw,
            reason,
        };
        let plain_end = if legal.is_empty() {
            Some(loser(if check {
                Reason::Checkmate
            } else {
                Reason::NoMoves
            }))
        } else if times >= 3 {
            Some(draw(Reason::Repetition))
        } else if quiet >= 120 {
            Some(draw(Reason::NoCapture))
        } else {
            None
        };
        if ruleset == Ruleset::CasualV1 || legal.is_empty() {
            assert_eq!(end, plain_end, "{}", context());
        }
        if let Some(end) = end {
            ends.push((ruleset, end.reason));
            break;
        }

        let mv = choose(&mut rng, &pos, &legal, habit);
        let (from, to) = square(mv);
        quiet = if pos.board()[to] == 0 { quiet + 1 } else { 0 };
        seen.push((plain::after(pos.board(), from, to), pos.turn().opposite()));
        let before = pos.clone();
        pos.try_make(mv).unwrap();
        let mut back = pos.clone();
        assert_eq!(back.unmake(), Some(mv));
        assert_eq!(back, before);
        other
            .try_make(Move::new(89 - mv.from(), 89 - mv.to()).unwrap())
            .unwrap();
        let flip = |s: u8| s / 9 * 9 + 8 - s % 9;
        mirror
            .try_make(Move::new(flip(mv.from()), flip(mv.to())).unwrap())
            .unwrap();
        assert_eq!((*pos.board(), pos.turn()), *seen.last().unwrap());
    }
    let moves: Vec<Move> = pos.moves().collect();
    assert_eq!(Position::replay(first, turn, &moves).unwrap(), pos);
    let read = Position::from_fen(&pos.fen()).unwrap();
    assert_eq!((read.board(), read.turn()), (pos.board(), pos.turn()));
}

#[test]
fn random_games_agree_with_a_second_set_of_rules() {
    let seeds = games(48);
    let next = AtomicU64::new(seeds.start);
    let results: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = (0..4)
            .map(|_| {
                scope.spawn(|| {
                    let (mut slowest, mut ends) = (Duration::ZERO, Vec::new());
                    loop {
                        let seed = next.fetch_add(1, Ordering::Relaxed);
                        if !seeds.contains(&seed) {
                            return (slowest, ends);
                        }
                        play(seed, &mut slowest, &mut ends);
                    }
                })
            })
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    let slowest = results.iter().map(|r| r.0).max().unwrap();
    let mut ends: Vec<String> = results
        .iter()
        .flat_map(|r| &r.1)
        .map(|(ruleset, reason)| format!("{} {}", ruleset.as_str(), reason.as_str()))
        .collect();
    ends.sort();
    for group in ends.chunk_by(|a, b| a == b) {
        println!("{:>6} {}", group.len(), group[0]);
    }
    println!("xét một thế lâu nhất: {slowest:?}");
}
