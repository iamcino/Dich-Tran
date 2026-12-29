//! Đo sức engine cờ úp bằng ván đấu giữa hai bộ số.
//!
//! ```sh
//! cino-co-up match <bên A> <bên B> <nút hoặc 100ms> <số cặp> <đợt>
//! cino-co-up climb <easy|medium|hard|auto> <số ván> <số lần> <người chơi giả...>
//! ```
//!
//! `climb` cho mỗi người chơi giả đánh liền nhiều ván với máy tự chỉnh theo họ.
//!
//! Mỗi bên là `-`, `random`, `greedy`, hoặc các số cần đổi như `blur=1,dark=100`. Thêm
//! `nodes=300` để riêng bên đó nghĩ chừng ấy nút, `step=400` để đánh ở nấc sức 4 của máy, `cunning=1` để
//! gài bẫy, `rush=20` để 20% số nước chỉ nhìn một hai lượt. Mỗi cặp đánh hai ván đổi màu với cùng thứ tự bốc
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
    CancelToken, Level, Limits,
    co_up::{Player, Searcher, View, arena, change},
    gentle::{Manner, Scale},
    learn::random,
};
use dt_rules::{Color, Move};

const HASH: usize = 16 << 20;

enum Seat {
    Random(Box<dyn FnMut(usize) -> usize>),
    /// Chỉ nhìn một lượt.
    Greedy(Box<Searcher>),
    /// Kèm giới hạn riêng, nếu có.
    Engine(Box<Player>, Option<Limits>, Style),
}

/// Cách ngồi đánh của một bên.
#[derive(Clone, Copy, Default)]
struct Style {
    manner: Option<Manner>,
    cunning: bool,
    /// Phần trăm số nước đi vội.
    rush: u64,
    /// Số riêng của ván.
    game: u64,
}

impl Style {
    fn luck(self, view: &View) -> u64 {
        let mut seed = (self.game << 12 | view.plies() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        seed = (seed ^ seed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        (seed ^ seed >> 32) >> 8
    }
}

fn seat(side: &str, seed: u64) -> Result<Seat, String> {
    let mut style = Style {
        game: seed,
        ..Style::default()
    };
    match side {
        "random" => return Ok(Seat::Random(Box::new(random(seed)))),
        "greedy" => return Ok(Seat::Greedy(Box::new(Searcher::new(HASH)))),
        _ => {}
    }
    let mut player = Box::new(Player::new(HASH));
    if side == "-" {
        return Ok(Seat::Engine(player, None, style));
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
        match name {
            "step" => style.manner = Some(Manner::at(value as u32)),
            "cunning" => style.cunning = value != 0,
            "rush" => style.rush = value as u64,
            _ => {}
        }
        if matches!(name, "step" | "cunning" | "rush") {
            continue;
        }
        let searcher = &mut player.searcher;
        if !change(&mut searcher.knobs, &mut searcher.weights, name, value) {
            return Err(format!("không có số tên {name}"));
        }
    }
    Ok(Seat::Engine(player, own, style))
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
            Seat::Engine(player, own, style) => {
                let limits = own.unwrap_or(limits);
                let luck = style.luck(view);
                let best = match style.manner {
                    Some(manner) => player.gentle(view, manner, limits, luck, &cancel, |_| {}),
                    None if style.cunning => {
                        player.cunning(view, limits, style.game, &cancel, |_| {})
                    }
                    None if luck % 100 < style.rush => {
                        let glance = Limits {
                            depth: 1 + (luck / 100 % 2) as u32,
                            ..Limits::default()
                        };
                        player.searcher.search(view, glance, &cancel, |_| {})
                    }
                    None => player.searcher.search(view, limits, &cancel, |_| {}),
                };
                best.map(|best| best.mv)
            }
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
    // Thắng, hòa, thua của bên A.
    let ends = [const { AtomicU64::new(0) }; 3];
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
                        let got = if ours == Color::Red {
                            end.points
                        } else {
                            2 - end.points
                        };
                        points += got;
                        ends[2 - usize::from(got)].fetch_add(1, Ordering::Relaxed);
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
    let [won, drawn, lost] = ends.map(AtomicU64::into_inner);
    println!(
        "{} ván {won}-{drawn}-{lost} {kinds:?}, {:.1}% ± {:.1}, Elo {:+.0} ({:+.0} tới {:+.0}), {plies:.0} lượt mỗi ván: {a} gặp {b}",
        2 * games.len(),
        mean * 100.0,
        error * 100.0,
        elo(mean),
        elo(mean - error),
        elo(mean + error),
    );
    Ok(())
}

/// Mỗi người chơi giả đánh `games` ván liền với máy tự chỉnh, làm lại `copies` lần. Máy bắt đầu mà
/// chưa biết gì về họ.
fn climb(level: &str, games: &str, copies: &str, players: &[&str]) -> Result<(), String> {
    let level = Level::ALL.into_iter().find(|l| l.as_str() == level);
    let level = level.ok_or("không có mức này")?;
    let bad = |e: std::num::ParseIntError| e.to_string();
    let (games, copies): (u64, u64) = (games.parse().map_err(bad)?, copies.parse().map_err(bad)?);
    let limits = Limits {
        nodes: 200_000,
        ..Limits::default()
    };
    println!("người chơi | ván 1–5 | 6–10 | 11–20 | 21 về sau: thắng-hòa-thua | điểm cuối | dài");
    for (number, player) in players.iter().enumerate() {
        seat(player, 0)?;
        let next = AtomicU64::new(0);
        let runs = Mutex::new(Vec::<(Vec<u8>, usize, i32)>::new());
        let threads = thread::available_parallelism().map_or(1, usize::from);
        thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    loop {
                        let copy = next.fetch_add(1, Ordering::Relaxed);
                        if copy >= copies {
                            break;
                        }
                        let mut rating = Scale::CO_UP.newcomer();
                        let (mut halves, mut plies) = (Vec::new(), 0);
                        for game in 0..games {
                            let scale = Scale::CO_UP;
                            let machine = scale.machine(level, rating);
                            let seed = (number as u64 + 1) * 10_000_000 + copy * 10_000 + game;
                            let mut them = seat(player, seed).expect("đã thử");
                            let style = Style {
                                manner: scale.manner(machine),
                                cunning: true,
                                rush: 0,
                                game: seed,
                            };
                            let mut us = Seat::Engine(Box::new(Player::new(4 << 20)), None, style);
                            let ours = [Color::Red, Color::Black][(game % 2) as usize];
                            let end = arena::play(seed, 0, |turn, view| {
                                let seat = if turn == ours { &mut us } else { &mut them };
                                seat.think(view, limits)
                            });
                            let half = if ours == Color::Red {
                                2 - end.points
                            } else {
                                end.points
                            };
                            rating = rating.after(machine, u32::from(half));
                            halves.push(half);
                            plies += end.plies;
                        }
                        let run = (halves, plies, rating.points());
                        runs.lock().expect("không luồng nào lỗi").push(run);
                    }
                });
            }
        });
        let runs = runs.into_inner().expect("không luồng nào lỗi");
        let part = |from: usize, to: usize| {
            let halves = runs
                .iter()
                .flat_map(|run| run.0.iter().skip(from).take(to - from));
            let halves: Vec<u32> = halves.map(|&half| u32::from(half)).collect();
            halves.iter().sum::<u32>() as f64 * 50.0 / halves.len().max(1) as f64
        };
        let late = |want: u8| {
            let late = runs.iter().flat_map(|run| run.0.iter().skip(20));
            late.filter(|&&half| half == want).count()
        };
        let count = runs.len().max(1) as f64;
        println!(
            "{player} | {:.0}% | {:.0}% | {:.0}% | {:.0}%: {}-{}-{} | {:.0} | {:.0}",
            part(0, 5),
            part(5, 10),
            part(10, 20),
            part(20, games as usize),
            late(2),
            late(1),
            late(0),
            runs.iter().map(|run| f64::from(run.2)).sum::<f64>() / count,
            runs.iter().map(|run| run.1 as f64).sum::<f64>() / count / games.max(1) as f64,
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        ["match", a, b, limit, pairs, round] => compare(a, b, limit, pairs, round),
        ["climb", level, games, copies, ref players @ ..] if !players.is_empty() => {
            climb(level, games, copies, players)
        }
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
