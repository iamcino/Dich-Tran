//! Lấy những thế nằm giữa đường tính, lúc hai bên đang giằng co, để mạng học đúng loại thế nó phải chấm.

use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Limits,
    learn::{peek, peeked, random},
};
use dt_rules::{Color, Position};

use crate::{
    BYTES, Result,
    arena::Player,
    everywhere, pack,
    source::{self, Kind, Label},
    terms, unpack,
};

/// Lấy các thế mà cách tìm của `side` đem đi chấm khi nghĩ từ những thế trong `files`, từ một phần tư
/// tới bốn lần `nodes` nút, trung bình tám thế hay `MOI_LAN` thế mỗi lần nghĩ. Điểm ghi lại là điểm tĩnh, nên phải qua
/// `relabel` rồi mới học.
pub fn run(
    side: &str,
    seconds: &str,
    nodes: &str,
    seed: &str,
    dir: &str,
    files: &[&str],
) -> Result<()> {
    let player = Player::parse(side)?;
    let (nodes, first): (u64, u64) = (nodes.parse()?, seed.parse()?);
    // Số thế lấy mỗi lần nghĩ. Nhiều thì rẻ, nhưng các thế cùng một cây giống nhau hơn.
    let each: u64 = std::env::var("MOI_LAN").map_or(Ok(8), |text| text.parse())?;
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
        from: source::known(files)?
            .into_iter()
            .map(|m| m.sha256)
            .collect(),
    };
    let mut known = Vec::new();
    for file in files {
        known.extend(fs::read(file)?);
    }
    let count = known.len() / BYTES;
    fs::create_dir_all(dir)?;
    let total = AtomicU64::new(0);
    everywhere(|worker| {
        let path = Path::new(dir).join(format!("la-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        let mut below = random(first * 64 + worker as u64);
        let mut searcher = player.searcher();
        while Instant::now() < end {
            let root = unpack(&known[below(count) * BYTES..][..BYTES], 1.0);
            let turn = if root.red_to_move {
                Color::Red
            } else {
                Color::Black
            };
            let Ok(pos) = Position::from_board(root.board, turn) else {
                continue;
            };
            // Nghĩ ngắn hay dài thì gặp loại thế khác nhau, nên lấy cả hai.
            let nodes = (nodes / 4) << below(5);
            let limits = Limits {
                nodes,
                ..Limits::default()
            };
            peek(
                (nodes / each).max(1) as usize,
                below(1 << 30) as u64 * 64 + worker as u64,
            );
            let cancel = CancelToken::default();
            searcher.search(&pos, terms(), limits, player.options, &cancel, |_| {});
            let seen = peeked();
            for sample in &seen {
                file.write_all(&pack(sample))?;
            }
            total.fetch_add(seen.len() as u64, Ordering::Relaxed);
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    println!("{} thế", total.into_inner());
    Ok(())
}
