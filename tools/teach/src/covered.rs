//! Tự đấu và luyện mạng cho cờ úp. Chỉ học từ ván của chính engine.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use dt_engine::{
    CancelToken, Limits,
    co_up::{
        Searcher, arena,
        net::{HIDDEN, INPUT_MOST, INPUTS, Net, Seen, on},
    },
    learn::random,
};

use crate::{Result, source};

const STAGES: usize = 8;
const SCALE: f32 = 400.0;
const QA: f32 = 255.0;
const QB: f32 = 64.0;
const BIAS: usize = INPUTS * HIDDEN;
const OUTPUT: usize = BIAS + HIDDEN;
const LAST: usize = OUTPUT + STAGES * 2 * HIDDEN;
const WEIGHTS: usize = LAST + STAGES;
/// 90 ô, bên đi, 12 số quân chưa rõ, điểm giá quân, điểm tìm được, kết quả của bên đi 0–2.
const BYTES: usize = 90 + 1 + 12 + 2 + 2 + 1;
/// Điểm cao hơn thì ván đã ngã ngũ, không còn gì để học.
const CLEAR: i32 = 2_500;

/// Thế không nằm trên đường ván đã đánh, nên chỉ học theo điểm.
const NO_RESULT: u8 = 3;

fn jobs() -> usize {
    let asked = std::env::var("CINO_JOBS").ok().and_then(|n| n.parse().ok());
    asked.unwrap_or_else(|| thread::available_parallelism().map_or(1, usize::from))
}

fn load(path: &str) -> Result<Option<Arc<Net>>> {
    if path == "-" {
        return Ok(None);
    }
    let net = Net::from_bytes(&fs::read(path)?).ok_or("không phải mạng cờ úp")?;
    Ok(Some(Arc::new(net)))
}

fn write(seen: &Seen, score: i32, result: u8, into: &mut Vec<u8>) {
    into.extend(seen.board.iter().map(|&cell| cell as u8));
    into.push(u8::from(seen.black));
    into.extend(seen.unseen.iter().flatten());
    into.extend(seen.plain.to_le_bytes());
    into.extend((score as i16).to_le_bytes());
    into.push(result);
}

/// Tự đấu `games` ván, mỗi nước `nodes` nút, ghi các thế yên tĩnh vào `out`.
fn own(net: &str, nodes: u64, peek: u64, games: u64, seed: u64, out: &Path) -> Result<()> {
    let (net, hat) = (load(net)?, seed.to_string());
    let parts = Mutex::new(Vec::new());
    let (next, count) = (AtomicU64::new(0), AtomicU64::new(0));
    let ends = [const { AtomicU64::new(0) }; 3];
    thread::scope(|scope| {
        for _ in 0..jobs() {
            scope.spawn(|| {
                loop {
                    let game = next.fetch_add(1, Ordering::Relaxed);
                    if game >= games {
                        break;
                    }
                    // Bảng nhớ mới cho mỗi ván, để ván nào cũng ra y hệt khi chạy lại.
                    let mut searcher = Searcher::new(4 << 20);
                    searcher.net.clone_from(&net);
                    searcher.peek = peek > 0;
                    let mut marker = Searcher::new(1 << 20);
                    marker.net.clone_from(&net);
                    let look = Limits {
                        nodes: peek,
                        ..Limits::default()
                    };
                    let mut inside: Vec<(Seen, i32)> = Vec::new();
                    let limits = Limits {
                        nodes,
                        ..Limits::default()
                    };
                    let mut seen: Vec<(Seen, i32)> = Vec::new();
                    let seed = seed * 100_000_000 + game;
                    // Số nước đi bừa đầu ván đổi theo ván, để gặp nhiều loại thế.
                    let end = arena::play(seed, (game % 7) as usize, |_, view| {
                        let cancel = CancelToken::default();
                        let best = searcher.search(view, limits, &cancel, |_| {})?;
                        // Thế ở cuối đường tính là chỗ mạng thật sự phải chấm. Tìm lại nó để có điểm. Đang
                        // có quân để ăn thì điểm nằm ở nước ăn, không ở thế, nên không lấy: học cả
                        // những thế đó thì mạng thua hẳn mạng mẹ.
                        if let Some(leaf) = searcher.peeked.take()
                            && let Some(found) = marker.search(&leaf, look, &cancel, |_| {})
                            && leaf.board()[usize::from(found.mv.to())] == 0
                            && found.value.abs() < CLEAR
                        {
                            inside.push((leaf.seen(), found.value));
                        }
                        let quiet = view.board()[usize::from(best.mv.to())] == 0;
                        if quiet && !view.in_check() && best.value.abs() < CLEAR {
                            seen.push((view.seen(), best.value));
                            let after = view.seen_after_flip(best.mv);
                            seen.extend(after.map(|after| (after, -best.value)));
                        }
                        Some(best.mv)
                    });
                    let mut bytes = Vec::with_capacity(seen.len() * BYTES);
                    for (seen, score) in &seen {
                        let result = if seen.black {
                            2 - end.points
                        } else {
                            end.points
                        };
                        write(seen, *score, result, &mut bytes);
                    }
                    for (seen, score) in &inside {
                        write(seen, *score, NO_RESULT, &mut bytes);
                    }
                    ends[usize::from(end.points)].fetch_add(1, Ordering::Relaxed);
                    count.fetch_add((seen.len() + inside.len()) as u64, Ordering::Relaxed);
                    parts
                        .lock()
                        .expect("không luồng nào lỗi")
                        .push((game, bytes));
                }
            });
        }
    });
    // Xếp theo ván, để cùng lệnh thì ra cùng tệp dù chạy mấy luồng.
    let mut parts = parts.into_inner().expect("không luồng nào lỗi");
    parts.sort_unstable();
    let bytes: Vec<u8> = parts.into_iter().flat_map(|(_, bytes)| bytes).collect();
    fs::write(out, &bytes)?;
    record(
        out,
        &bytes,
        net.as_deref(),
        &format!("{nodes}, thế cuối đường tính {peek}"),
        &hat,
    )?;
    let [black, drawn, red] = ends.map(AtomicU64::into_inner);
    let count = count.into_inner();
    println!("{games} ván: Đỏ thắng {red}, hòa {drawn}, Đen thắng {black}; {count} thế");
    Ok(())
}

/// Tệp bản kê nằm cạnh tệp dữ liệu hay tệp mạng.
fn beside(file: &Path) -> PathBuf {
    let mut path = file.as_os_str().to_owned();
    path.push(".nguon");
    path.into()
}

/// Ghi ai đã chấm các thế này. Chỉ có engine cờ úp của dự án, chưa bao giờ có thầy ngoài.
fn record(file: &Path, bytes: &[u8], net: Option<&Net>, nodes: &str, seed: &str) -> Result<()> {
    let (name, hash) = net.map_or(("giá quân".into(), "không có".into()), |net| {
        (net.id(), source::hash_bytes(&net.to_bytes()))
    });
    let here = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"));
    let text = format!(
        "sha256 = {}\nso_the = {}\nloai = own-co-up\nmang = {name}\nmang_sha256 = {hash}\nengine = {}\n\
         nut = {nodes}\nhat_giong = {seed}\nngay = {}\n",
        source::hash_bytes(bytes),
        bytes.len() / BYTES,
        source::commit(here),
        source::today(),
    );
    Ok(fs::write(beside(file), text)?)
}

/// Mã của tệp dữ liệu, sau khi thấy nó khớp bản kê và đúng là ván cờ úp của mình.
fn checked(file: &str, bytes: &[u8]) -> Result<String> {
    let text = fs::read_to_string(beside(Path::new(file)))
        .map_err(|_| format!("{file} không có bản kê nguồn gốc"))?;
    let hash = source::hash_bytes(bytes);
    let has = |line: String| text.lines().any(|l| l == line);
    if !has("loai = own-co-up".into()) || !has(format!("sha256 = {hash}")) {
        return Err(format!("{file} không khớp bản kê").into());
    }
    Ok(format!(
        "du_lieu = {hash} {} own-co-up\n",
        bytes.len() / BYTES
    ))
}

struct Row {
    on: [[u16; 62]; 2],
    count: usize,
    stage: usize,
    plain: f32,
    target: f32,
}

fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

const WIDTH: f32 = 300.0;

fn row(bytes: &[u8], trust: f32, mirror: bool) -> Row {
    let mut board = [0; 90];
    let mut pieces = 0;
    for (sq, &cell) in bytes[..90].iter().enumerate() {
        let to = if mirror { sq / 9 * 9 + 8 - sq % 9 } else { sq };
        board[to] = cell as i8;
        pieces += usize::from(cell != 0);
    }
    let black = usize::from(bytes[90]);
    let mut unseen = [[0; 6]; 2];
    unseen
        .iter_mut()
        .zip(bytes[91..103].chunks_exact(6))
        .for_each(|(to, from)| to.copy_from_slice(from));
    let number = |at: usize| f32::from(i16::from_le_bytes([bytes[at], bytes[at + 1]]));
    let mut row = Row {
        on: [[0; 62]; 2],
        count: 0,
        stage: ((pieces.max(1) - 1) / 4).min(STAGES - 1),
        plain: number(103),
        target: trust * sigmoid(number(105) / WIDTH) + (1.0 - trust) * f32::from(bytes[107]) / 2.0,
    };
    on(&board, &unseen, |both| {
        row.on[0][row.count] = both[black] as u16;
        row.on[1][row.count] = both[1 - black] as u16;
        row.count += 1;
    });
    row
}

fn forward(weights: &[f32], row: &Row) -> ([[f32; HIDDEN]; 2], f32) {
    let mut sums = [[0.0; HIDDEN]; 2];
    let mut out = weights[LAST + row.stage];
    for (side, sums) in sums.iter_mut().enumerate() {
        sums.copy_from_slice(&weights[BIAS..OUTPUT]);
        for &feature in &row.on[side][..row.count] {
            let input = &weights[usize::from(feature) * HIDDEN..][..HIDDEN];
            sums.iter_mut().zip(input).for_each(|(s, w)| *s += w);
        }
        let output = &weights[OUTPUT + (row.stage * 2 + side) * HIDDEN..][..HIDDEN];
        let mut parts = [0.0; 8];
        for (sums, output) in sums.chunks_exact(8).zip(output.chunks_exact(8)) {
            for i in 0..8 {
                let on = sums[i].clamp(0.0, 1.0);
                parts[i] += on * on * output[i];
            }
        }
        out += parts.iter().sum::<f32>();
    }
    (sums, row.plain + out * SCALE)
}

fn backward(weights: &[f32], row: &Row, slope: &mut [f32]) {
    let (sums, value) = forward(weights, row);
    let guess = sigmoid(value / WIDTH);
    let pull = 2.0 * (guess - row.target) * guess * (1.0 - guess) * SCALE / WIDTH;
    slope[LAST + row.stage] += pull;
    for (side, sums) in sums.iter().enumerate() {
        let at = OUTPUT + (row.stage * 2 + side) * HIDDEN;
        let mut back = [0.0; HIDDEN];
        let output = &weights[at..][..HIDDEN];
        let slopes = slope[at..][..HIDDEN].iter_mut();
        for (((slope, back), sum), weight) in slopes.zip(&mut back).zip(sums).zip(output) {
            let on = sum.clamp(0.0, 1.0);
            *slope += pull * on * on;
            *back = if *sum < 1.0 {
                pull * weight * 2.0 * on
            } else {
                0.0
            };
        }
        let into = |slope: &mut [f32]| slope.iter_mut().zip(&back).for_each(|(s, b)| *s += b);
        into(&mut slope[BIAS..OUTPUT]);
        for &feature in &row.on[side][..row.count] {
            into(&mut slope[usize::from(feature) * HIDDEN..][..HIDDEN]);
        }
    }
}

fn start(from: Option<&Net>, seed: u64) -> Vec<f32> {
    if let Some(net) = from {
        let hidden = net
            .input
            .iter()
            .chain(&net.bias)
            .map(|&w| f32::from(w) / QA);
        let output = net.output.iter().map(|&w| f32::from(w) / QB);
        let last = net.output_bias.iter().map(|&b| b as f32 / (QA * QB));
        return hidden.chain(output).chain(last).collect();
    }
    let mut below = random(seed);
    let mut any = || (below(2_001) as f32 / 1_000.0 - 1.0) * 0.1;
    let mut weights: Vec<f32> = (0..WEIGHTS).map(|_| any()).collect();
    weights[BIAS..OUTPUT].fill(0.3);
    weights[OUTPUT..].fill(0.0);
    weights
}

fn round(weights: &[f32]) -> Net {
    let part = |from: usize, to: usize, unit: f32, most: f32| -> Vec<i16> {
        let whole = |w: &f32| (w * unit).round().clamp(-most, most) as i16;
        weights[from..to].iter().map(whole).collect()
    };
    Net {
        input: part(0, BIAS, QA, INPUT_MOST.into()),
        bias: part(BIAS, OUTPUT, QA, INPUT_MOST.into()),
        output: part(OUTPUT, LAST, QB, 127.0),
        output_bias: weights[LAST..]
            .iter()
            .map(|b| (b * QA * QB).round() as i32)
            .collect(),
    }
}

/// Luyện từ `from`, hoặc từ đầu khi `-`. Một phần hai mươi cuối mỗi tệp để riêng đo sai số; tệp ghi theo ván nên
/// hai phần gần như không chung ván.
fn fit(from: &str, out: &Path, epochs: usize, rate: f32, trust: f32, files: &[&str]) -> Result<()> {
    let from = load(from)?;
    let mother = from
        .as_deref()
        .map(|net| source::hash_bytes(&net.to_bytes()));
    let mut lineage = format!(
        "me_sha256 = {}\nvong = {epochs}\nbuoc = {rate}\nhoc_theo_diem = {trust}\n",
        mother.unwrap_or("không có".into())
    );
    let (mut train, mut held) = (Vec::new(), Vec::new());
    for file in files {
        let bytes = fs::read(file)?;
        lineage += &checked(file, &bytes)?;
        let count = bytes.len() / BYTES;
        let (learn, rest) = bytes.split_at((count - count / 20) * BYTES);
        train.extend_from_slice(learn);
        held.extend_from_slice(rest);
    }
    let train = train.as_chunks::<BYTES>().0;
    let held = held.as_chunks::<BYTES>().0;
    let threads = jobs();
    let loss = |weights: &[f32]| {
        let error = |bytes: &[u8; BYTES]| {
            let row = row(bytes, trust, false);
            f64::from((sigmoid(forward(weights, &row).1 / WIDTH) - row.target).powi(2))
        };
        let size = held.len().div_ceil(threads).max(1);
        let total: f64 = thread::scope(|scope| {
            let parts = held.chunks(size);
            let parts: Vec<_> = parts
                .map(|part| scope.spawn(move || part.iter().map(error).sum::<f64>()))
                .collect();
            parts
                .into_iter()
                .map(|p| p.join().expect("không lỗi"))
                .sum()
        });
        total / held.len().max(1) as f64
    };
    let mut weights = start(from.as_deref(), 1);
    println!(
        "{} thế học, {} thế để riêng, sai số đầu {:.6}",
        train.len(),
        held.len(),
        loss(&weights)
    );
    let (mut speed, mut size) = (vec![0.0f32; WEIGHTS], vec![0.0f32; WEIGHTS]);
    let mut slopes = vec![vec![0.0f32; WEIGHTS]; threads];
    let mut order: Vec<u32> = (0..train.len() as u32).collect();
    let mut below = random(0xc0_0b);
    const BATCH: usize = 4_096;
    let mut best = f64::INFINITY;
    let steps = (train.len().div_ceil(BATCH) * epochs).max(1);
    let mut step = 0i32;
    for epoch in 1..=epochs {
        for i in (1..order.len()).rev() {
            order.swap(i, below(i + 1));
        }
        for batch in order.chunks(BATCH) {
            step += 1;
            let flips = below(usize::MAX) as u64;
            let share = batch.len().div_ceil(threads);
            thread::scope(|scope| {
                for (part, slope) in batch.chunks(share).zip(&mut slopes) {
                    let weights = &weights;
                    scope.spawn(move || {
                        slope.fill(0.0);
                        for &i in part {
                            let mirror = (flips >> (i % 64)) & 1 == 1;
                            backward(weights, &row(&train[i as usize], trust, mirror), slope);
                        }
                    });
                }
            });
            let done = step as f32 / steps as f32;
            let now = rate * (0.02 + 0.49 * (1.0 + (done * std::f32::consts::PI).cos()));
            let now = now * (1.0 - 0.999f32.powi(step)).sqrt() / (1.0 - 0.9f32.powi(step));
            let used = batch.len().div_ceil(share);
            let (first, rest) = slopes[..used]
                .split_first_mut()
                .expect("có ít nhất một phần");
            for other in rest {
                first
                    .iter_mut()
                    .zip(other.iter())
                    .for_each(|(a, b)| *a += b);
            }
            let count = batch.len() as f32;
            for (((w, g), v), s) in weights.iter_mut().zip(first).zip(&mut speed).zip(&mut size) {
                let g = *g / count;
                *v = 0.9 * *v + 0.1 * g;
                *s = 0.999 * *s + 0.001 * g * g;
                *w -= now * *v / (s.sqrt() + 1e-8);
            }
            let most = f32::from(INPUT_MOST) / QA;
            weights[..OUTPUT]
                .iter_mut()
                .for_each(|w| *w = w.clamp(-most, most));
            weights[OUTPUT..LAST]
                .iter_mut()
                .for_each(|w| *w = w.clamp(-127.0 / QB, 127.0 / QB));
        }
        let now = loss(&weights);
        println!("vòng {epoch}: {now:.6}");
        // Giữ vòng đoán phần để riêng đúng nhất, vì học lâu quá thì mạng thuộc lòng.
        if now < best {
            best = now;
            let bytes = round(&weights).to_bytes();
            fs::write(out, &bytes)?;
            let hash = source::hash_bytes(&bytes);
            fs::write(
                beside(out),
                format!("sha256 = {hash}\ngiu_vong = {epoch}\n{lineage}"),
            )?;
            println!("giữ {}", round(&weights).id());
        }
    }
    Ok(())
}

/// `own <mạng|-> <nút> <nút chấm thế cuối đường tính, 0 là không lấy> <ván> <đợt> <tệp ra>` hay
/// `fit <mạng|-> <mạng ra> <vòng> <bước học> <phần học theo điểm> <tệp…>`.
pub fn run(args: &[&str]) -> Result<()> {
    match *args {
        ["own", net, nodes, peek, games, seed, out] => {
            let (nodes, peek, games) = (nodes.parse()?, peek.parse()?, games.parse()?);
            own(net, nodes, peek, games, seed.parse()?, Path::new(out))
        }
        ["fit", from, out, epochs, rate, trust, ref files @ ..] if !files.is_empty() => {
            let (epochs, rate, trust) = (epochs.parse()?, rate.parse()?, trust.parse()?);
            fit(from, Path::new(out), epochs, rate, trust, files)
        }
        _ => Err("cách dùng: dt-teach covered own|fit …".into()),
    }
}
