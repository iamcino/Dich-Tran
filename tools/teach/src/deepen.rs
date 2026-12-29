//! Chấm lại các thế tự đấu bằng chính engine của mình nhưng nghĩ lâu hơn, để nhãn đúng hơn mà không cần thầy.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Searcher,
    learn::{Sample, random},
};
use dt_rules::{Color, Position};

use crate::{
    BYTES, Result,
    arena::Player,
    everywhere, pack,
    source::{self, Kind, Label},
    terms, unpack,
};

pub fn run(
    side: &str,
    nodes: &str,
    seconds: &str,
    seed: &str,
    dir: &str,
    files: &[&str],
) -> Result<()> {
    let sources = source::check(files, Kind::Own)?;
    let player = Player::parse(side)?;
    let (nodes, first): (u64, u64) = (nodes.parse()?, seed.parse()?);
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let mut known = HashSet::new();
    let mut all: Vec<Sample> = Vec::new();
    for file in files {
        for bytes in fs::read(file)?.chunks_exact(BYTES) {
            let sample = unpack(bytes, 1.0);
            // Đã ngã ngũ thì chấm lại cũng không dạy thêm gì.
            if sample.score.abs() < 1_500 && known.insert((sample.board, sample.red_to_move)) {
                all.push(sample);
            }
        }
    }
    drop(known);
    let mut below = random(first);
    for at in (1..all.len()).rev() {
        all.swap(at, below(at + 1));
    }
    println!("{} thế khác nhau", all.len());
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
        from: sources.into_iter().map(|m| m.sha256).collect(),
    };
    fs::create_dir_all(dir)?;
    let [next, kept, moved] = [0; 3].map(AtomicU64::new);
    everywhere(|worker| {
        let path = Path::new(dir).join(format!("own-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        let mut searcher = Searcher::with_net(8 << 20, player.net.clone());
        while Instant::now() < end {
            let index = next.fetch_add(1, Ordering::Relaxed);
            let Some(sample) = all.get(index as usize) else {
                break;
            };
            let turn = if sample.red_to_move {
                Color::Red
            } else {
                Color::Black
            };
            let Ok(pos) = Position::from_board(sample.board, turn) else {
                continue;
            };
            let limits = Limits {
                nodes,
                ..Limits::default()
            };
            let cancel = CancelToken::default();
            let Finish::Best { mv, report } =
                searcher.search(&pos, terms(), limits, player.options, &cancel, |_| {})
            else {
                continue;
            };
            // Nhìn sâu hơn mà nước hay nhất là bắt quân thì thế này không yên tĩnh như đã tưởng.
            if pos.board()[usize::from(mv.to())] != 0 || report.value.abs() >= 3_000 {
                continue;
            }
            let score = report.value as i16;
            moved.fetch_add(
                u64::from(score.abs_diff(sample.score).min(1_000)),
                Ordering::Relaxed,
            );
            kept.fetch_add(1, Ordering::Relaxed);
            file.write_all(&pack(&Sample { score, ..*sample }))?;
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    let kept = kept.into_inner();
    println!(
        "giữ {kept} trên {} thế đã xem, điểm đổi trung bình {:.0}",
        next.into_inner(),
        moved.into_inner() as f64 / kept.max(1) as f64
    );
    Ok(())
}
