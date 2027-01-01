//! Thử vòng tự học không cần engine ngoài: engine tự đấu, tự chấm bằng cách nhìn sâu của mình, rồi
//! học tiếp từ mạng đang có. Số nào tốt ở đây thì mới đưa vào `Plan` của ứng dụng.

use std::{
    collections::HashSet,
    fs::{self, File},
    hash::{DefaultHasher, Hash, Hasher},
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

/// Biến môi trường `CHANG=2-4` đổi cả số quân mạnh của thế bắt đầu và cho mọi ván bắt đầu từ đó.
/// Luyện suy ngược thì bắt đầu từ tàn cuộc rồi lùi dần về trung cuộc.
fn leg() -> Result<Option<std::ops::RangeInclusive<usize>>> {
    let Ok(text) = std::env::var("CHANG") else {
        return Ok(None);
    };
    let (low, high) = text.split_once('-').ok_or("CHANG phải có dạng 2-4")?;
    Ok(Some(low.parse()?..=high.parse()?))
}

/// Thế trung cuộc ngang nhau trong các ván tự đấu trước.
fn middles(files: &[&str]) -> Result<Vec<Position>> {
    let leg = leg()?;
    // Ở tàn cuộc, hơn chừng này điểm vẫn hay là hòa, nên phải học cả chúng.
    let close = if leg.is_some() { 400 } else { 100 };
    let only_leg = leg.is_some();
    let strongs = leg.unwrap_or(MIDDLE);
    let mut found = Vec::new();
    for file in files {
        let bytes = fs::read(file)?;
        // Cách nhau một số lẻ thế, để không lấy nhiều thế của cùng một ván.
        for bytes in bytes
            .chunks_exact(BYTES)
            .step_by(if only_leg { 37 } else { 301 })
        {
            let sample = unpack(bytes, 1.0);
            let kinds = sample.board.iter().map(|cell| cell.unsigned_abs());
            let strong = kinds.filter(|kind| (4..=6).contains(kind)).count();
            let color = if sample.red_to_move {
                Color::Red
            } else {
                Color::Black
            };
            if strongs.contains(&strong) && sample.score.abs() < close {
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
    // `THE` là tệp thế để mọi ván bắt đầu, chẳng hạn các thế quanh chỗ ngoặt.
    let given = std::env::var("THE").ok().map(fs::read_to_string);
    let given = given.transpose()?;
    let middles = match &given {
        Some(text) => {
            let each = text.lines().map(Position::from_fen);
            each.collect::<std::result::Result<_, _>>()
                .map_err(|e| e.to_string())?
        }
        None => middles(files)?,
    };
    let only = given.is_some() || leg()?.is_some();
    if only && middles.is_empty() {
        return Err("không có thế nào để bắt đầu".into());
    }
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
        nodes: crate::nodes_noted(nodes),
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
                _ if only => middles[random(seed)(middles.len())].clone(),
                0 if !middles.is_empty() => led(seed),
                1 if !middles.is_empty() => middles[random(seed)(middles.len())].clone(),
                _ => start(seed, terms()),
            };
            let cancel = CancelToken::default();
            // Đánh lại một thế nhiều lần thì mỗi lần nghĩ lâu một khác, để không ra cùng một ván. Kho
            // khai cuộc chỉ có vài chục đường nên cũng cần thế.
            let nodes = if only || (!middles.is_empty() && seed % 3 < 2) {
                nodes * (75 + random(seed ^ 0x7e)(51) as u64) / 100
            } else {
                nodes
            };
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

/// Hai thế liền nhau trong tệp có thuộc cùng một ván không: quân chỉ bớt đi, và bàn cờ khác ít ô.
pub fn same_game(before: &Sample, after: &Sample) -> bool {
    let differ = before.board.iter().zip(&after.board);
    let differ = differ.filter(|(a, b)| a != b).count();
    let count = |s: &Sample| s.board.iter().filter(|&&cell| cell != 0).count();
    differ <= 16 && count(after) <= count(before)
}

/// Suy ngược từ tàn cuộc: đi từ cuối ván về đầu, điểm của mỗi thế được trộn với điều đã thật sự
/// xảy ra sau đó. `far` là phần giữ lại qua mỗi thế, 0 là chỉ tin điểm của chính thế đó.
fn look_back(samples: &mut [Sample], far: f32) {
    const WIDTH: f32 = 300.0;
    let hope = |score: i16| 1.0 / (1.0 + (-f32::from(score) / WIDTH).exp());
    // Phần thắng của Đỏ, tính tới thế đứng sau.
    let mut later: Option<f32> = None;
    for at in (0..samples.len()).rev() {
        if at + 1 < samples.len() && !same_game(&samples[at], &samples[at + 1]) {
            later = None;
        }
        let sample = &samples[at];
        let red = |hope: f32| if sample.red_to_move { hope } else { 1.0 - hope };
        let seen = red(hope(sample.score));
        let after = later.unwrap_or(match sample.result {
            Sample::STOPPED => seen,
            result => red(f32::from(result) / 2.0),
        });
        let now = seen + (after - seen) * far;
        later = Some(now);
        let mine = red(now).clamp(0.002, 0.998);
        let score = (WIDTH * (mine / (1.0 - mine)).ln()).round() as i16;
        samples[at].score = score;
        samples[at].result = Sample::STOPPED;
    }
}

/// Trộn điểm của mỗi thế với kết quả ván, `share` là phần của kết quả. Ván dừng giữa chừng thì giữ điểm.
fn mix_result(samples: &mut [Sample], share: f32) {
    const WIDTH: f32 = 300.0;
    for sample in samples.iter_mut().filter(|s| s.result != Sample::STOPPED) {
        let hope = 1.0 / (1.0 + (-f32::from(sample.score) / WIDTH).exp());
        let mine = hope + (f32::from(sample.result) / 2.0 - hope) * share;
        let mine = mine.clamp(0.002, 0.998);
        sample.score = (WIDTH * (mine / (1.0 - mine)).ln()).round() as i16;
        sample.result = Sample::STOPPED;
    }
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
    let sources = source::known(files)?;
    // `suy0.9` là suy ngược từ cuối ván, xem [`look_back`]. `suy0.9@lui` là chỉ với các tệp có
    // `lui` trong đường dẫn, các tệp khác học theo điểm của chúng.
    let (back, whose) = match trust.strip_prefix("suy") {
        Some(rest) => {
            let (far, whose) = rest.split_once('@').unwrap_or((rest, ""));
            (Some(far.parse::<f32>()?), whose)
        }
        None => (None, ""),
    };
    // `kq0.3@sua` là ba phần mười theo kết quả ván, chỉ với các tệp có `sua` trong đường dẫn.
    // `@sua+doi` là có một trong hai.
    let mixed = match trust.strip_prefix("kq") {
        Some(rest) => {
            let (share, whose) = rest.split_once('@').unwrap_or((rest, ""));
            Some((share.parse::<f32>()?, whose))
        }
        None => None,
    };
    let trust = if back.is_some() || mixed.is_some() {
        "1"
    } else {
        trust
    };
    let player = (side != "0").then(|| Player::parse(side)).transpose()?;
    let bytes = files.iter().map(|f| Ok(fs::metadata(f)?.len() as usize));
    let bytes = bytes.sum::<std::io::Result<usize>>()?;
    let mut samples: Vec<Sample> = Vec::with_capacity(bytes / BYTES);
    // `MOT=1`: thế đã có trong một tệp cùng loại thì bỏ, vì ván tự đấu lặp lại nguyên ván làm mạng học
    // vẹt vài thế. Tệp đưa vào nhiều lần để học kỹ thì mỗi lần vẫn được tính riêng.
    let once = std::env::var_os("MOT").is_some();
    let mut seen = HashSet::new();
    for (index, file) in files.iter().enumerate() {
        let mut bytes = fs::read(file)?;
        if once {
            let lap = files[..index].iter().filter(|f| *f == file).count();
            let own = source::check(&[file], Kind::Own).is_ok();
            let mut kept = Vec::with_capacity(bytes.len());
            for sample in bytes.chunks_exact(BYTES) {
                let mut hasher = DefaultHasher::new();
                // Bàn và bên đến lượt, không tính điểm và kết quả.
                (lap, own, &sample[..91]).hash(&mut hasher);
                if seen.insert(hasher.finish()) {
                    kept.extend_from_slice(sample);
                }
            }
            println!(
                "{file}: giữ {} trên {}",
                kept.len() / BYTES,
                bytes.len() / BYTES
            );
            bytes = kept;
        }
        let first = samples.len();
        samples.extend(bytes.chunks_exact(BYTES).map(|b| unpack(b, 1.0)));
        if let Some((share, _)) =
            mixed.filter(|(_, whose)| whose.split('+').any(|part| file.contains(part)))
        {
            mix_result(&mut samples[first..], share);
        }
        // Chỉ tệp tự đấu mới ghi các thế theo thứ tự trong ván.
        let ordered = source::check(&[file], Kind::Own).is_ok();
        if let Some(far) = back.filter(|_| ordered && file.contains(whose)) {
            look_back(&mut samples[first..], far);
        }
    }
    // Phần để đo lấy ở cuối. `XAO=1` thì phần đó gồm các đoạn rải đều mọi kho, không chỉ kho cuối cùng: đo
    // trên một kho cũ thì vòng học nào nghiêng về ván mới cũng bị coi là kém và bị bỏ.
    if std::env::var_os("XAO").is_some() {
        const BLOCK: usize = 1_024;
        let (mut train, mut held) = (Vec::with_capacity(samples.len()), Vec::new());
        for (index, block) in samples.chunks(BLOCK).enumerate() {
            if index % 20 == 10 {
                held.extend_from_slice(block);
            } else {
                train.extend_from_slice(block);
            }
        }
        train.append(&mut held);
        samples = train;
    }
    println!("{} thế", samples.len());
    let recipe = Recipe {
        epochs: epochs.parse()?,
        batch: 4_096,
        // `fit` tự giảm mười lần khi học tiếp.
        rate: rate.parse::<f32>()? * if player.is_some() { 10.0 } else { 1.0 },
        trust: trust.parse()?,
        threads: cores(),
        // `NGO=1`: học thêm đầu vào quân nào đang bị dọa.
        marks: std::env::var_os("NGO").is_some(),
        ..Recipe::default()
    };
    let started = Instant::now();
    let from = player.as_ref().map(|p| &*p.net);
    let done = fit(from, &samples, recipe, |epoch, miss| {
        println!("vòng {}: {miss:.6}, {:.0?}", epoch + 1, started.elapsed());
        true
    });
    println!("chưa luyện: {:.6}", done.held_out[0]);
    // Mạng cha đã học phần để riêng ở đợt trước nên sai số ở đó thấp giả. Khi ấy lấy vòng cuối rồi để
    // trận đấu phân xử.
    let net = if std::env::var_os("CUOI").is_some() {
        &done.last
    } else {
        &done.net
    };
    fs::write(out, net.to_bytes())?;
    let parent = from.map(|net| net.to_bytes());
    source::record_net(Path::new(out), parent.as_deref(), &sources)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lessons_flow_back_from_the_end() {
        let sample = |red_to_move, score, result| Sample {
            board: *Position::initial().board(),
            red_to_move,
            score,
            result,
        };
        // Đỏ thắng ván này dù lúc đầu tưởng ngang nhau.
        let mut game = [
            sample(true, 0, 2),
            sample(false, 0, 0),
            sample(true, 300, 2),
        ];
        look_back(&mut game, 0.5);
        assert!(game[2].score > 300 && game[1].score < 0 && game[0].score > 0);
        assert!(game[0].score < game[2].score);
        let mut mixed = [sample(true, 0, 2), sample(true, 0, Sample::STOPPED)];
        mix_result(&mut mixed, 0.5);
        assert!(mixed[0].score > 250 && mixed[1].score == 0);
        let mut still = [sample(true, 40, 1)];
        look_back(&mut still, 0.0);
        assert_eq!(still[0].score, 40);
    }
}
