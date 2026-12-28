//! Đo sức engine cờ úp bằng ván đấu giữa hai bộ số.
//!
//! ```sh
//! cino-co-up match <bên A> <bên B> <nút hoặc 100ms> <số cặp> <đợt>
//! ```
//!
//! Mỗi bên là `-`, `random`, `greedy`, hoặc các số cần đổi như `blur=1,dark=100`. Thêm
//! `nodes=300` để riêng bên đó nghĩ chừng ấy nút. Mỗi cặp đánh hai ván đổi màu với cùng thứ tự bốc
//! quân, nên vận may chia đều.

use std::{
    process::ExitCode,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use dt_engine::{
    CancelToken, Limits,
    co_up::{Searcher, View, arena, change},
    learn::random,
};
use dt_rules::{Color, Move};

const HASH: usize = 16 << 20;

enum Seat {
    Random(Box<dyn FnMut(usize) -> usize>),
    /// Chỉ nhìn một lượt.
    Greedy(Box<Searcher>),
    /// Kèm giới hạn riêng, nếu có.
    Engine(Box<Searcher>, Option<Limits>),
}

fn seat(side: &str, seed: u64) -> Result<Seat, String> {
    let mut searcher = Box::new(Searcher::new(HASH));
    match side {
        "random" => return Ok(Seat::Random(Box::new(random(seed)))),
        "greedy" => return Ok(Seat::Greedy(searcher)),
        "-" => return Ok(Seat::Engine(searcher, None)),
        _ => {}
    }
    let mut own = None;
    for word in side.split(',') {
        if let Some(nodes) = word.strip_prefix("nodes=") {
            own = Some(limits(nodes)?);
            continue;
        }
        let (name, value) = word
            .split_once('=')
            .ok_or(format!("thiếu dấu = ở {word}"))?;
        let value = value
            .parse()
            .map_err(|_| format!("không phải số: {word}"))?;
        if !change(&mut searcher.knobs, &mut searcher.weights, name, value) {
            return Err(format!("không có số tên {name}"));
        }
    }
    Ok(Seat::Engine(searcher, own))
}

impl Seat {
    fn think(&mut self, view: &View, limits: Limits) -> Option<Move> {
        let cancel = CancelToken::default();
        match self {
            Seat::Random(below) => {
                let moves = view.legal_moves();
                Some(moves[below(moves.len())])
            }
            Seat::Greedy(searcher) => {
                let limits = Limits {
                    depth: 1,
                    ..Limits::default()
                };
                searcher
                    .search(view, limits, &cancel, |_| {})
                    .map(|best| best.mv)
            }
            Seat::Engine(searcher, own) => searcher
                .search(view, own.unwrap_or(limits), &cancel, |_| {})
                .map(|best| best.mv),
        }
    }
}

fn limits(text: &str) -> Result<Limits, String> {
    let bad = |_| format!("giới hạn lạ: {text}");
    Ok(match text.strip_suffix("ms") {
        Some(ms) => Limits {
            time: Some(Duration::from_millis(ms.parse().map_err(bad)?)),
            ..Limits::default()
        },
        None => Limits {
            nodes: text.parse().map_err(bad)?,
            ..Limits::default()
        },
    })
}

fn compare(a: &str, b: &str, limit: &str, pairs: &str, round: &str) -> Result<(), String> {
    let limits = limits(limit)?;
    let number = |text: &str| {
        text.parse::<u64>()
            .map_err(|_| format!("không phải số: {text}"))
    };
    let (pairs, round) = (number(pairs)?, number(round)?);
    // Viết sai tên thì báo ngay, không đợi tới giữa trận.
    seat(a, 0)?;
    seat(b, 0)?;
    let next = AtomicU64::new(0);
    let games = Mutex::new(Vec::new());
    let threads = thread::available_parallelism().map_or(1, usize::from);
    thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let pair = next.fetch_add(1, Ordering::Relaxed);
                    if pair >= pairs {
                        break;
                    }
                    let seed = round * 1_000_000 + pair;
                    let mut points = 0;
                    let mut plies = 0;
                    for ours in [Color::Red, Color::Black] {
                        let mut seats = [a, b].map(|side| seat(side, seed).expect("đã thử"));
                        let end = arena::play(seed, 4, |turn, view| {
                            seats[usize::from(turn != ours)].think(view, limits)
                        });
                        points += if ours == Color::Red {
                            end.points
                        } else {
                            2 - end.points
                        };
                        plies += end.plies;
                    }
                    games
                        .lock()
                        .expect("không luồng nào lỗi")
                        .push((points, plies));
                }
            });
        }
    });
    let games = games.into_inner().expect("không luồng nào lỗi");
    let count = games.len() as f64;
    let scores: Vec<f64> = games.iter().map(|g| f64::from(g.0) / 4.0).collect();
    let mean = scores.iter().sum::<f64>() / count;
    let var = scores.iter().map(|s| (s - mean).powi(2)).sum::<f64>() / count;
    let error = 1.96 * (var / count).sqrt();
    let elo = |p: f64| -400.0 * (1.0 / p.clamp(0.001, 0.999) - 1.0).log10();
    let mut kinds = [0; 5];
    games.iter().for_each(|g| kinds[usize::from(g.0)] += 1);
    let plies = games.iter().map(|g| g.1).sum::<usize>() as f64 / count / 2.0;
    println!(
        "{} ván {kinds:?}, {:.1}% ± {:.1}, Elo {:+.0} ({:+.0} tới {:+.0}), {plies:.0} lượt mỗi ván: {a} gặp {b}",
        2 * games.len(),
        mean * 100.0,
        error * 100.0,
        elo(mean),
        elo(mean - error),
        elo(mean + error),
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["match", a, b, limit, pairs, round] => compare(a, b, limit, pairs, round),
        _ => Err("cách dùng: cino-co-up match <A> <B> <giới hạn> <số cặp> <đợt>".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}
