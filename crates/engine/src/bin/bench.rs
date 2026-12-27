//! `cino-engine-bench`: đo engine không cần giao diện, in JSON ra stdout.
//!
//! ```text
//! cino-engine-bench speed  [mili giây...]          mặc định 100 500 2000
//! cino-engine-bench cancel [số lần]                mặc định 100
//! cino-engine-bench ablate [độ sâu]                mặc định 5
//! cino-engine-bench match  <mức A> <mức B> [cặp ván]  mặc định 10
//! ```

use std::{
    error::Error,
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, EVAL_VERSION, Engine, EngineJob, Finish, Level, Limits, MODEL, Options, Searcher,
    evaluate,
};
use dt_protocol::{EngineEvent, EngineRequest, Id, Snapshot};
use dt_rules::{Color, Pace, Position, Ruleset, Terms, Winner};
use serde_json::{Value, json};

const TABLE: usize = 64 << 20;
/// Ván tự đấu dài hơn số lượt này thì tính hòa.
const LONGEST_GAME: usize = 300;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["speed"] => speed(&[100, 500, 2_000]),
        ["speed", times @ ..] => numbers(times).and_then(|times| speed(&times)),
        ["cancel"] => cancel(100),
        ["cancel", n] => numbers(&[n]).and_then(|n| cancel(n[0].max(1))),
        ["ablate"] => ablate(5),
        ["ablate", n] => numbers(&[n]).and_then(|n| ablate(n[0].clamp(1, 20) as u32)),
        ["match", a, b] => play_match(a, b, 10),
        ["match", a, b, n] => numbers(&[n]).and_then(|n| play_match(a, b, n[0])),
        _ => {
            eprintln!("cách dùng: cino-engine-bench speed|cancel|ablate|match, xem README");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(value) => {
            println!("{value:#}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("cino-engine-bench: {e}");
            ExitCode::FAILURE
        }
    }
}

fn numbers(words: &[&str]) -> Result<Vec<u64>> {
    words
        .iter()
        .map(|w| w.parse().map_err(|_| format!("{w:?} không phải số").into()))
        .collect()
}

fn positions() -> Result<Vec<(String, Position)>> {
    let list: Vec<(String, String)> =
        serde_json::from_str(include_str!("../../fixtures/positions.json"))?;
    list.into_iter()
        .map(|(name, fen)| Ok((name, Position::from_fen(&fen)?)))
        .collect()
}

fn terms() -> Terms {
    Terms::new(Ruleset::CasualV1, Pace::Standard)
}

/// Những gì cần biết để không so nhầm số đo giữa hai máy hay hai bản.
fn machine() -> Value {
    let cpu = std::fs::read_to_string("/proc/cpuinfo")
        .ok()
        .and_then(|text| {
            let line = text.lines().find(|l| l.starts_with("model name"))?;
            Some(line.split_once(':')?.1.trim().to_owned())
        })
        .or_else(|| std::env::var("PROCESSOR_IDENTIFIER").ok());
    let commit = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .output()
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).trim().to_owned());
    json!({
        "os": std::env::consts::OS,
        "arch": std::env::consts::ARCH,
        "cpu": cpu,
        "release": !cfg!(debug_assertions),
        "commit": commit,
        "model": MODEL,
        "eval_version": EVAL_VERSION,
        "threads": 1,
    })
}

/// RAM cao nhất của cả tiến trình, chỉ đọc được trên Linux.
fn peak_ram() -> Option<u64> {
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = text.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

fn speed(times: &[u64]) -> Result<Value> {
    let mut searcher = Searcher::new(TABLE);
    let mut runs = Vec::new();
    for &ms in times {
        let limits = Limits {
            time: Some(Duration::from_millis(ms)),
            ..Limits::default()
        };
        let (mut nodes, mut busy, mut depths) = (0, Duration::ZERO, Vec::new());
        let mut lines = Vec::new();
        for (name, pos) in positions()? {
            let started = Instant::now();
            let finish = searcher.search(
                &pos,
                terms(),
                limits,
                Options::default(),
                &CancelToken::default(),
                |_| {},
            );
            let wall = started.elapsed();
            let Finish::Best { mv, report } = finish else {
                return Err(format!("{name}: {finish:?}").into());
            };
            nodes += report.nodes;
            busy += wall;
            depths.push(report.depth);
            lines.push(json!({
                "position": name,
                "fen": pos.fen(),
                "move": mv.to_string(),
                "score": report.score(pos.turn()),
                "depth": report.depth,
                "nodes": report.nodes,
                "elapsed_ms": wall.as_secs_f64() * 1e3,
                "pv": report.pv.iter().map(|m| m.to_string()).collect::<Vec<_>>(),
            }));
        }
        depths.sort_unstable();
        runs.push(json!({
            "limit_ms": ms,
            "nodes": nodes,
            "nodes_per_second": (nodes as f64 / busy.as_secs_f64()).round(),
            "median_depth": depths[depths.len() / 2],
            "positions": lines,
        }));
    }
    Ok(json!({
        "machine": machine(),
        "table_bytes": searcher.table_bytes(),
        "peak_ram_bytes": peak_ram(),
        "runs": runs,
    }))
}

/// Đo từ lúc gọi `cancel` đến lúc nhận `cancelled`, qua đúng đường mà desktop dùng.
fn cancel(count: u64) -> Result<Value> {
    let engine = Engine::start(TABLE)?;
    let positions = positions()?;
    let mut times = Vec::new();
    for i in 0..count {
        let (_, pos) = &positions[i as usize % positions.len()];
        let search_id = Id::try_from(format!("c{i}"))?;
        let job = EngineJob {
            request: request(pos, search_id.clone())?,
            terms: terms(),
            cancel: CancelToken::default(),
        };
        let (events, inbox) = mpsc::channel();
        engine.search(job, move |event| {
            let _ = events.send(event);
        })?;
        thread::sleep(Duration::from_millis(5 + i * 7 % 60));
        let asked = Instant::now();
        engine.cancel(&search_id);
        let last = inbox.iter().last();
        let took = asked.elapsed();
        // Thế có chiếu hết ngắn thì có thể đã tìm xong trước khi bị hủy.
        if matches!(last, Some(EngineEvent::Cancelled { .. })) {
            times.push(took.as_secs_f64() * 1e3);
        }
    }
    times.sort_by(f64::total_cmp);
    let at = |share: f64| times[((times.len() - 1) as f64 * share).round() as usize];
    if times.is_empty() {
        return Err("không lần tìm nào bị hủy".into());
    }
    Ok(json!({
        "machine": machine(),
        "cancelled": times.len(),
        "p50_ms": at(0.5),
        "p95_ms": at(0.95),
        "max_ms": at(1.0),
    }))
}

fn request(pos: &Position, search_id: Id) -> Result<EngineRequest> {
    let turn = pos.turn().as_str();
    let state = json!({
        "v": 1, "match_id": "bench", "rev": 0, "ply": 0, "status": "active",
        "turn": turn, "board": pos.board().to_vec(), "history": [], "legal": [],
        "check": pos.in_check(), "ruleset": "casual-v1",
        "initial_board": pos.board().to_vec(), "initial_turn": turn,
    });
    let state = Snapshot::decode(state.to_string().as_bytes())?;
    Ok(serde_json::from_value(json!({
        "op": "search", "search_id": search_id, "match_id": "bench", "rev": 0,
        "state": state, "model": MODEL,
        "limits": { "time_ms": 60_000, "nodes": u64::MAX, "threads": 1 },
    }))?)
}

/// Cùng độ sâu, tắt lần lượt từng tối ưu.
fn ablate(depth: u32) -> Result<Value> {
    let all = Options::default();
    let variants = [
        ("đủ", all),
        (
            "không sắp nước",
            Options {
                ordering: false,
                ..all
            },
        ),
        (
            "không bảng chuyển vị",
            Options {
                table: false,
                ..all
            },
        ),
        (
            "không PVS và LMR",
            Options {
                pvs: false,
                reductions: false,
                ..all
            },
        ),
        (
            "không LMR",
            Options {
                reductions: false,
                ..all
            },
        ),
        (
            "không futility",
            Options {
                futility: false,
                ..all
            },
        ),
        (
            "không quiescence",
            Options {
                quiescence: false,
                ..all
            },
        ),
        (
            "không tìm thêm khi bị chiếu",
            Options {
                check_extension: false,
                ..all
            },
        ),
    ];
    let positions = positions()?;
    let limits = Limits {
        depth,
        ..Limits::default()
    };
    let mut rows = Vec::new();
    let mut baseline = Vec::new();
    for (name, options) in variants {
        let (mut nodes, mut moves) = (0, Vec::new());
        let started = Instant::now();
        for (_, pos) in &positions {
            let cancel = CancelToken::default();
            let finish =
                Searcher::new(TABLE).search(pos, terms(), limits, options, &cancel, |_| {});
            if let Finish::Best { mv, report } = finish {
                nodes += report.nodes;
                moves.push(mv);
            }
        }
        if baseline.is_empty() {
            baseline.clone_from(&moves);
        }
        let same = moves.iter().zip(&baseline).filter(|(a, b)| a == b).count();
        rows.push(json!({
            "variant": name,
            "nodes": nodes,
            "elapsed_ms": started.elapsed().as_millis() as u64,
            "same_move": format!("{same}/{}", moves.len()),
        }));
    }
    Ok(json!({ "machine": machine(), "depth": depth, "variants": rows }))
}

/// `easy`, `medium`, `hard`, hoặc số nút mỗi nước.
fn strength(word: &str) -> Result<Limits> {
    if let Some(level) = Level::ALL.into_iter().find(|l| l.as_str() == word) {
        // Chỉ giữ giới hạn nút để ván đấu lặp lại được trên máy khác.
        return Ok(Limits {
            time: None,
            ..level.limits()
        });
    }
    Ok(Limits {
        nodes: numbers(&[word])?[0],
        ..Limits::default()
    })
}

/// Mỗi khai cuộc ngẫu nhiên đấu hai ván đổi màu.
fn play_match(a: &str, b: &str, pairs: u64) -> Result<Value> {
    let limits = [strength(a)?, strength(b)?];
    let workers = thread::available_parallelism().map_or(1, usize::from) as u64;
    let results: Vec<[Option<bool>; 2]> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                scope.spawn(move || {
                    let mut players = [Searcher::new(16 << 20), Searcher::new(16 << 20)];
                    (w..pairs)
                        .step_by(workers as usize)
                        .map(|seed| [0, 1].map(|red| duel(&mut players, limits, seed, red)))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("luồng đấu không được lỗi"))
            .collect()
    });
    let all = || results.iter().flatten();
    let count = |want| all().filter(|&&r| r == want).count();
    let (wins, losses, draws) = (count(Some(true)), count(Some(false)), count(None));
    Ok(json!({
        "machine": machine(),
        "a": a, "b": b,
        "games": wins + losses + draws,
        "a_wins": wins, "draws": draws, "b_wins": losses,
        "a_score": (wins as f64 + draws as f64 / 2.0) / (wins + losses + draws).max(1) as f64,
    }))
}

/// `Some(true)` khi người chơi 0 thắng. `red` là người cầm Đỏ.
fn duel(players: &mut [Searcher; 2], limits: [Limits; 2], seed: u64, red: usize) -> Option<bool> {
    let mut pos = opening(seed);
    while pos.ply() < LONGEST_GAME {
        if let Some(end) = pos.outcome_under(terms()) {
            return match end.winner {
                Winner::Draw => None,
                Winner::Red => Some(red == 0),
                Winner::Black => Some(red == 1),
            };
        }
        let who = if pos.turn() == Color::Red {
            red
        } else {
            1 - red
        };
        let cancel = CancelToken::default();
        let options = Options::default();
        match players[who].search(&pos, terms(), limits[who], options, &cancel, |_| {}) {
            Finish::Best { mv, .. } => pos.try_make(mv).expect("engine đi đúng luật"),
            finish => unreachable!("{finish:?}"),
        }
    }
    None
}

/// Sáu lượt ngẫu nhiên mà không bên nào mất quân trắng.
fn opening(seed: u64) -> Position {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut below = |n: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    };
    let mut judge = Searcher::new(1 << 20);
    loop {
        let mut pos = Position::initial();
        for _ in 0..6 {
            let moves = pos.legal_moves();
            pos.make(moves[below(moves.len())]);
        }
        let limits = Limits {
            depth: 3,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        let finish = judge.search(&pos, terms(), limits, Options::default(), &cancel, |_| {});
        if let Finish::Best { report, .. } = finish
            && report.value.abs() < 80
            && evaluate(&pos).abs() < 80
        {
            return pos;
        }
    }
}
