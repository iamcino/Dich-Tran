//! Thước đo chung: mọi engine, của mình hay ngoài, chạy ở tiến trình riêng qua UCI, cùng số nhân, cùng thời
//! gian, cùng bảng nhớ, cùng bộ khai cuộc đánh hai ván đổi màu. Trọng tài ở đây xử hết ván theo luật.

use std::{
    collections::BTreeMap,
    fs,
    io::Write,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{Duration, Instant},
};

use dt_engine::learn::opening;
use dt_rules::{Color, Move, Pace, Position, Ruleset, Terms, Winner};

use crate::{
    Result, cores, everywhere,
    uci::{Teacher, Uci},
};

/// Hết chừng này lượt mà chưa xong thì tính hòa, như `duel`.
const LONGEST: usize = 300;

/// In `count` khai cuộc để ghi ra một tệp dùng mãi, vì cách chọn khai cuộc có thể đổi theo engine.
pub fn starts(count: &str, seed: &str) -> Result<()> {
    let (count, seed): (u64, u64) = (count.parse()?, seed.parse()?);
    for i in 0..count {
        println!("{}", opening((1 << 46) + seed + i, 8, crate::terms()).fen());
    }
    Ok(())
}

/// `fairy=<tệp>`, `pikafish=<tệp>`, hoặc `cino=<tệp chạy cino-uci>`. Thêm `?Hash=256&Threads=3` để thử một
/// cấu hình khác; dòng có phần này không thuộc thước đo chung.
struct Entry<'a> {
    kind: Teacher,
    path: &'a Path,
    extra: &'a str,
}

impl<'a> Entry<'a> {
    fn parse(text: &'a str) -> Result<Self> {
        let (kind, path) = text.split_once('=').ok_or("bên nào cũng là <loại>=<tệp>")?;
        let kind = match kind {
            "cino" => Teacher::Cino,
            other => crate::teacher(other)?,
        };
        let (path, extra) = path.split_once('?').unwrap_or((path, ""));
        let path = Path::new(path);
        Ok(Self { kind, path, extra })
    }

    fn seat(&self, threads: usize, hash: usize, rules: Ruleset) -> Result<Uci> {
        let made = || {
            let mut uci = Uci::start_with(self.kind, self.path, hash)?;
            uci.say(&format!("setoption name Threads value {threads}"))?;
            if self.kind == Teacher::Cino {
                uci.say(&format!("setoption name Ruleset value {}", rules.as_str()))?;
            }
            for (name, value) in self.extra.split('&').filter_map(|o| o.split_once('=')) {
                uci.say(&format!("setoption name {name} value {value}"))?;
            }
            Ok::<_, Box<dyn std::error::Error>>(uci)
        };
        made().map_err(|e| e.to_string().into())
    }
}

/// Giờ đã dùng và số nước, để thấy hai bên có thật sự ngang nhau không.
#[derive(Default)]
struct Totals {
    results: [u32; 3],
    ends: BTreeMap<(usize, String), u32>,
    spent: [Duration; 2],
    moves: [u32; 2],
    depths: [u64; 2],
}

/// `limit` như `100ms`, `1000ms@wxf`, hay `20000@wxf` để tính theo số nút. Kết quả nhìn từ bên `ours`. `log` nhận từng ván, cùng dạng với `duel`
/// nhưng không ghi điểm của bên nào.
pub fn run(
    limit: &str,
    threads: &str,
    hash: &str,
    file: &str,
    ours: &str,
    theirs: &str,
    log: Option<&str>,
) -> Result<()> {
    let log = log.map(fs::File::create_new).transpose()?.map(Mutex::new);
    let (time, rules) = match limit.strip_suffix("@wxf") {
        Some(time) => (time, Ruleset::Wxf2018),
        None => (limit, Ruleset::CasualV1),
    };
    let pace = match time.strip_suffix("ms") {
        Some(time) => format!("movetime {}", time.parse::<u64>()?),
        None => format!("nodes {}", time.parse::<u64>()?),
    };
    let terms = Terms::new(rules, Pace::Standard);
    let (threads, hash): (usize, usize) = (threads.parse()?, hash.parse()?);
    let text = fs::read_to_string(file)?;
    let starts: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
    let entries = [Entry::parse(ours)?, Entry::parse(theirs)?];
    let tables = (cores() / threads).max(1);
    // Đánh lại từ các chỗ ngoặt: mỗi thế một ván, bên mình là bên đến lượt.
    let one_seat = std::env::var_os("MOT_GHE").is_some();
    let (next, totals) = (AtomicUsize::new(0), Mutex::new(Totals::default()));
    everywhere(|table| {
        if table >= tables {
            return Ok(());
        }
        let mut seats = [
            entries[0].seat(threads, hash, rules)?,
            entries[1].seat(threads, hash, rules)?,
        ];
        loop {
            let game = next.fetch_add(1, Ordering::Relaxed);
            let Some(fen) = starts.get(if one_seat { game } else { game / 2 }) else {
                return Ok(());
            };
            for seat in &mut seats {
                seat.new_game().map_err(|e| e.to_string())?;
            }
            let mut pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
            let red = match one_seat {
                true => usize::from(pos.turn() == Color::Black),
                false => game % 2,
            };
            let mut got = Totals::default();
            let mut story = String::new();
            let (points, reason) = loop {
                if let Some(end) = pos.outcome_under(terms) {
                    let ours = if red == 0 { Color::Red } else { Color::Black };
                    let points = match (end.winner, ours) {
                        (Winner::Draw, _) => 1,
                        (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 2,
                        _ => 0,
                    };
                    break (points, format!("{:?}", end.reason));
                }
                if pos.ply() >= LONGEST {
                    break (1, "TooLong".to_owned());
                }
                let who = if pos.turn() == Color::Red {
                    red
                } else {
                    1 - red
                };
                let moves: Vec<Move> = pos.moves().collect();
                let started = Instant::now();
                let answer = seats[who]
                    .think(fen, &moves, &pace)
                    .map_err(|e| e.to_string())?;
                got.spent[who] += started.elapsed();
                got.moves[who] += 1;
                got.depths[who] += u64::from(answer.depth);
                pos.try_make(answer.mv).map_err(|e| e.to_string())?;
                story += &format!("{}/0/{} ", answer.mv, answer.depth);
            };
            if let Some(log) = &log {
                let mut log = log.lock().map_err(|_| "một luồng bị lỗi")?;
                let side = ["Red", "Black"][red];
                writeln!(log, "{game}\t{side}\t{points}\t{fen}\t{reason}\t{story}")?;
            }
            let mut all = totals.lock().map_err(|_| "một luồng bị lỗi")?;
            all.results[points] += 1;
            *all.ends.entry((points, reason)).or_default() += 1;
            for who in 0..2 {
                all.spent[who] += got.spent[who];
                all.moves[who] += got.moves[who];
                all.depths[who] += got.depths[who];
            }
        }
    })?;
    let all = totals.into_inner().map_err(|_| "một luồng bị lỗi")?;
    let [lost, drawn, won] = all.results;
    let each = |who: usize| {
        let moves = all.moves[who].max(1);
        (
            all.spent[who].as_secs_f64() * 1_000.0 / f64::from(moves),
            all.depths[who] as f64 / f64::from(moves),
        )
    };
    let ((ms, depth), (their_ms, their_depth)) = (each(0), each(1));
    println!(
        "{ours} gặp {theirs}, {limit}, {threads} nhân, {hash} MB: thắng {won}, hòa {drawn}, thua {lost}; mỗi nước {ms:.0} và {their_ms:.0} ms, sâu {depth:.1} và {their_depth:.1}"
    );
    for ((points, reason), count) in all.ends {
        println!(
            "  {} vì {reason}: {count}",
            ["thua", "hòa", "thắng"][points]
        );
    }
    Ok(())
}
