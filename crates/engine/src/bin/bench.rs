//! `cino-engine-bench`: đo engine không cần giao diện, in JSON ra stdout.
//!
//! ```text
//! cino-engine-bench speed  [mili giây...]          mặc định 100 500 2000
//! cino-engine-bench cancel [số lần]                mặc định 100
//! cino-engine-bench ablate [độ sâu]                mặc định 5
//! cino-engine-bench levels                         ba mức với giới hạn thật
//! cino-engine-bench match  <A> <B> [cặp ván]       mặc định 10, A và B là mức chơi,
//!                                                  số nút, depth:N hoặc random. Mức Khó dùng bản đã học
//! cino-engine-bench review <A> <B> [cặp ván] [nút]  mặc định 4 và 100000: cho A đấu B rồi
//!                                                  phân tích, để cân thang điểm nước đi
//! ```

use std::{
    error::Error,
    process::ExitCode,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, EVAL_VERSION, Engine, EngineJob, Finish, Level, Limits, MODEL, Model, Options,
    REVIEW_VERSION, Searcher, Tune, evaluate,
    learn::{Match, compare},
    review,
    scoring::{SCORING_VERSION, loss},
};
use dt_protocol::{
    EngineEvent, EngineRequest, Id, Score, Side, Snapshot,
    analysis::{AnalysisJob, MoveAssessment, MoveClass},
};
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
        ["levels"] => levels(),
        ["match", a, b] => play_match(a, b, 10),
        ["match", a, b, n] => numbers(&[n]).and_then(|n| play_match(a, b, n[0])),
        ["review", a, b] => review_match(a, b, 4, 100_000),
        ["review", a, b, n @ ..] if n.len() <= 2 => {
            numbers(n).and_then(|n| review_match(a, b, n[0], n.get(1).copied().unwrap_or(100_000)))
        }
        ["tune", spec] => tune_match(spec, 200, 30_000),
        ["tune", spec, pairs] => {
            numbers(&[pairs]).and_then(|n| tune_match(spec, n[0] as usize, 30_000))
        }
        ["tune", spec, pairs, nodes] => {
            numbers(&[pairs, nodes]).and_then(|n| tune_match(spec, n[0] as usize, n[1]))
        }
        _ => {
            eprintln!(
                "cách dùng: cino-engine-bench speed|cancel|ablate|levels|match|review|tune, xem README"
            );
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

/// RAM cao nhất của cả tiến trình.
fn peak_ram() -> Option<u64> {
    if cfg!(windows) {
        let query = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &query])
            .output()
            .ok()?;
        return String::from_utf8_lossy(&out.stdout).trim().parse().ok();
    }
    let text = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = text.lines().find(|l| l.starts_with("VmHWM:"))?;
    let kib: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    Some(kib * 1024)
}

fn speed(times: &[u64]) -> Result<Value> {
    let mut searcher = Model::bundled().searcher(TABLE);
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
        "model": Model::bundled().id(),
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
            model: Model::default(),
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

/// Mỗi mức chơi nghĩ bao lâu và sâu đến đâu, trên các thế liên tiếp của ván thật.
fn levels() -> Result<Value> {
    let mut searcher = Searcher::new(TABLE);
    let mut line = Vec::new();
    for (_, mut pos) in positions()? {
        for _ in 0..8 {
            if pos.outcome_under(terms()).is_some() {
                break;
            }
            line.push(pos.clone());
            let cancel = CancelToken::default();
            let limits = Limits {
                nodes: 20_000,
                ..Limits::default()
            };
            let finish = searcher.search(&pos, terms(), limits, Options::FIRST, &cancel, |_| {});
            if let Finish::Best { mv, .. } = finish {
                pos.make(mv);
            }
        }
    }
    let mut rows = Vec::new();
    for level in Level::ALL {
        let limits = level.limits();
        let model = level_model(level);
        let mut searcher = model.searcher(TABLE);
        let (mut times, mut depths, mut cut) = (Vec::new(), Vec::new(), 0);
        for pos in &line {
            let cancel = CancelToken::default();
            let started = Instant::now();
            let finish = searcher.search(pos, terms(), limits, model.options(), &cancel, |_| {});
            let took = started.elapsed();
            if let Finish::Best { report, .. } = finish {
                // Một nước duy nhất thì dừng ngay, không nói lên sức của mức chơi.
                if pos.legal_moves().len() > 1 {
                    depths.push(report.depth);
                }
                cut += u32::from(limits.time.is_some_and(|limit| took >= limit));
                times.push(took.as_secs_f64() * 1e3);
            }
        }
        times.sort_by(f64::total_cmp);
        depths.sort_unstable();
        rows.push(json!({
            "level": level,
            "positions": times.len(),
            "node_limit": limits.nodes,
            "time_limit_ms": limits.time.map(|t| t.as_millis() as u64),
            "stopped_by_time": cut,
            "p50_ms": times[times.len() / 2],
            "p95_ms": times[times.len() * 95 / 100],
            "max_ms": times[times.len() - 1],
            "min_depth": depths[0],
            "median_depth": depths[depths.len() / 2],
            "max_depth": depths[depths.len() - 1],
            "unfinished_first_depth": depths.iter().filter(|&&d| d == 0).count(),
        }));
    }
    Ok(json!({ "machine": machine(), "levels": rows }))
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

/// Người chơi trong trận đấu.
#[derive(Clone, Copy)]
enum Player {
    /// Chọn đều một nước hợp lệ, làm mốc thấp nhất.
    Random,
    /// Giới hạn, và có dùng bản đã học kèm ứng dụng không.
    Engine(Limits, bool),
}

impl Player {
    fn model(self) -> Model {
        match self {
            Player::Engine(_, true) => Model::bundled(),
            _ => Model::default(),
        }
    }
}

/// Bản mà Host dùng cho mức này, trước khi máy người chơi tự học thêm.
fn level_model(level: Level) -> Model {
    match level {
        Level::Easy | Level::Medium => Model::default(),
        Level::Hard => Model::bundled(),
    }
}

/// `easy`, `medium`, `hard`, số nút mỗi nước, `depth:N`, hoặc `random`.
fn player(word: &str) -> Result<Player> {
    if word == "random" {
        return Ok(Player::Random);
    }
    if let Some(depth) = word.strip_prefix("depth:") {
        let limits = Limits {
            depth: numbers(&[depth])?[0].clamp(1, 20) as u32,
            ..Limits::default()
        };
        return Ok(Player::Engine(limits, false));
    }
    if let Some(level) = Level::ALL.into_iter().find(|l| l.as_str() == word) {
        // Chỉ giữ giới hạn nút để ván đấu lặp lại được trên máy khác.
        let limits = Limits {
            time: None,
            ..level.limits()
        };
        return Ok(Player::Engine(limits, level == Level::Hard));
    }
    let limits = Limits {
        nodes: numbers(&[word])?[0],
        ..Limits::default()
    };
    Ok(Player::Engine(limits, false))
}

/// Mỗi khai cuộc ngẫu nhiên đấu hai ván đổi màu.
fn play_match(a: &str, b: &str, pairs: u64) -> Result<Value> {
    let rivals = [player(a)?, player(b)?];
    let workers = thread::available_parallelism().map_or(1, usize::from) as u64;
    let results: Vec<[Option<bool>; 2]> = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                scope.spawn(move || {
                    let mut players = rivals.map(|p| p.model().searcher(16 << 20));
                    (w..pairs)
                        .step_by(workers as usize)
                        .map(|seed| {
                            [0, 1].map(|red| duel(&mut players, rivals, opening(seed), seed, red).1)
                        })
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

/// Thế cuối và người thắng: `Some(true)` khi người chơi 0 thắng. `red` là người cầm Đỏ.
fn duel(
    players: &mut [Searcher; 2],
    rivals: [Player; 2],
    start: Position,
    seed: u64,
    red: usize,
) -> (Position, Option<bool>) {
    let mut pos = start;
    let mut below = random(!seed);
    while pos.ply() < LONGEST_GAME {
        if let Some(end) = pos.outcome_under(terms()) {
            let winner = match end.winner {
                Winner::Draw => None,
                Winner::Red => Some(red == 0),
                Winner::Black => Some(red == 1),
            };
            return (pos, winner);
        }
        let who = if pos.turn() == Color::Red {
            red
        } else {
            1 - red
        };
        let (limits, learned) = match rivals[who] {
            Player::Engine(limits, learned) => (limits, learned),
            Player::Random => {
                let moves = pos.legal_moves();
                pos.make(moves[below(moves.len())]);
                continue;
            }
        };
        let cancel = CancelToken::default();
        let options = if learned {
            Options::default()
        } else {
            Options::FIRST
        };
        match players[who].search(&pos, terms(), limits, options, &cancel, |_| {}) {
            Finish::Best { mv, .. } => pos.try_make(mv).expect("engine đi đúng luật"),
            finish => unreachable!("{finish:?}"),
        }
    }
    (pos, None)
}

/// Cho A đấu B rồi phân tích từng bên. Người mạnh hơn phải mất ít điểm hơn mỗi nước.
fn review_match(a: &str, b: &str, pairs: u64, nodes: u64) -> Result<Value> {
    let rivals = [player(a)?, player(b)?];
    let games: Vec<(u64, usize)> = (0..pairs).flat_map(|s| [(s, 0), (s, 1)]).collect();
    let workers = thread::available_parallelism().map_or(1, usize::from);
    let reports = thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|w| {
                let games = &games;
                scope.spawn(move || {
                    let mut players = rivals.map(|p| p.model().searcher(16 << 20));
                    games
                        .iter()
                        .skip(w)
                        .step_by(workers)
                        .map(|&(seed, red)| {
                            let start = Position::from_fen(&opening(seed).fen())
                                .expect("thế khai cuộc đọc lại được");
                            let end = duel(&mut players, rivals, start.clone(), seed, red).0;
                            [0, 1].map(|who| {
                                let subject = if who == red { "red" } else { "black" };
                                let job = review_job(&start, &end, subject, nodes)
                                    .expect("ván tự đấu đúng giao ước");
                                review(&job, &CancelToken::default(), |_, _| {})
                                    .expect("phân tích được ván tự đấu")
                                    .report
                            })
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("luồng phân tích không được lỗi"))
            .collect::<Vec<_>>()
    });
    let side = |who: usize, name: &str| {
        let moves = || reports.iter().flat_map(|r| &r[who].moves);
        let mut losses: Vec<i32> = moves().filter_map(lost).collect();
        losses.sort_unstable();
        let at = |percent: usize| losses.get(losses.len() * percent / 100);
        let games: Vec<_> = reports.iter().filter_map(|r| r[who].game_quality).collect();
        let mean = games.iter().copied().map(f64::from).sum::<f64>() / games.len().max(1) as f64;
        let classes: Vec<_> = moves().map(|m| m.class).collect();
        let classes: serde_json::Map<_, _> = [
            MoveClass::Best,
            MoveClass::Good,
            MoveClass::Inaccuracy,
            MoveClass::Mistake,
            MoveClass::Blunder,
            MoveClass::Forced,
            MoveClass::Unclear,
        ]
        .into_iter()
        .map(|class| {
            let count = classes.iter().filter(|&&c| c == class).count();
            (format!("{class:?}").to_lowercase(), count.into())
        })
        .collect();
        json!({
            "player": name, "moves": moves().count(), "scored": losses.len(),
            "mean_loss": f64::from(losses.iter().sum::<i32>()) / losses.len().max(1) as f64,
            "loss_p50": at(50), "loss_p75": at(75), "loss_p90": at(90), "loss_p95": at(95),
            "mean_quality": mean, "game_quality": games, "classes": classes,
        })
    };
    Ok(json!({
        "machine": machine(), "scoring_version": SCORING_VERSION,
        "review_version": REVIEW_VERSION, "nodes": nodes, "games": games.len(),
        "sides": [side(0, a), side(1, b)],
    }))
}

/// Số điểm mất của một nước đã được cho điểm.
fn lost(mv: &MoveAssessment) -> Option<i32> {
    mv.quality?;
    let (Score::Cp(best), Score::Cp(played)) =
        (&mv.best.as_ref()?.score, &mv.played_eval.as_ref()?.score)
    else {
        return None;
    };
    let sign = if mv.side == Side::Red { 1 } else { -1 };
    Some(loss(sign * best, sign * played))
}

fn review_job(start: &Position, end: &Position, subject: &str, nodes: u64) -> Result<AnalysisJob> {
    let (winner, reason) = match end.outcome_under(terms()) {
        Some(end) => (end.winner.as_str(), end.reason.as_str()),
        None => ("draw", "agreement"),
    };
    let history: Vec<String> = end.moves().map(|mv| mv.to_string()).collect();
    let state = json!({
        "v": 1, "match_id": "bench", "rev": history.len(), "ply": history.len(),
        "status": "finished", "turn": end.turn().as_str(), "board": end.board().to_vec(),
        "history": history, "legal": [], "check": end.in_check(), "ruleset": "casual-v1",
        "reason": reason, "winner": winner,
        "initial_board": start.board().to_vec(), "initial_turn": start.turn().as_str(),
    });
    let source = json!({
        "kind": "game", "state": state, "subject": subject, "profile_id": null,
        "terms": { "ruleset": "casual-v1", "pace": "standard", "rule_edition": 1 },
    });
    Ok(AnalysisJob::decode(
        json!({
            "v": 1, "analysis_id": "bench", "source": source, "source_sha256": "0".repeat(64),
            "model": MODEL, "eval_version": REVIEW_VERSION, "scoring_version": SCORING_VERSION,
            "limits": { "time_ms": 600_000, "nodes": nodes, "threads": 1 },
        })
        .to_string()
        .as_bytes(),
    )?)
}

/// Sáu lượt ngẫu nhiên mà không bên nào mất quân trắng.
fn opening(seed: u64) -> Position {
    let mut below = random(seed);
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
        let finish = judge.search(&pos, terms(), limits, Options::FIRST, &cancel, |_| {});
        if let Finish::Best { report, .. } = finish
            && report.value.abs() < 80
            && evaluate(&pos).abs() < 80
        {
            return pos;
        }
    }
}

/// Số ngẫu nhiên nhỏ hơn `n`, lặp lại được theo `seed`.
fn random(seed: u64) -> impl FnMut(usize) -> usize {
    let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    move |n| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % n as u64) as usize
    }
}

/// Đấu thử một bộ tham số `Tune` mới với `Tune::BEST` bằng mạng kèm ứng dụng trên mọi nhân CPU.
fn tune_match(spec: &str, pairs: usize, nodes: u64) -> Result<Value> {
    let mut tune = Tune::BEST;
    for item in spec.split(',').filter(|s| !s.is_empty()) {
        let (k, v) = item
            .split_once('=')
            .ok_or_else(|| format!("sai cú pháp {item:?}, cần ten=so"))?;
        let val: i32 = v
            .parse()
            .map_err(|_| format!("giá trị không hợp lệ cho {k}: {v:?}"))?;
        let slot = tune
            .named(k.trim())
            .ok_or_else(|| format!("không có tham số {k:?} trong Tune"))?;
        *slot = val;
    }
    let model = Model::bundled();
    let net = model.net();
    let threads = thread::available_parallelism().map_or(1, usize::from);
    let started = Instant::now();
    let rules = Match {
        pairs,
        round: 77,
        limits: Limits {
            nodes,
            ..Limits::default()
        },
        options: [
            Options {
                tune,
                ..Options::default()
            },
            Options::default(),
        ],
        threads,
        terms: terms(),
    };
    let verdict =
        compare(net, net, rules, &CancelToken::default(), |_| {}).ok_or("trận đấu bị hủy")?;
    let elo = if verdict.score > 0.0 && verdict.score < 1.0 {
        -400.0 * (1.0 / verdict.score - 1.0).log10()
    } else {
        0.0
    };
    Ok(json!({
        "spec": spec,
        "pairs": pairs,
        "nodes": nodes,
        "threads": threads,
        "elapsed_s": (started.elapsed().as_secs_f64() * 10.0).round() / 10.0,
        "elo": (elo * 10.0).round() / 10.0,
        "verdict": verdict,
    }))
}
