//! Thử vòng tự học không cần engine ngoài: engine tự đấu, tự chấm bằng cách nhìn sâu của mình, rồi
//! học tiếp từ mạng đang có. Số nào tốt ở đây thì mới đưa vào `Plan` của ứng dụng.

use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Options, Searcher,
    learn::{Recipe, Sample, fit, random, self_play, start},
    plan::Plan,
};
use dt_rules::{Color, Position};

use crate::{
    BYTES, Result,
    arena::Player,
    cores, everywhere, pack,
    source::{self, Kind, Label},
    terms, unpack,
};

/// Trung cuộc còn từng này quân mạnh (Xe, Pháo, Mã của cả hai bên) là chỗ engine hay đuối dần.
const MIDDLE: std::ops::RangeInclusive<usize> = 9..=12;

/// Thế trung cuộc ngang nhau trong các ván tự đấu trước.
fn middles(files: &[&str]) -> Result<Vec<Position>> {
    let mut found = Vec::new();
    for file in files {
        let bytes = fs::read(file)?;
        // Cách nhau một số lẻ thế, để không lấy nhiều thế của cùng một ván.
        for bytes in bytes.chunks_exact(BYTES).step_by(301) {
            let sample = unpack(bytes, 1.0);
            let kinds = sample.board.iter().map(|cell| cell.unsigned_abs());
            let strong = kinds.filter(|kind| (4..=6).contains(kind)).count();
            let color = if sample.red_to_move {
                Color::Red
            } else {
                Color::Black
            };
            if MIDDLE.contains(&strong) && sample.score.abs() < 100 {
                found.extend(Position::from_board(sample.board, color).ok());
            }
        }
    }
    Ok(found)
}

/// Đi theo kho khai cuộc của mình, còn đối phương đáp như người nghĩ nông, tới khi hết kho.
fn led(seed: u64) -> Position {
    let mut below = random(seed);
    let ours = if below(2) == 0 {
        Color::Red
    } else {
        Color::Black
    };
    let mut foe = Searcher::new(1 << 20);
    let mut pos = Position::initial();
    while pos.ply() < 24 {
        let mv = if pos.turn() == ours {
            Plan::bundled().pick(&pos, below(1 << 30) as u64)
        } else {
            let limits = Limits {
                depth: 1 + below(5) as u32,
                nodes: 20_000,
                ..Limits::default()
            };
            let cancel = CancelToken::default();
            match foe.search(&pos, terms(), limits, Options::FIRST, &cancel, |_| {}) {
                Finish::Best { mv, .. } => Some(mv),
                _ => None,
            }
        };
        let Some(mv) = mv else { break };
        pos.make(mv);
    }
    pos
}

/// Tự đấu trong `seconds` giây, mỗi nước `nodes` nút. Có `files` thì theo lối binh pháp: một phần ba
/// số ván bắt đầu từ kho khai cuộc, một phần ba từ trung cuộc của các ván trong `files`.
pub fn play(
    side: &str,
    seconds: &str,
    nodes: &str,
    seed: &str,
    dir: &str,
    files: &[&str],
) -> Result<()> {
    let middles = middles(files)?;
    let player = Player::parse(side)?;
    let (nodes, first): (u64, u64) = (nodes.parse()?, seed.parse()?);
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let label = Label {
        kind: Kind::Own,
        net: player.net.id(),
        net_sha256: source::hash_bytes(&player.net.to_bytes()),
        engine: source::commit(Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml"
        ))),
        nodes: nodes.to_string(),
        seed: first.to_string(),
        from: Vec::new(),
    };
    fs::create_dir_all(dir)?;
    let (next, total) = (AtomicU64::new(first), AtomicU64::new(0));
    everywhere(|worker| {
        let path = Path::new(dir).join(format!("own-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        while Instant::now() < end {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            let from = match seed % 3 {
                0 if !middles.is_empty() => led(seed),
                1 if !middles.is_empty() => middles[random(seed)(middles.len())].clone(),
                _ => start(seed, terms()),
            };
            let cancel = CancelToken::default();
            let samples = self_play(Some(&player.net), from, nodes, terms(), &cancel);
            for sample in &samples {
                file.write_all(&pack(sample))?;
            }
            total.fetch_add(samples.len() as u64, Ordering::Relaxed);
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    println!(
        "{} thế. Hạt giống tiếp theo: {}",
        total.into_inner(),
        next.into_inner()
    );
    Ok(())
}

/// Học tiếp từ mạng `side`, hoặc từ đầu khi `side` là `0`. `rate` là bước học thật, `trust` là phần
/// học theo điểm, còn lại theo kết quả ván. Phần cuối của tệp cuối cùng để đo sai số.
pub fn tune(
    side: &str,
    out: &str,
    epochs: &str,
    rate: &str,
    trust: &str,
    files: &[&str],
) -> Result<()> {
    let sources = source::check(files, Kind::Own)?;
    let player = (side != "0").then(|| Player::parse(side)).transpose()?;
    let bytes = files.iter().map(|f| Ok(fs::metadata(f)?.len() as usize));
    let bytes = bytes.sum::<std::io::Result<usize>>()?;
    let mut samples: Vec<Sample> = Vec::with_capacity(bytes / BYTES);
    for file in files {
        let bytes = fs::read(file)?;
        samples.extend(bytes.chunks_exact(BYTES).map(|b| unpack(b, 1.0)));
    }
    println!("{} thế", samples.len());
    let recipe = Recipe {
        epochs: epochs.parse()?,
        batch: 4_096,
        // `fit` tự giảm mười lần khi học tiếp.
        rate: rate.parse::<f32>()? * if player.is_some() { 10.0 } else { 1.0 },
        trust: trust.parse()?,
        threads: cores(),
        ..Recipe::default()
    };
    let started = Instant::now();
    let from = player.as_ref().map(|p| &*p.net);
    let done = fit(from, &samples, recipe, |epoch, miss| {
        println!("vòng {}: {miss:.6}, {:.0?}", epoch + 1, started.elapsed());
        true
    });
    println!("chưa luyện: {:.6}", done.held_out[0]);
    fs::write(out, done.net.to_bytes())?;
    let parent = from.map(|net| net.to_bytes());
    source::record_net(Path::new(out), parent.as_deref(), &sources)
}
