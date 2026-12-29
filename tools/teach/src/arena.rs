//! So hai bản của chính engine này, và chỉnh nhiều con số cùng lúc bằng SPSA.
//!
//! Mỗi khai cuộc đánh hai ván đổi màu. Trận dừng sớm khi tỉ số hợp lý (SPRT) đã đủ rõ, nên bản
//! hơn nhiều hay kém nhiều chỉ tốn vài trăm ván.

use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

use dt_engine::{
    CancelToken, Finish, Limits, Net, Options, Searcher, Tune,
    learn::{opening, random},
};
use dt_rules::{Color, Move, Pace, Position, Ruleset, Terms, Winner};

use crate::{Result, cores, everywhere, limits, terms, uci::Uci};

const BUNDLED: &[u8] = include_bytes!("../../../crates/engine/models/bundled.net");
/// Khai cuộc ở đây không trùng với kiểm định, tự đấu hay `duel`.
const FIRST_SEED: u64 = 1 << 42;
/// Hai bên cùng thấy cách nhau chừng này trong `SURE_PLIES` lượt liền thì xong ván.
const SURE: i32 = 1_200;
const SURE_PLIES: u32 = 5;
/// Từ lượt này, hai bên cùng thấy ngang trong `EVEN_PLIES` lượt liền thì hòa.
const EVEN_FROM: usize = 80;
const EVEN: i32 = 12;
const EVEN_PLIES: u32 = 16;
const LONGEST: usize = 300;

#[derive(Clone)]
pub struct Player {
    pub net: Arc<Net>,
    pub options: Options,
    /// Luật mà bên này nghĩ theo.
    pub terms: Terms,
    /// Bản dựng khác, chạy ở tiến trình riêng.
    other: Option<String>,
    /// Số luồng cùng nghĩ một nước.
    pub threads: usize,
}

/// Một bên đang ngồi vào bàn.
pub enum Seat {
    Here(Box<Searcher>, Box<Options>, Terms, usize),
    Other(Child, ChildStdin, BufReader<ChildStdout>),
    Teacher(Uci),
}

impl Drop for Seat {
    fn drop(&mut self) {
        if let Seat::Other(child, ..) = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

impl Seat {
    /// Nước đi và điểm nhìn từ bên đi.
    pub fn think(&mut self, from: &str, pos: &Position, limits: Limits) -> Result<(Move, i32)> {
        match self {
            Seat::Here(searcher, options, terms, threads) => {
                let limits = Limits {
                    threads: *threads,
                    ..limits
                };
                let cancel = CancelToken::default();
                // Luật thi đấu xử xong ván sớm hơn, mà bên này vẫn phải có nước.
                let over = pos.outcome_under(*terms).is_some();
                let terms = if over { crate::terms() } else { *terms };
                match searcher.search(pos, terms, limits, **options, &cancel, |_| {}) {
                    Finish::Best { mv, report } => Ok((mv, report.value)),
                    _ => Err("engine dừng lạ".into()),
                }
            }
            Seat::Teacher(uci) => {
                let limit = match limits.time {
                    Some(time) => format!("movetime {}", time.as_millis()),
                    None => format!("nodes {}", limits.nodes),
                };
                let moves: Vec<Move> = pos.moves().collect();
                // Ván mới thì quên hết, như bên này.
                if moves.len() < 2 {
                    uci.say("ucinewgame")?;
                }
                let answer = uci.think(from, &moves, &limit).map_err(|e| e.to_string())?;
                Ok((answer.mv, answer.score))
            }
            Seat::Other(_, input, output) => {
                let mut line = match limits.time {
                    Some(time) => format!("{}ms {from}", time.as_millis()),
                    None => format!("{} {from}", limits.nodes),
                };
                pos.moves().for_each(|mv| line += &format!(" {mv}"));
                writeln!(input, "{line}")?;
                line.clear();
                output.read_line(&mut line)?;
                let mut words = line.split_whitespace();
                let mv = words.next().and_then(|w| w.parse().ok());
                let value = words.next().and_then(|w| w.parse().ok());
                mv.zip(value).ok_or_else(|| "bản kia đã dừng".into())
            }
        }
    }
}

impl Player {
    /// `<mạng>:<tên>=<số>,...`
    pub fn parse(text: &str) -> Result<Self> {
        let teacher = ["fairy=", "pikafish="].iter().any(|t| text.starts_with(t));
        if let Some(path) = text.strip_prefix("exe=").or(teacher.then_some(text)) {
            return Ok(Self {
                other: Some(path.to_owned()),
                ..Self::parse("-")?
            });
        }
        let (net, numbers) = text.split_once(':').unwrap_or((text, ""));
        let bytes = match net {
            "-" | "" => BUNDLED.to_vec(),
            path => fs::read(path)?,
        };
        let mut options = Options::default();
        let mut terms = terms();
        let mut threads = 1;
        let numbers = match numbers.strip_prefix('@') {
            Some(path) => fs::read_to_string(path)?.replace(['\n', ' '], ""),
            None => numbers.to_owned(),
        };
        for word in numbers.split(',').filter(|w| !w.is_empty()) {
            let (name, value) = word.split_once('=').ok_or("thiếu dấu =")?;
            match name {
                "threads" => threads = value.parse()?,
                "wxf" => terms = Terms::new(Ruleset::Wxf2018, Pace::Standard),
                "off" => options.tune = Tune::OFF,
                "futility" => options.futility = value != "0",
                "check_extension" => options.check_extension = value != "0",
                "null_move" => options.null_move = value != "0",
                "reductions" => options.reductions = value != "0",
                "skip_quiets" => options.skip_quiets = value != "0",
                "aspiration" => options.aspiration = value != "0",
                "losing_captures" => options.losing_captures = value != "0",
                _ => *number(&mut options.tune, name)? = value.parse()?,
            }
        }
        Ok(Self {
            net: Arc::new(Net::from_bytes(&bytes).map_err(|e| e.to_string())?),
            options,
            terms,
            other: None,
            threads,
        })
    }

    pub fn seat(&self) -> Result<Seat> {
        if let Some((name, path)) = self.other.as_ref().and_then(|p| p.split_once('=')) {
            let uci = Uci::start(crate::teacher(name)?, Path::new(path));
            return Ok(Seat::Teacher(uci.map_err(|e| e.to_string())?));
        }
        let Some(path) = &self.other else {
            let searcher = Box::new(self.searcher());
            return Ok(Seat::Here(
                searcher,
                Box::new(self.options),
                self.terms,
                self.threads,
            ));
        };
        let mut child = Command::new(path)
            .args(["serve", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child.stdin.take().ok_or("không ghi được")?;
        let output = BufReader::new(child.stdout.take().ok_or("không đọc được")?);
        Ok(Seat::Other(child, input, output))
    }

    /// Điểm của thế, hoặc của riêng nước `only`, khi nhìn từ đầu với `nodes` nút.
    pub fn judge(&self, pos: &Position, only: Option<Move>, nodes: u64) -> Result<i32> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let (mut searcher, cancel) = (self.searcher(), CancelToken::default());
        let end = match only {
            Some(mv) => {
                searcher.search_move(pos, self.terms, mv, limits, self.options, &cancel, |_| {})
            }
            None => searcher.search(pos, self.terms, limits, self.options, &cancel, |_| {}),
        };
        match end {
            Finish::Best { report, .. } => Ok(report.value.clamp(-3_000, 3_000)),
            _ => Err("thế này đã xong ván".into()),
        }
    }

    pub fn searcher(&self) -> Searcher {
        Searcher::with_net(16 << 20, self.net.clone())
    }
}

fn number<'a>(tune: &'a mut Tune, name: &str) -> Result<&'a mut i32> {
    tune.named(name)
        .ok_or_else(|| format!("không có số nào tên {name}").into())
}

/// Nửa điểm của người chơi 0 khi cầm `side`.
fn play(players: &mut [Seat; 2], limits: Limits, mut pos: Position, side: Color) -> Result<usize> {
    let from = pos.fen();
    let (mut sure, mut even) = (0i32, 0);
    let points = |winner| match (winner, side) {
        (Winner::Draw, _) => 1,
        (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 2,
        _ => 0,
    };
    while pos.ply() < LONGEST {
        if let Some(end) = pos.outcome_under(terms()) {
            return Ok(points(end.winner));
        }
        let who = usize::from(pos.turn() != side);
        let (mv, value) = players[who].think(&from, &pos, limits)?;
        let red = value * i32::from(pos.turn().sign());
        sure = match red {
            r if r > SURE => sure.max(0) + 1,
            r if r < -SURE => sure.min(0) - 1,
            _ => 0,
        };
        even = if red.abs() <= EVEN && pos.ply() >= EVEN_FROM {
            even + 1
        } else {
            0
        };
        if sure.unsigned_abs() >= SURE_PLIES {
            return Ok(points(if sure > 0 { Winner::Red } else { Winner::Black }));
        }
        if even >= EVEN_PLIES {
            return Ok(1);
        }
        pos.make(mv);
    }
    Ok(1)
}

/// Số nửa điểm của người chơi 0 trong từng ván của hai ván đổi màu.
fn pair(players: &mut [Seat; 2], limits: Limits, start: &Position) -> Result<[usize; 2]> {
    // Hai bên chỉ biết thế này, không biết nước dẫn tới nó.
    let start = Position::from_fen(&start.fen()).map_err(|e| e.to_string())?;
    let first = play(players, limits, start.clone(), Color::Red)?;
    Ok([first, play(players, limits, start, Color::Black)?])
}

/// Kết quả các cặp: số cặp được 0, 0,5, 1, 1,5 và 2 điểm.
#[derive(Clone, Copy, Default)]
struct Tally([u64; 5]);

impl Tally {
    fn pairs(&self) -> f64 {
        self.0.iter().sum::<u64>() as f64
    }

    /// Điểm trung bình và phương sai của một cặp, tính trên thang 0 đến 1.
    fn spread(&self) -> (f64, f64) {
        let pairs = self.pairs().max(1.0);
        let each = |f: &dyn Fn(f64) -> f64| -> f64 {
            let parts = self.0.iter().enumerate();
            parts
                .map(|(i, &n)| f(i as f64 / 4.0) * n as f64)
                .sum::<f64>()
                / pairs
        };
        let mean = each(&|x| x);
        (mean, each(&|x| (x - mean).powi(2)).max(1e-4))
    }

    /// Elo và sai số 95%.
    fn elo(&self) -> (f64, f64) {
        let (mean, var) = self.spread();
        let half = 1.96 * (var / self.pairs().max(1.0)).sqrt();
        let elo = |score: f64| {
            let score = score.clamp(1e-3, 1.0 - 1e-3);
            -400.0 * (1.0 / score - 1.0).log10()
        };
        (elo(mean), (elo(mean + half) - elo(mean - half)) / 2.0)
    }

    /// Log tỉ số hợp lý của "hơn `high` Elo" so với "không hơn".
    fn ratio(&self, high: f64) -> f64 {
        let score = |elo: f64| 1.0 / (1.0 + 10f64.powf(-elo / 400.0));
        let (low, high) = (score(0.0), score(high));
        let (mean, var) = self.spread();
        self.pairs() * (high - low) * (2.0 * mean - low - high) / (2.0 * var)
    }

    fn show(&self, high: f64) -> String {
        let (elo, error) = self.elo();
        format!(
            "{} ván, {:?}, Elo {elo:+.1} ± {error:.1}, tỉ số {:.2}",
            self.pairs() * 2.0,
            self.0,
            self.ratio(high)
        )
    }
}

/// `high` là lợi ích muốn chứng minh. Kết luận với 5% sai lầm mỗi phía. 0 là đánh hết số cặp.
pub fn trial(sides: [&str; 2], limit: &str, most: &str, round: &str, high: &str) -> Result<()> {
    let [new, old] = [Player::parse(sides[0])?, Player::parse(sides[1])?];
    let (_, limits) = limits(limit)?;
    let (most, round): (u64, u64) = (most.parse()?, round.parse()?);
    let high: f64 = high.parse()?;
    let (sprt, high) = (high > 0.0, high.max(5.0));
    let edge = (0.95f64 / 0.05).ln();
    let (next, stop) = (AtomicU64::new(0), AtomicBool::new(false));
    let tally = Mutex::new(Tally::default());
    let games = Mutex::new([0u64; 3]);
    // Biến môi trường `THE` là tệp thế để bắt đầu, thay cho khai cuộc ngẫu nhiên.
    let starts = std::env::var("THE").ok().map(std::fs::read_to_string);
    let starts = starts.transpose()?.unwrap_or_default();
    let starts: Vec<&str> = starts.lines().collect();
    everywhere(|_| {
        let mut players = [new.seat()?, old.seat()?];
        while !stop.load(Ordering::Relaxed) {
            let turn = next.fetch_add(1, Ordering::Relaxed);
            if turn >= most {
                break;
            }
            let seed = FIRST_SEED + round * 1_000_000 + turn;
            let start = match starts.len() {
                0 => opening(seed, 8, terms()),
                count => Position::from_fen(starts[(round * 1_000 + turn) as usize % count])
                    .map_err(|e| e.to_string())?,
            };
            let each = pair(&mut players, limits, &start)?;
            let points = each[0] + each[1];
            let mut games = games.lock().map_err(|_| "một luồng bị lỗi")?;
            each.iter().for_each(|&got| games[got] += 1);
            drop(games);
            let mut tally = tally.lock().map_err(|_| "một luồng bị lỗi")?;
            tally.0[points] += 1;
            let pairs = tally.0.iter().sum::<u64>();
            if pairs.is_multiple_of(25) {
                eprintln!("{}", tally.show(high));
            }
            if sprt && pairs >= 40 && tally.ratio(high).abs() >= edge {
                stop.store(true, Ordering::Relaxed);
            }
        }
        Ok(())
    })?;
    let tally = tally.into_inner().map_err(|_| "một luồng bị lỗi")?;
    let end = match tally.ratio(high) {
        r if r >= edge => "NHẬN",
        r if r <= -edge => "BỎ",
        _ => "chưa rõ",
    };
    let [lost, drawn, won] = games.into_inner().map_err(|_| "một luồng bị lỗi")?;
    println!(
        "{end}: {} so với {}: thắng {won}, hòa {drawn}, thua {lost}; {}",
        sides[0],
        sides[1],
        tally.show(high)
    );
    Ok(())
}

/// Chỉnh các số trong `names` cùng lúc. Mỗi bước đẩy mọi số một đoạn theo hướng ngẫu nhiên, cho
/// hai phía đấu một cặp ván, rồi nhích theo phía thắng.
pub fn spsa(
    start: &str,
    names: &str,
    limit: &str,
    steps: &str,
    seed: &str,
    log: &str,
) -> Result<()> {
    let player = Player::parse(start)?;
    let (_, limits) = limits(limit)?;
    let (steps, seed): (u64, u64) = (steps.parse()?, seed.parse()?);
    struct Knob {
        name: String,
        reach: f64,
        low: f64,
        high: f64,
    }
    let mut knobs = Vec::new();
    let mut at = Vec::new();
    for word in names.split(',') {
        let (name, reach) = word.split_once('=').ok_or("thiếu dấu =")?;
        let mut tune = player.options.tune;
        at.push(f64::from(*number(&mut tune, name)?));
        let range = Tune::RANGES.iter().find(|r| r.0 == name).ok_or("lạ")?;
        knobs.push(Knob {
            name: name.to_owned(),
            reach: reach.parse()?,
            low: range.1.into(),
            high: range.2.into(),
        });
    }
    let begin = at.clone();
    // Như `trial`: có `THE` thì một nửa số bước bắt đầu từ các thế trong tệp, nửa kia từ khai cuộc.
    let starts = std::env::var("THE").ok().map(fs::read_to_string);
    let starts = starts.transpose()?.unwrap_or_default();
    let starts: Vec<&str> = starts.lines().collect();
    let state = Mutex::new((at, Tally::default()));
    let next = AtomicU64::new(0);
    let settle = 0.1 * steps as f64;
    let show = |at: &[f64]| -> String {
        let parts = knobs.iter().zip(at);
        let parts = parts.map(|(k, v)| format!("{}={}", k.name, v.round()));
        parts.collect::<Vec<_>>().join(",")
    };
    everywhere(|_| {
        let mut players = [player.seat()?, player.seat()?];
        loop {
            let step = next.fetch_add(1, Ordering::Relaxed);
            if step >= steps {
                return Ok(());
            }
            let mut below = random((seed << 24) ^ step ^ 0x5b5a);
            (0..8).for_each(|_| {
                below(2);
            });
            let flips: Vec<f64> = knobs.iter().map(|_| below(2) as f64 * 2.0 - 1.0).collect();
            // Lịch bước thường dùng: đoạn thử giảm chậm, bước nhích giảm nhanh hơn.
            let now = step as f64 + 1.0;
            let reach = (now / steps as f64).powf(-0.101);
            let rate = ((now + settle) / (steps as f64 + settle)).powf(-0.602);
            let at = state.lock().map_err(|_| "một luồng bị lỗi")?.0.clone();
            for (side, seat) in [1.0, -1.0].into_iter().zip(&mut players) {
                let Seat::Here(_, options, ..) = seat else {
                    return Err("spsa chỉ chỉnh bản đang dựng".into());
                };
                for ((knob, value), flip) in knobs.iter().zip(&at).zip(&flips) {
                    let value = value + side * flip * reach * knob.reach;
                    // Làm tròn ngẫu nhiên để số có bước nhỏ vẫn có tác dụng.
                    let value = (value + below(1_000) as f64 / 1_000.0).floor();
                    *number(&mut options.tune, &knob.name)? =
                        value.clamp(knob.low, knob.high) as i32;
                }
            }
            let round = FIRST_SEED + (500 + seed) * 1_000_000;
            let start = match starts.is_empty() || step.is_multiple_of(2) {
                true => opening(round + step, 8, terms()),
                false => {
                    let fen = starts[(step / 2) as usize % starts.len()];
                    Position::from_fen(fen).map_err(|e| e.to_string())?
                }
            };
            let points: usize = pair(&mut players, limits, &start)?.iter().sum();
            let gain = points as f64 - 2.0;
            let mut state = state.lock().map_err(|_| "một luồng bị lỗi")?;
            state.1.0[points] += 1;
            for ((knob, value), flip) in knobs.iter().zip(&mut state.0).zip(&flips) {
                // Ở cuối đợt, mỗi nửa điểm nhích một phần bốn mươi đoạn thử.
                let move_by = gain * flip * rate / reach * knob.reach * 0.025;
                *value = (*value + move_by).clamp(knob.low, knob.high);
            }
            if (step + 1).is_multiple_of(250) {
                let line = format!("{} {}\n", step + 1, show(&state.0));
                let mut file = fs::OpenOptions::new().create(true).append(true).open(log)?;
                file.write_all(line.as_bytes())?;
            }
        }
    })?;
    let (at, _) = state.into_inner().map_err(|_| "một luồng bị lỗi")?;
    println!("từ  {}\ntới {}", show(&begin), show(&at));
    println!("{} nhân", cores());
    Ok(())
}

/// Sai số của mạng đã đổi sang số nguyên, so với điểm của thầy, cùng thang với `fit`.
pub fn check(side: &str, file: &str) -> Result<()> {
    let player = Player::parse(side)?;
    let bytes = fs::read(file)?;
    let guess = |score: f64| 1.0 / (1.0 + (-score / 300.0).exp());
    let (mut total, mut count) = (0.0, 0.0);
    for sample in bytes.chunks_exact(crate::BYTES).step_by(20) {
        let sample = crate::unpack(sample, 1.0);
        let turn = if sample.red_to_move {
            Color::Red
        } else {
            Color::Black
        };
        let pos = Position::from_board(sample.board, turn).map_err(|e| e.to_string())?;
        total += (guess(player.net.evaluate(&pos).into()) - guess(sample.score.into())).powi(2);
        count += 1.0;
    }
    println!("{:.6} trên {count} thế", total / count);
    Ok(())
}

/// Số nút mỗi giây trên một luồng, và độ sâu trung bình.
pub fn speed(side: &str, limit: &str) -> Result<()> {
    let player = Player::parse(side)?;
    let (_, limits) = limits(limit)?;
    let limits = Limits {
        threads: player.threads,
        ..limits
    };
    let mut searcher = player.searcher();
    let (mut nodes, mut depth, started) = (0, 0, Instant::now());
    let cancel = CancelToken::default();
    const POSITIONS: u32 = 24;
    for seed in 0..POSITIONS {
        let mut pos = opening(FIRST_SEED + u64::from(seed), 8, terms());
        // Đi tiếp vài chục lượt bằng chính engine để có cả trung cuộc.
        for _ in 0..seed * 3 {
            let few = Limits {
                nodes: 600,
                ..Limits::default()
            };
            match searcher.search(&pos, terms(), few, player.options, &cancel, |_| {}) {
                Finish::Best { mv, .. } => pos.make(mv),
                _ => break,
            }
        }
        let from = Position::from_fen(&pos.fen()).map_err(|e| e.to_string())?;
        if let Finish::Best { report, .. } =
            searcher.search(&from, terms(), limits, player.options, &cancel, |_| {})
        {
            nodes += report.nodes;
            depth += report.depth;
        }
    }
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{:.0} nghìn nút mỗi giây, sâu trung bình {:.1}",
        nodes as f64 / seconds / 1_000.0,
        f64::from(depth) / f64::from(POSITIONS)
    );
    Ok(())
}
