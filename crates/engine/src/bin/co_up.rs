//! Đo sức engine cờ úp bằng ván đấu giữa hai bộ số.
//!
//! ```sh
//! cino-co-up match <bên A> <bên B> <nút hoặc 100ms> <số cặp> <đợt>
//! cino-co-up spsa <bên bắt đầu> <tên=đoạn thử,...> <nút> <số cặp> <đợt> <tệp ghi>
//! cino-co-up climb <easy|medium|hard|auto> <số ván> <số lần> <người chơi giả...>
//! ```
//!
//! `spsa` chỉnh nhiều số cùng lúc: mỗi cặp ván đẩy mọi số lệch ngẫu nhiên về hai phía rồi nhích theo bên
//! thắng.
//!
//! `climb` cho mỗi người chơi giả đánh liền nhiều ván với máy tự chỉnh theo họ.
//!
//! Mỗi bên là `-`, `random`, `greedy`, hoặc các số cần đổi như `blur=1,dark=100`. Thêm
//! `nodes=300` để riêng bên đó nghĩ chừng ấy nút, `step=400` để đánh ở nấc sức 4 của máy, `cunning=1` để
//! gài bẫy, `net=<tệp>` để chấm bằng mạng khác, `net=-` để chỉ chấm bằng giá quân, `outside=<tệp>` để ngồi sau một engine ngoài nói UCI, `rush=20` để 20% số nước chỉ nhìn một hai lượt. Mỗi cặp đánh hai ván đổi màu với cùng thứ tự bốc
//! quân, nên vận may chia đều.

use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, ExitCode, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

use dt_engine::{
    CancelToken, Level, Limits,
    co_up::{Knobs, Player, Searcher, View, arena, change, net},
    gentle::{Manner, Scale},
    learn::random,
};
use dt_rules::{Color, Move};

const HASH: usize = 16 << 20;

enum Seat {
    Random(Box<dyn FnMut(usize) -> usize>),
    /// Chỉ nhìn một lượt.
    Greedy(Box<Searcher>),
    Outside(Outside),
    /// Kèm giới hạn riêng, nếu có.
    Engine(Box<Player>, Option<Limits>, Style),
}

/// Một engine ngoài chạy riêng, chỉ dùng để đo. Nó được báo đúng những gì bên nó được biết.
struct Outside {
    path: String,
    child: Child,
    lines: Box<dyn Iterator<Item = String> + Send>,
}

impl Outside {
    fn start(name: &str) -> Result<Self, String> {
        let path = Path::new(name).canonicalize();
        let path = path.map_err(|e| format!("engine ngoài: {e}"))?;
        let mut child = Command::new(&path)
            .current_dir(path.parent().expect("tệp nằm trong thư mục"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("engine ngoài: {e}"))?;
        let output = child.stdout.take().expect("vừa mở");
        let lines = BufReader::new(output).lines().map_while(Result::ok);
        let mut outside = Self {
            path: name.to_owned(),
            child,
            lines: Box::new(lines),
        };
        let hash = HASH >> 20;
        outside.say(&format!("uci\nsetoption name Hash value {hash}\nisready"));
        outside
            .wait("readyok")
            .ok_or("engine ngoài không trả lời")?;
        Ok(outside)
    }

    fn say(&mut self, text: &str) {
        let input = self.child.stdin.as_mut().expect("vừa mở");
        // Nó đã dừng thì lúc đợi trả lời sẽ biết.
        let _ = writeln!(input, "{text}");
    }

    fn wait(&mut self, word: &str) -> Option<String> {
        self.lines.by_ref().find(|line| line.starts_with(word))
    }

    /// Nước đi viết kèm quân vừa lật, rồi tới quân úp bị ăn nếu bên này biết.
    fn think(&mut self, view: &View, limits: Limits) -> Option<Move> {
        let letter = |piece: i8| {
            let letter = b"?kabnrcp"[usize::from(piece.unsigned_abs())] as char;
            if piece > 0 {
                letter.to_ascii_uppercase()
            } else {
                letter
            }
        };
        let mut line = String::from("position startpos moves");
        for (mv, shown, taken) in view.story() {
            line += &format!(" {mv}");
            line.extend([shown, taken].into_iter().flatten().map(letter));
        }
        let limit = match limits.time {
            Some(time) => format!("movetime {}", time.as_millis()),
            None => format!("nodes {}", limits.nodes),
        };
        let mut best = None;
        // Nó tự hỏng giữa chừng thì mở lại và hỏi lần nữa, để ván vẫn đánh tiếp.
        for _ in 0..3 {
            self.say(&format!("{line}\ngo {limit}"));
            best = self.wait("bestmove");
            if best.is_some() {
                break;
            }
            eprintln!("engine ngoài hỏng, mở lại");
            *self = Self::start(&self.path.clone()).ok()?;
        }
        let best = best?;
        let mv = best.split_whitespace().nth(1)?.parse().ok()?;
        let legal = view.legal_moves().contains(&mv);
        if !legal {
            eprintln!("nước không hợp lệ: {best} sau {line}");
        }
        legal.then_some(mv)
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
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
    /// Số nhân bên này được dùng thêm.
    more: usize,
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
        more: 0,
        ..Style::default()
    };
    match side {
        "random" => return Ok(Seat::Random(Box::new(random(seed)))),
        "greedy" => return Ok(Seat::Greedy(Box::new(Searcher::new(HASH)))),
        _ => {}
    }
    if let Some(path) = side.strip_prefix("outside=") {
        return Outside::start(path).map(Seat::Outside);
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
        if word == "net=-" {
            player.use_net(None);
            continue;
        }
        if let Some(path) = word.strip_prefix("net=") {
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let net = net::Net::from_bytes(&bytes).ok_or(format!("{path}: không phải mạng"))?;
            player.use_net(Some(Arc::new(net)));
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
            "threads" => style.more = value as usize - 1,
            _ => {}
        }
        if matches!(name, "step" | "cunning" | "rush" | "threads") {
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
            Seat::Outside(engine) => engine.think(view, limits),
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
                let mut limits = own.unwrap_or(limits);
                limits.threads += style.more;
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

/// `CINO_JOBS` đặt số ván đánh cùng lúc.
fn threads() -> usize {
    let asked = std::env::var("CINO_JOBS").ok().and_then(|n| n.parse().ok());
    asked.unwrap_or_else(|| thread::available_parallelism().map_or(1, usize::from))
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
    let threads = threads();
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

/// Chỉnh các số trong `names` từ `start` bằng ván đấu với chính nó.
fn spsa(
    start: &str,
    names: &str,
    limit: &str,
    steps: &str,
    round: &str,
    log: &str,
) -> Result<(), String> {
    struct Knob<'a> {
        name: &'a str,
        reach: f64,
        low: f64,
        high: f64,
    }
    let limits = limits(limit)?;
    let bad = |e: std::num::ParseIntError| e.to_string();
    let steps: u64 = steps.parse().map_err(bad)?;
    let round: u64 = round.parse().map_err(bad)?;
    let Seat::Engine(first, ..) = seat(start, 0)? else {
        return Err("chỉ chỉnh được engine này".into());
    };
    let (mut knobs, mut at) = (Vec::new(), Vec::new());
    for word in names.split(',') {
        let (name, reach) = word.split_once('=').ok_or("thiếu dấu =")?;
        let range = Knobs::RANGES.iter().find(|r| r.0 == name).ok_or("lạ")?;
        let mut now = first.searcher.knobs;
        at.push(f64::from(*now.get_mut(name).ok_or("lạ")?));
        knobs.push(Knob {
            name,
            reach: reach.parse().map_err(|_| "đoạn thử không phải số")?,
            low: range.1.into(),
            high: range.2.into(),
        });
    }
    let show = |at: &[f64]| {
        let parts = knobs.iter().zip(at);
        let parts = parts.map(|(k, v)| format!("{}={}", k.name, v.round()));
        parts.collect::<Vec<_>>().join(",")
    };
    let begin = show(&at);
    let (state, next) = (Mutex::new(at), AtomicU64::new(0));
    let settle = 0.1 * steps as f64;
    thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| {
                loop {
                    let step = next.fetch_add(1, Ordering::Relaxed);
                    if step >= steps {
                        break;
                    }
                    let mut below = random((round << 24) ^ step ^ 0x5b5a);
                    (0..8).for_each(|_| {
                        below(2);
                    });
                    let flips: Vec<f64> =
                        knobs.iter().map(|_| below(2) as f64 * 2.0 - 1.0).collect();
                    let now = step as f64 + 1.0;
                    let reach = (now / steps as f64).powf(-0.101);
                    let rate = ((now + settle) / (steps as f64 + settle)).powf(-0.602);
                    let at = state.lock().expect("không luồng nào lỗi").clone();
                    let sides = [1.0, -1.0].map(|side| {
                        let parts = knobs.iter().zip(&at).zip(&flips);
                        let parts = parts.map(|((knob, value), flip)| {
                            let value = value + side * flip * reach * knob.reach;
                            // Làm tròn ngẫu nhiên để số có bước nhỏ vẫn có tác dụng.
                            let value = (value + below(1_000) as f64 / 1_000.0).floor();
                            format!(",{}={}", knob.name, value.clamp(knob.low, knob.high))
                        });
                        start.to_owned() + &parts.collect::<String>()
                    });
                    let mut points = 0;
                    for ours in [Color::Red, Color::Black] {
                        let mut seats =
                            [0, 1].map(|i| seat(&sides[i], step).expect("đã thử tên và số"));
                        let end = arena::play(round * 1_000_000 + step, 4, |turn, view| {
                            seats[usize::from(turn != ours)].think(view, limits)
                        });
                        points += if ours == Color::Red {
                            end.points
                        } else {
                            2 - end.points
                        };
                    }
                    let gain = f64::from(points) - 2.0;
                    let mut state = state.lock().expect("không luồng nào lỗi");
                    for ((knob, value), flip) in knobs.iter().zip(state.iter_mut()).zip(&flips) {
                        // Ở cuối đợt, mỗi nửa điểm nhích một phần bốn mươi đoạn thử.
                        let by = gain * flip * rate / reach * knob.reach * 0.025;
                        *value = (*value + by).clamp(knob.low, knob.high);
                    }
                    if (step + 1).is_multiple_of(250) {
                        let line = format!("{} {}\n", step + 1, show(&state));
                        let file = std::fs::OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(log);
                        let wrote = file.and_then(|mut file| file.write_all(line.as_bytes()));
                        if let Err(error) = wrote {
                            eprintln!("không ghi được {log}: {error}");
                        }
                    }
                }
            });
        }
    });
    let at = state.into_inner().expect("không luồng nào lỗi");
    println!("từ  {begin}\ntới {}", show(&at));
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
        let threads = threads();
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
                                more: 0,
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
        ["spsa", start, names, limit, steps, round, log] => {
            spsa(start, names, limit, steps, round, log)
        }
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
