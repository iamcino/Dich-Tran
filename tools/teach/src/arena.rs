//! So hai bản của chính engine này, và chỉnh nhiều con số cùng lúc bằng SPSA.
//!
//! Mỗi khai cuộc đánh hai ván đổi màu. Trận dừng sớm khi tỉ số hợp lý (SPRT) đã đủ rõ, nên bản
//! hơn nhiều hay kém nhiều chỉ tốn vài trăm ván.

use std::{
    fs,
    io::Write,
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
use dt_rules::{Color, Position, Winner};

use crate::{Result, cores, everywhere, limits, terms};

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
}

impl Player {
    /// `<mạng>:<tên>=<số>,...`
    pub fn parse(text: &str) -> Result<Self> {
        let (net, numbers) = text.split_once(':').unwrap_or((text, ""));
        let bytes = match net {
            "-" | "" => BUNDLED.to_vec(),
            path => fs::read(path)?,
        };
        let mut options = Options::default();
        let numbers = match numbers.strip_prefix('@') {
            Some(path) => fs::read_to_string(path)?.replace(['\n', ' '], ""),
            None => numbers.to_owned(),
        };
        for word in numbers.split(',').filter(|w| !w.is_empty()) {
            let (name, value) = word.split_once('=').ok_or("thiếu dấu =")?;
            match name {
                "off" => options.tune = Tune::OFF,
                _ => *number(&mut options.tune, name)? = value.parse()?,
            }
        }
        Ok(Self {
            net: Arc::new(Net::from_bytes(&bytes).map_err(|e| e.to_string())?),
            options,
        })
    }

    fn searcher(&self) -> Searcher {
        Searcher::with_net(16 << 20, self.net.clone())
    }
}

fn number<'a>(tune: &'a mut Tune, name: &str) -> Result<&'a mut i32> {
    tune.named(name)
        .ok_or_else(|| format!("không có số nào tên {name}").into())
}

/// Nửa điểm của người chơi 0 khi cầm `side`.
fn play(
    players: &mut [Searcher; 2],
    options: [Options; 2],
    limits: Limits,
    mut pos: Position,
    side: Color,
) -> Result<usize> {
    let (mut sure, mut even) = (0i32, 0);
    let cancel = CancelToken::default();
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
        let done = players[who].search(&pos, terms(), limits, options[who], &cancel, |_| {});
        let Finish::Best { mv, report } = done else {
            return Err("engine dừng lạ".into());
        };
        let red = report.value * i32::from(pos.turn().sign());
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

/// Số nửa điểm của người chơi 0 trong hai ván đổi màu, từ 0 đến 4.
fn pair(
    players: &mut [Searcher; 2],
    options: [Options; 2],
    limits: Limits,
    seed: u64,
) -> Result<usize> {
    let start = opening(seed, 8, terms());
    let mut points = 0;
    for side in [Color::Red, Color::Black] {
        points += play(players, options, limits, start.clone(), side)?;
    }
    Ok(points)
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
    everywhere(|_| {
        let mut players = [new.searcher(), old.searcher()];
        while !stop.load(Ordering::Relaxed) {
            let turn = next.fetch_add(1, Ordering::Relaxed);
            if turn >= most {
                break;
            }
            let seed = FIRST_SEED + round * 1_000_000 + turn;
            let points = pair(&mut players, [new.options, old.options], limits, seed)?;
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
    println!(
        "{end}: {} so với {}: {}",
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
    let state = Mutex::new((at, Tally::default()));
    let next = AtomicU64::new(0);
    let settle = 0.1 * steps as f64;
    let show = |at: &[f64]| -> String {
        let parts = knobs.iter().zip(at);
        let parts = parts.map(|(k, v)| format!("{}={}", k.name, v.round()));
        parts.collect::<Vec<_>>().join(",")
    };
    everywhere(|_| {
        let mut players = [player.searcher(), player.searcher()];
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
            let mut options = [player.options; 2];
            for (side, options) in [1.0, -1.0].into_iter().zip(&mut options) {
                for ((knob, value), flip) in knobs.iter().zip(&at).zip(&flips) {
                    let value = value + side * flip * reach * knob.reach;
                    // Làm tròn ngẫu nhiên để số có bước nhỏ vẫn có tác dụng.
                    let value = (value + below(1_000) as f64 / 1_000.0).floor();
                    *number(&mut options.tune, &knob.name)? =
                        value.clamp(knob.low, knob.high) as i32;
                }
            }
            let round = FIRST_SEED + (500 + seed) * 1_000_000;
            let points = pair(&mut players, options, limits, round + step)?;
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

/// Số nút mỗi giây trên một luồng, và độ sâu trung bình.
pub fn speed(side: &str, limit: &str) -> Result<()> {
    let player = Player::parse(side)?;
    let (_, limits) = limits(limit)?;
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
