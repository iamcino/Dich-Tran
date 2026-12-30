//! Máy chủ UCI tối thiểu của `dt-engine`, để đấu đo sức với engine ngoài. Không vào ứng dụng.
//!
//! Hỗ trợ: `uci`, `isready`, `setoption` (`Hash`, `Threads`, `Model`, `Ruleset`, `Skills`, `Net`,
//! `Tune`),
//! `ucinewgame`, `position startpos|fen ... moves ...`, `go`, `stop`, `quit`.

use std::{
    io::{self, BufRead, Write},
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use dt_engine::{CancelToken, Finish, Limits, Model, Net, Options, Report, Searcher, plan::Plan};
use dt_protocol::Score;
use dt_rules::{Color, Move, Pace, Position, Ruleset, Terms};

const STACK: usize = 8 << 20;
/// Nghĩ nhiều nhất chừng này khi nước đã có trong kho khai cuộc, như trong ứng dụng.
const PLANNED: Duration = Duration::from_millis(700);

struct Config {
    hash_mb: usize,
    threads: usize,
    use_bundled: bool,
    /// Mạng khác thay cho mạng kèm engine, để đo mà không phải dựng lại.
    net: Option<Arc<Net>>,
    ruleset: Ruleset,
    /// Đánh như Kỳ Tiên: mọi kỹ năng và kho khai cuộc. 0 là cách tìm thường, số khác là số ngẫu nhiên
    /// của ván đầu.
    skills: u64,
    /// Các số cần đổi, như `press=15,lead=2`, đặt sau cùng.
    tune: String,
    /// Số ván đã bắt đầu, để mỗi ván Kỳ Tiên đi một khác.
    games: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hash_mb: 64,
            threads: 1,
            use_bundled: true,
            net: None,
            ruleset: Ruleset::CasualV1,
            skills: 0,
            tune: String::new(),
            games: 0,
        }
    }
}

struct SearchTask {
    pos: Position,
    terms: Terms,
    limits: Limits,
    options: Options,
    /// Nước lấy từ kho khai cuộc, chỉ cần tính đủ để biết điểm.
    planned: Option<Move>,
    cancel: CancelToken,
}

enum Command {
    NewGame {
        hash_mb: usize,
        use_bundled: bool,
        net: Option<Arc<Net>>,
    },
    Search(Box<SearchTask>),
    Stop,
}

struct Worker {
    tx: Option<Sender<Command>>,
    current: Arc<Mutex<Option<CancelToken>>>,
    handle: Option<JoinHandle<()>>,
}

impl Worker {
    fn start(hash_mb: usize, use_bundled: bool) -> io::Result<Self> {
        let (tx, rx) = mpsc::channel();
        let current = Arc::new(Mutex::new(None));
        let handle = thread::Builder::new()
            .name("cino-uci-search".into())
            .stack_size(STACK)
            .spawn(move || run_worker(rx, hash_mb, use_bundled))?;
        Ok(Self {
            tx: Some(tx),
            current,
            handle: Some(handle),
        })
    }

    fn cancel(&self) {
        if let Ok(guard) = self.current.lock()
            && let Some(token) = guard.as_ref()
        {
            token.cancel();
        }
    }

    fn send(&self, cmd: Command) {
        if let Command::Search(task) = &cmd
            && let Ok(mut guard) = self.current.lock()
            && let Some(old) = guard.replace(task.cancel.clone())
        {
            old.cancel();
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(cmd);
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancel();
        let _ = self.tx.take().map(|tx| tx.send(Command::Stop));
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn make_searcher(hash_mb: usize, use_bundled: bool, net: Option<Arc<Net>>) -> Searcher {
    let bytes = hash_mb.clamp(1, 4096) << 20;
    if let Some(net) = net {
        Searcher::with_net(bytes, net)
    } else if use_bundled {
        Model::bundled().searcher(bytes)
    } else {
        Searcher::new(bytes)
    }
}

fn run_worker(rx: Receiver<Command>, hash_mb: usize, use_bundled: bool) {
    let mut searcher = make_searcher(hash_mb, use_bundled, None);

    for cmd in rx {
        match cmd {
            Command::Stop => break,
            Command::NewGame {
                hash_mb,
                use_bundled,
                net,
            } => {
                searcher = make_searcher(hash_mb, use_bundled, net);
            }
            Command::Search(task) => {
                let SearchTask {
                    pos,
                    terms,
                    mut limits,
                    options,
                    planned,
                    cancel,
                } = *task;
                let turn = pos.turn();
                // Bị `stop` thì trả nước tốt nhất của vòng cuối đã xong.
                let mut last = pos.legal_moves().first().copied();
                let on_depth = |report: &Report| {
                    last = report.pv.first().copied().or(last);
                    print_info(report, turn);
                };
                let finish = match planned {
                    Some(mv) => {
                        limits.time = limits.time.map(|time| time.min(PLANNED));
                        searcher.search_move(&pos, terms, mv, limits, options, &cancel, on_depth)
                    }
                    None => searcher.search(&pos, terms, limits, options, &cancel, on_depth),
                };
                let best = match finish {
                    Finish::Best { mv, .. } => Some(mv),
                    Finish::Over(_) | Finish::Cancelled => last,
                };
                match best {
                    Some(mv) => println!("bestmove {mv}"),
                    None => println!("bestmove 0000"),
                }
                let _ = io::stdout().flush();
            }
        }
    }
}

fn print_info(report: &Report, turn: Color) {
    let ms = report.elapsed.as_millis().max(1);
    let nps = report.nodes as u128 * 1000 / ms;
    let score_str = match report.score(turn) {
        Score::Cp(cp) => {
            let pov = cp * i32::from(turn.sign());
            format!("cp {pov}")
        }
        Score::Mate(plies) => {
            let pov = plies * i32::from(turn.sign());
            let moves = if pov > 0 {
                (pov + 1) / 2
            } else {
                (pov - 1) / 2
            };
            format!("mate {moves}")
        }
    };
    let pv: Vec<String> = report.pv.iter().map(ToString::to_string).collect();
    if pv.is_empty() {
        println!(
            "info depth {} score {} nodes {} nps {} time {}",
            report.depth, score_str, report.nodes, nps, ms
        );
    } else {
        println!(
            "info depth {} score {} nodes {} nps {} time {} pv {}",
            report.depth,
            score_str,
            report.nodes,
            nps,
            ms,
            pv.join(" ")
        );
    }
    let _ = io::stdout().flush();
}

fn parse_position(tokens: &[&str]) -> Option<Position> {
    let mut idx = 0;
    let mut pos = if tokens.get(idx) == Some(&"startpos") {
        idx += 1;
        Position::initial()
    } else if tokens.get(idx) == Some(&"fen") {
        idx += 1;
        let start = idx;
        while idx < tokens.len() && tokens[idx] != "moves" {
            idx += 1;
        }
        let fen = tokens[start..idx].join(" ");
        Position::from_fen(&fen).ok()?
    } else {
        return None;
    };

    if tokens.get(idx) == Some(&"moves") {
        idx += 1;
        for &m in &tokens[idx..] {
            let mv: Move = m.parse().ok()?;
            pos.try_make(mv).ok()?;
        }
    }
    Some(pos)
}

fn parse_go(tokens: &[&str], turn: Color, threads: usize) -> Limits {
    let mut limits = Limits {
        threads: threads.max(1),
        ..Limits::default()
    };
    let mut wtime: Option<u64> = None;
    let mut btime: Option<u64> = None;
    let mut winc: u64 = 0;
    let mut binc: u64 = 0;
    let mut movestogo: Option<u64> = None;
    let mut movetime: Option<u64> = None;
    let mut infinite = false;

    let mut i = 0;
    while i < tokens.len() {
        match tokens[i] {
            "movetime" if i + 1 < tokens.len() => {
                movetime = tokens[i + 1].parse().ok();
                i += 2;
            }
            "wtime" if i + 1 < tokens.len() => {
                wtime = tokens[i + 1].parse().ok();
                i += 2;
            }
            "btime" if i + 1 < tokens.len() => {
                btime = tokens[i + 1].parse().ok();
                i += 2;
            }
            "winc" if i + 1 < tokens.len() => {
                winc = tokens[i + 1].parse().unwrap_or(0);
                i += 2;
            }
            "binc" if i + 1 < tokens.len() => {
                binc = tokens[i + 1].parse().unwrap_or(0);
                i += 2;
            }
            "movestogo" if i + 1 < tokens.len() => {
                movestogo = tokens[i + 1].parse().ok();
                i += 2;
            }
            "nodes" if i + 1 < tokens.len() => {
                if let Ok(n) = tokens[i + 1].parse() {
                    limits.nodes = n;
                }
                i += 2;
            }
            "depth" if i + 1 < tokens.len() => {
                if let Ok(d) = tokens[i + 1].parse() {
                    limits.depth = d;
                }
                i += 2;
            }
            "infinite" => {
                infinite = true;
                i += 1;
            }
            _ => i += 1,
        }
    }

    if !infinite {
        if let Some(ms) = movetime {
            limits.time = Some(Duration::from_millis(ms.max(1)));
        } else {
            let (left, inc) = match turn {
                Color::Red => (wtime, winc),
                Color::Black => (btime, binc),
            };
            if let Some(left) = left {
                let overhead = 20u64;
                let usable = left.saturating_sub(overhead).max(1);
                let div = movestogo.unwrap_or(28).clamp(1, 50);
                let budget = (usable / div + inc * 3 / 4).min(usable / 3).max(1);
                limits.time = Some(Duration::from_millis(budget));
            }
        }
    }
    limits
}

fn main() {
    let mut cfg = Config::default();
    let mut pos = Position::initial();
    let worker = Worker::start(cfg.hash_mb, cfg.use_bundled).expect("khởi tạo worker UCI");

    let stdin = io::stdin();
    let mut out = io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        let tokens: Vec<&str> = line.split_whitespace().collect();
        let Some(&cmd) = tokens.first() else { continue };
        match cmd {
            "uci" => {
                writeln!(out, "id name Dich-Tran").ok();
                writeln!(out, "id author Cino").ok();
                writeln!(out, "option name Hash type spin default 64 min 1 max 4096").ok();
                writeln!(out, "option name Threads type spin default 1 min 1 max 64").ok();
                writeln!(
                    out,
                    "option name Model type combo default bundled var bundled var baseline"
                )
                .ok();
                writeln!(
                    out,
                    "option name Ruleset type combo default casual-v1 var casual-v1 var wxf-2018 var cxa-2020"
                )
                .ok();
                writeln!(
                    out,
                    "option name Skills type spin default 0 min 0 max 1000000"
                )
                .ok();
                writeln!(out, "uciok").ok();
                out.flush().ok();
            }
            "isready" => {
                writeln!(out, "readyok").ok();
                out.flush().ok();
            }
            "setoption" => {
                if let Some(name_pos) = tokens.iter().position(|&t| t == "name") {
                    let val_pos = tokens.iter().position(|&t| t == "value");
                    let name_end = val_pos.unwrap_or(tokens.len());
                    let name = tokens[name_pos + 1..name_end].join(" ").to_lowercase();
                    let value = val_pos
                        .map(|p| tokens[p + 1..].join(" "))
                        .unwrap_or_default();
                    let mut rebuild = false;
                    match name.as_str() {
                        "hash" => {
                            if let Ok(mb) = value.parse::<usize>() {
                                cfg.hash_mb = mb.clamp(1, 4096);
                                rebuild = true;
                            }
                        }
                        "threads" => {
                            if let Ok(t) = value.parse::<usize>() {
                                cfg.threads = t.clamp(1, 64);
                            }
                        }
                        "model" => {
                            cfg.use_bundled = value.eq_ignore_ascii_case("bundled");
                            rebuild = true;
                        }
                        "net" => {
                            let bytes = std::fs::read(&value).expect("đọc mạng");
                            cfg.net = Some(Arc::new(Net::from_bytes(&bytes).expect("mạng hỏng")));
                            rebuild = true;
                        }
                        "tune" => cfg.tune = value.clone(),
                        "skills" => cfg.skills = value.parse().unwrap_or(0),
                        "ruleset" => {
                            cfg.ruleset = match value.to_lowercase().as_str() {
                                "wxf-2018" => Ruleset::Wxf2018,
                                "cxa-2020" => Ruleset::Cxa2020,
                                _ => Ruleset::CasualV1,
                            };
                        }
                        _ => {}
                    }
                    if rebuild {
                        worker.cancel();
                        worker.send(Command::NewGame {
                            hash_mb: cfg.hash_mb,
                            use_bundled: cfg.use_bundled,
                            net: cfg.net.clone(),
                        });
                    }
                }
            }
            "ucinewgame" => {
                worker.cancel();
                cfg.games += 1;
                pos = Position::initial();
                worker.send(Command::NewGame {
                    hash_mb: cfg.hash_mb,
                    use_bundled: cfg.use_bundled,
                    net: cfg.net.clone(),
                });
            }
            "position" => {
                if let Some(parsed) = parse_position(&tokens[1..]) {
                    pos = parsed;
                }
            }
            "go" => {
                let limits = parse_go(&tokens[1..], pos.turn(), cfg.threads);
                let mut options = if cfg.use_bundled {
                    Options::default()
                } else {
                    Options::FIRST
                };
                let mut planned = None;
                if cfg.skills > 0 {
                    let mut luck =
                        (cfg.skills ^ cfg.games << 32).wrapping_mul(0x9e37_79b9_7f4a_7c15);
                    options.tune = options.tune.cunning();
                    options.tune.luck = ((luck >> 24) % 1_000_000) as i32;
                    if pos.from_opening() {
                        luck = (luck ^ pos.ply() as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                        planned = Plan::bundled().pick(&pos, luck >> 24);
                    }
                }
                for word in cfg.tune.split(',').filter(|w| !w.is_empty()) {
                    let (name, number) = word.split_once('=').expect("thiếu dấu =");
                    let slot = options.tune.named(name).expect("không có số này");
                    *slot = number.parse().expect("số sai");
                }
                let terms = Terms::new(cfg.ruleset, Pace::Standard);
                worker.send(Command::Search(Box::new(SearchTask {
                    pos: pos.clone(),
                    terms,
                    limits,
                    options,
                    planned,
                    cancel: CancelToken::default(),
                })));
            }
            "stop" => {
                worker.cancel();
            }
            "quit" => {
                worker.cancel();
                break;
            }
            _ => {}
        }
    }
}
