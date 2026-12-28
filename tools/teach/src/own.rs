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
    CancelToken,
    learn::{Recipe, Sample, fit, self_play, start},
};

use crate::{
    BYTES, Result,
    arena::Player,
    cores, everywhere, pack,
    source::{self, Kind, Label},
    terms, unpack,
};

/// Tự đấu trong `seconds` giây, mỗi nước `nodes` nút.
pub fn play(side: &str, seconds: &str, nodes: &str, seed: &str, dir: &str) -> Result<()> {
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
            let from = start(seed, terms());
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
