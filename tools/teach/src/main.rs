//! Luyện bộ đánh giá theo điểm của một engine ngoài, và đo sức với engine đó.
//! Cách dùng từng bước ở `README.md`.

use std::{
    collections::BTreeMap,
    error::Error,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    process::ExitCode,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Options, Searcher,
    learn::{Recipe, Sample, fit, opening, random, start},
};
use dt_rules::{Color, Move, Pace, Position, Ruleset, Terms, Winner};

mod arena;
mod breaks;
mod covered;
mod deepen;
mod exam;
mod glance;
mod kinds;
mod lab;
mod leaves;
mod levels;
mod measure;
mod mend;
mod own;
mod plan;
mod school;
mod seats;
mod serve;
mod shapes;
mod source;
mod trap;
mod turns;
mod uci;
use source::{Kind, Label};
use uci::{Teacher, Uci};

type Result<T> = std::result::Result<T, Box<dyn Error + Send + Sync>>;

/// Dạng một thế trong tệp: 90 ô, 1 nếu Đỏ đến lượt, điểm 16 bit little-endian nhìn từ bên đến
/// lượt, kết quả ván của bên đó (0 thua, 1 hòa, 2 thắng).
const BYTES: usize = 94;
const LONGEST: usize = 240;
/// Bảng nhớ của mỗi bên trong `duel`, MiB. Hai bên bằng nhau.
const DUEL_MB: usize = 32;
/// Hai bên cách nhau chừng này điểm trong sáu lượt liền thì coi như xong ván.
const DECIDED: i32 = 1_200;

const HELP: &str = "cách dùng:
  dt-teach make <Fairy-Stockfish> <giây> <nút> <hạt giống> <thư mục> [số thế lạc mỗi lượt]
  dt-teach fit  <mạng ra> <số vòng> <bước học> <hệ số điểm> <tệp dữ liệu...>
  dt-teach duel <mạng> <fairy|pikafish> <engine> <giới hạn, như 100ms hoặc 5000> <cặp ván> <đợt> [tệp ghi ván]
  dt-teach trial <bên mới> <bên cũ> <giới hạn> <số cặp nhiều nhất> <đợt> <Elo mong đợi>
  dt-teach source <fairy|own> <mạng đã chấm> <commit của engine> <nút> <hạt giống> <ngày> <tệp dữ liệu...>    # ghi bản kê nguồn gốc cho tệp có sẵn
  dt-teach own  <bên> <giây> <nút> <hạt giống> <thư mục>    # engine tự đấu, tự chấm
  dt-teach tune <bên> <mạng ra> <số vòng> <bước học> <phần học theo điểm> <tệp dữ liệu...>
  dt-teach relabel <Fairy-Stockfish> <nút> <giây> <hạt giống> <thư mục> <tệp dữ liệu...>    # chấm lại sâu hơn
  dt-teach deep <tệp thế đã thi> <số nút của thầy> <bên...>    # điểm tĩnh lệch bao nhiêu so với thầy nhìn sâu
  dt-teach check <bên> <tệp dữ liệu>    # sai số của mạng số nguyên
  dt-teach spread <bên> <giới hạn> <tệp dữ liệu>
  dt-teach look <bên> <giới hạn> <FEN> [nước...]
  dt-teach exam-new <số thế> <hạt giống> <tệp thế>
  dt-teach exam <giới hạn> <tệp thế> <fairy|pikafish> <engine> <số nút của thầy> <bên làm mốc> <bên khác...>
  dt-teach depths <giới hạn> <tệp thế> <bên...>    # nhìn sâu trung bình mấy lượt
  dt-teach lure <giới hạn> <tệp thế> <bên chấm> <số nút chấm> <bên làm mốc> <bên khác...>    # nước gài có đáng không
  dt-teach deepen <bên> <nút> <giây> <hạt giống> <thư mục> <dữ liệu tự đấu...>    # tự chấm lại, nghĩ lâu hơn
  dt-teach glance <Fairy-Stockfish> <hạt giống> <thư mục> <dữ liệu...>    # điểm tĩnh của thầy, xem glance.rs
  dt-teach leaves <bên> <giây> <nút> <hạt giống> <thư mục> <dữ liệu tự đấu...>    # thế nằm giữa đường tính, chờ relabel
  dt-teach mend <bên> <giây> <nút> <hạt giống> <thư mục>    # ván mà bên thua được lùi về sửa, hai ghế thay nhau
  dt-teach school <bên> <Fairy-Stockfish> <giây> <nút của mình> <nút của thầy> <hạt giống> <thư mục>    # đánh với thầy, thầy chấm mọi thế
  dt-teach turns <bên> <giây> <nút> <hạt giống> <thư mục> <dữ liệu tự đấu...>    # đứng bên thua, tìm chỗ ngoặt
  dt-teach shapes <tệp ra> <dữ liệu tự đấu...>    # nhóm quân nào hứa thắng mà thật ra hòa
  dt-teach starts <số khai cuộc> <hạt giống>    # bộ khai cuộc cho thước đo chung
  dt-teach measure <giờ[@wxf]> <số nhân> <MB> <tệp khai cuộc> <loại=tệp> <loại=tệp> [tệp ghi ván]    # thước đo chung, xem measure.rs
  dt-teach seats <tệp ghi ván của duel> <bên> <Fairy-Stockfish> <số nút của thầy> <tệp ra>    # mổ ván thua và hòa từ hai ghế
  dt-teach speed <bên> <giới hạn>
  dt-teach ladder <cặp ván> <đợt> <bên...>    # từng nấc sức hơn nhau bao nhiêu điểm
  dt-teach climb <easy|medium|hard|auto> <số ván> <số lần> <người chơi giả...>    # máy theo họ có kịp không
  dt-teach serve <bên>                  # cho 'exe=' dưới đây
  dt-teach spsa <số bắt đầu> <tên=bước,...> <giới hạn> <số bước> <hạt giống> <tệp ghi>
Mỗi bên trong trial: tệp mạng hoặc '-' cho mạng kèm engine, rồi các số cần đổi, như -:probe=150,razor=0,
hoặc exe=<tệp chạy>: một bản dựng khác, được gọi với 'serve -'";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let done = match args[..] {
        [
            "source",
            kind,
            net,
            engine,
            nodes,
            seed,
            date,
            ref files @ ..,
        ] if !files.is_empty() => source_of(kind, net, engine, [nodes, seed], date, files),
        ["make", engine, seconds, nodes, seed, dir] => make(engine, seconds, nodes, seed, dir, "0"),
        ["make", engine, seconds, nodes, seed, dir, strays] => {
            make(engine, seconds, nodes, seed, dir, strays)
        }
        ["fit", out, epochs, rate, scale, ref files @ ..] if !files.is_empty() => {
            learn(out, epochs, rate, scale, files)
        }
        ["trial", new, old, limit, pairs, round, high] => {
            arena::trial([new, old], limit, pairs, round, high)
        }
        ["lab", ref rest @ ..] => lab::run(rest),
        ["breaks", nodes, file, ref sides @ ..] => breaks::run(nodes, file, sides),
        ["plan", side, nodes, seconds, sound, out] => plan::run(side, nodes, seconds, sound, out),
        ["traps", side, plain, foe, limit, theirs, pairs, round] => {
            trap::run([side, plain, foe], limit, theirs, pairs, round)
        }
        ["kinds", fens] => kinds::tags(fens),
        ["kinds", fens, foe, limit, theirs, ref sides @ ..] if !sides.is_empty() => {
            kinds::run(fens, foe, [limit, theirs], sides)
        }
        ["ladder", pairs, round, ref sides @ ..] if sides.len() > 1 => {
            levels::ladder(pairs, round, sides)
        }
        ["climb", level, games, copies, ref players @ ..] if !players.is_empty() => {
            levels::climb(level, games, copies, players)
        }
        ["serve", side] => {
            arena::Player::parse(side).and_then(|p| serve::serve(p.net.as_ref().clone(), p.options))
        }
        ["own", side, seconds, nodes, seed, dir, ref files @ ..] => {
            own::play(side, seconds, nodes, seed, dir, files)
        }
        ["deepen", side, nodes, seconds, seed, dir, ref files @ ..] if !files.is_empty() => {
            deepen::run(side, nodes, seconds, seed, dir, files)
        }
        ["covered", ref rest @ ..] => covered::run(rest),
        ["glance", engine, seed, dir, ref files @ ..] if !files.is_empty() => {
            glance::run(engine, seed, dir, files)
        }
        ["leaves", side, seconds, nodes, seed, dir, ref files @ ..] if !files.is_empty() => {
            leaves::run(side, seconds, nodes, seed, dir, files)
        }
        ["school", side, engine, seconds, ours, theirs, seed, dir] => {
            school::run(side, engine, [seconds, ours, theirs, seed], dir)
        }
        ["mend", side, seconds, nodes, seed, dir] => mend::play(side, seconds, nodes, seed, dir),
        ["turns", side, seconds, nodes, seed, dir, ref files @ ..] if !files.is_empty() => {
            turns::mine(side, seconds, nodes, seed, dir, files)
        }
        ["tune", side, out, epochs, rate, trust, ref files @ ..] if !files.is_empty() => {
            own::tune(side, out, epochs, rate, trust, files)
        }
        ["shapes", out, ref files @ ..] if files.len() > 1 => shapes::build(out, files),
        ["relabel", engine, nodes, seconds, seed, dir, ref files @ ..] if !files.is_empty() => {
            relabel(engine, nodes, seconds, seed, dir, files)
        }
        ["deep", fens, depth, ref sides @ ..] => exam::deep(fens, depth, sides),
        ["check", side, file] => arena::check(side, file),
        ["spread", side, limit, file] => exam::spread(side, limit, file),
        ["look", side, limit, fen, ref moves @ ..] => exam::look(side, limit, fen, moves),
        ["exam-new", count, seed, out] => exam::write(count, seed, out),
        ["exam", limit, fens, teacher, engine, depth, ref sides @ ..] if !sides.is_empty() => {
            exam::run(sides, limit, fens, teacher, engine, depth)
        }
        ["depths", limit, fens, ref sides @ ..] => exam::depths(limit, fens, sides),
        ["lure", limit, fens, judge, nodes, ref sides @ ..] if !sides.is_empty() => {
            exam::lure(limit, fens, judge, nodes, sides)
        }
        ["starts", count, seed] => measure::starts(count, seed),
        ["measure", limit, threads, hash, file, ours, theirs] => {
            measure::run(limit, threads, hash, file, ours, theirs, None)
        }
        ["measure", limit, threads, hash, file, ours, theirs, log] => {
            measure::run(limit, threads, hash, file, ours, theirs, Some(log))
        }
        ["seats", log, side, judge, nodes, out] => seats::run(log, side, judge, nodes, out),
        ["speed", side, limit] => arena::speed(side, limit),
        ["spsa", start, names, limit, steps, seed, log] => {
            arena::spsa(start, names, limit, steps, seed, log)
        }
        ["duel", net, teacher, engine, limit, pairs, round] => {
            duel(net, teacher, engine, limit, pairs, round, None)
        }
        ["duel", net, teacher, engine, limit, pairs, round, log] => {
            duel(net, teacher, engine, limit, pairs, round, Some(log))
        }
        _ => Err(HELP.into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

/// Luật cho mọi ván của công cụ này: luật thường, hoặc luật thi đấu khi có `LUAT=wxf`.
fn terms() -> Terms {
    static WXF: LazyLock<bool> =
        LazyLock::new(|| std::env::var("LUAT").is_ok_and(|word| word == "wxf"));
    let rules = match *WXF {
        true => Ruleset::Wxf2018,
        false => Ruleset::CasualV1,
    };
    Terms::new(rules, Pace::Standard)
}

/// Số nút ghi vào bản kê, kèm luật khi không phải luật thường.
fn nodes_noted(nodes: u64) -> String {
    match terms().ruleset {
        Ruleset::Wxf2018 => format!("{nodes} wxf"),
        _ => nodes.to_string(),
    }
}

/// Số việc làm cùng lúc: mỗi nhân một việc, hoặc `CINO_JOBS` khi mỗi việc tự dùng nhiều nhân.
fn cores() -> usize {
    if let Some(jobs) = std::env::var("CINO_JOBS").ok().and_then(|n| n.parse().ok()) {
        return jobs;
    }
    thread::available_parallelism().map_or(1, usize::from)
}

fn teacher(word: &str) -> Result<Teacher> {
    Teacher::parse(word).ok_or_else(|| format!("không biết thầy {word}").into())
}

/// Chạy `job` trên mọi nhân, trả về lỗi đầu tiên nếu có.
fn everywhere(job: impl Fn(usize) -> Result<()> + Sync) -> Result<()> {
    thread::scope(|scope| {
        let job = &job;
        let workers: Vec<_> = (0..cores()).map(|i| scope.spawn(move || job(i))).collect();
        workers
            .into_iter()
            .try_for_each(|w| w.join().map_err(|_| "một luồng bị lỗi")?)
    })
}

/// Thầy tự đấu từ khai cuộc ngẫu nhiên và tự chấm từng thế. Mỗi lần chạy dùng hạt giống khác thì
/// ra ván khác, nên cứ chạy từng chặng ngắn rồi gom tệp lại.
///
/// Thế lạc là thế trong ván đi thêm một tới ba lượt bất kỳ, rồi thầy chấm. Khi tìm nước, engine gặp
/// toàn những thế như vậy, còn ván của thầy thì gần như không có.
fn make(
    engine: &str,
    seconds: &str,
    nodes: &str,
    seed: &str,
    dir: &str,
    strays: &str,
) -> Result<()> {
    let strays: usize = strays.parse()?;
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let first: u64 = seed.parse()?;
    let label = fairy(engine, nodes, first, Vec::new())?;
    let limit = format!("nodes {}", nodes.parse::<u64>()?);
    fs::create_dir_all(dir)?;
    let (next, total) = (AtomicU64::new(first), AtomicU64::new(0));
    everywhere(|worker| {
        let mut uci = Uci::start(Teacher::Fairy, Path::new(engine)).map_err(|e| e.to_string())?;
        let path = Path::new(dir).join(format!("fairy-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        while Instant::now() < end {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            let samples = lesson(&mut uci, seed, &limit, strays)?;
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

/// Chấm lại các thế đã có bằng thầy nhìn sâu hơn, lấy thế rải đều trong các tệp. Giữ kết quả ván cũ.
fn relabel(
    engine: &str,
    nodes: &str,
    seconds: &str,
    seed: &str,
    dir: &str,
    files: &[&str],
) -> Result<()> {
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let first: u64 = seed.parse()?;
    let limit = format!("nodes {}", nodes.parse::<u64>()?);
    let from = source::known(files)?.into_iter().map(|m| m.sha256);
    let label = fairy(engine, nodes, first, from.collect())?;
    let mut known = Vec::new();
    for file in files {
        known.extend(fs::read(file)?);
    }
    // Mỗi thế một lần, theo thứ tự ngẫu nhiên.
    let mut order: Vec<u32> = (0..(known.len() / BYTES) as u32).collect();
    let mut below = random(first);
    for i in (1..order.len()).rev() {
        order.swap(i, below(i + 1));
    }
    fs::create_dir_all(dir)?;
    let (next, total) = (AtomicU64::new(0), AtomicU64::new(0));
    everywhere(|worker| {
        let mut uci =
            Uci::start_with(Teacher::Fairy, Path::new(engine), 16).map_err(|e| e.to_string())?;
        let path = Path::new(dir).join(format!("fairy-{nodes}-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        while Instant::now() < end {
            let at = next.fetch_add(1, Ordering::Relaxed) as usize;
            let Some(&at) = order.get(at) else {
                break;
            };
            let old = unpack(&known[at as usize * BYTES..][..BYTES], 1.0);
            let fen = fen(&old);
            let pos = Position::from_fen(&fen).map_err(|e| e.to_string())?;
            if pos.outcome_under(terms()).is_some() {
                continue;
            }
            let answer = uci.think(&fen, &[], &limit).map_err(|e| e.to_string())?;
            if let Some(mut new) = calm(&pos, &answer) {
                new.result = old.result;
                file.write_all(&pack(&new))?;
                total.fetch_add(1, Ordering::Relaxed);
            }
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    println!("{} thế", total.into_inner());
    Ok(())
}

/// Ai chấm khi thầy là Fairy-Stockfish ở `engine`, theo đúng tệp mạng nó sẽ đọc.
fn fairy(engine: &str, nodes: &str, seed: u64, from: Vec<String>) -> Result<Label> {
    let engine = Path::new(engine).canonicalize()?;
    let dir = engine.parent().ok_or("thiếu thư mục engine")?;
    let net = uci::network(dir).map_err(|e| e.to_string())?;
    Ok(Label {
        kind: Kind::Fairy,
        net_sha256: source::hash(&dir.join(&net))?,
        net,
        engine: source::commit(&engine),
        nodes: nodes.to_owned(),
        seed: seed.to_string(),
        from,
    })
}

fn source_of(
    kind: &str,
    net: &str,
    engine: &str,
    [nodes, seed]: [&str; 2],
    date: &str,
    files: &[&str],
) -> Result<()> {
    let net = Path::new(net);
    let name = net.file_name().ok_or("thiếu tệp mạng")?;
    let label = Label {
        kind: Kind::parse(kind).ok_or("loại phải là fairy hoặc own")?,
        net: name.to_string_lossy().into_owned(),
        net_sha256: source::hash(net)?,
        engine: engine.to_owned(),
        nodes: nodes.to_owned(),
        seed: seed.to_owned(),
        from: Vec::new(),
    };
    for file in files {
        let done = source::record_on(Path::new(file), &label, date)?;
        println!("{} {} thế {file}", done.sha256, done.samples);
    }
    Ok(())
}

fn fen(sample: &Sample) -> String {
    let rows = (0..10).map(|row| {
        let (mut text, mut empty) = (String::new(), 0);
        for &cell in &sample.board[row * 9..][..9] {
            if cell == 0 {
                empty += 1;
                continue;
            }
            if empty > 0 {
                text += &empty.to_string();
                empty = 0;
            }
            let letter = b"kabnrcp"[usize::from(cell.unsigned_abs()) - 1] as char;
            text.push(if cell > 0 {
                letter.to_ascii_uppercase()
            } else {
                letter
            });
        }
        if empty > 0 {
            text += &empty.to_string();
        }
        text
    });
    let turn = if sample.red_to_move { 'w' } else { 'b' };
    format!("{} {turn} - - 0 1", rows.collect::<Vec<_>>().join("/"))
}

/// Một ván của thầy. Bỏ thế đang bị chiếu, thế có nước bắt quân, và thế đã thấy chiếu hết.
fn lesson(uci: &mut Uci, seed: u64, limit: &str, strays: usize) -> Result<Vec<Sample>> {
    let terms = terms();
    let mut below = random(seed ^ 0x77aa);
    let mut pos = Position::from_fen(&start(seed, terms).fen()).map_err(|e| e.to_string())?;
    let (mut samples, mut sure) = (Vec::new(), 0i32);
    let winner = loop {
        if let Some(end) = pos.outcome_under(terms) {
            break end.winner;
        }
        if pos.ply() > LONGEST {
            break Winner::Draw;
        }
        let answer = uci
            .think(&pos.fen(), &[], limit)
            .map_err(|e| e.to_string())?;
        let red = answer.score * i32::from(pos.turn().sign());
        sure = match red {
            r if r > DECIDED => sure.max(0) + 1,
            r if r < -DECIDED => sure.min(0) - 1,
            _ => 0,
        };
        samples.extend(calm(&pos, &answer));
        for _ in 0..strays {
            let mut stray = pos.clone();
            for _ in 0..=below(3) {
                let moves = stray.legal_moves();
                if moves.is_empty() {
                    break;
                }
                stray.make(moves[below(moves.len())]);
            }
            if stray.in_check() || stray.outcome_under(terms).is_some() {
                continue;
            }
            let answer = uci
                .think(&stray.fen(), &[], limit)
                .map_err(|e| e.to_string())?;
            samples.extend(calm(&stray, &answer));
        }
        match sure {
            6.. => break Winner::Red,
            ..=-6 => break Winner::Black,
            _ => {}
        }
        // Thỉnh thoảng đi bừa ở khai cuộc, để ván đa dạng.
        let mv = if pos.ply() < 30 && below(14) == 0 {
            let moves = pos.legal_moves();
            moves[below(moves.len())]
        } else {
            answer.mv
        };
        pos.try_make(mv).map_err(|e| e.to_string())?;
    };
    for sample in &mut samples {
        sample.result = match winner {
            Winner::Draw => 1,
            Winner::Red => 2 * u8::from(sample.red_to_move),
            Winner::Black => 2 * u8::from(!sample.red_to_move),
        };
    }
    Ok(samples)
}

/// Thế để học, nếu điểm tĩnh của nó nói lên điều gì.
fn calm(pos: &Position, answer: &uci::Answer) -> Option<Sample> {
    let calm = !pos.in_check() && pos.board()[usize::from(answer.mv.to())] == 0;
    (calm && !answer.mate).then(|| Sample {
        board: *pos.board(),
        red_to_move: pos.turn() == Color::Red,
        score: answer.score.clamp(-3_000, 3_000) as i16,
        result: 1,
    })
}

fn pack(sample: &Sample) -> [u8; BYTES] {
    let mut bytes = [0; BYTES];
    for (byte, &cell) in bytes.iter_mut().zip(&sample.board) {
        *byte = cell as u8;
    }
    bytes[90] = u8::from(sample.red_to_move);
    bytes[91..93].copy_from_slice(&sample.score.to_le_bytes());
    bytes[93] = sample.result;
    bytes
}

fn unpack(bytes: &[u8], scale: f32) -> Sample {
    let score = f32::from(i16::from_le_bytes([bytes[91], bytes[92]])) * scale;
    Sample {
        board: std::array::from_fn(|i| bytes[i] as i8),
        red_to_move: bytes[90] == 1,
        score: score.clamp(-3_000.0, 3_000.0) as i16,
        result: bytes[93],
    }
}

/// Luyện từ đầu, chỉ theo điểm của thầy. Phần cuối của tệp cuối cùng để đo sai số.
fn learn(out: &str, epochs: &str, rate: &str, scale: &str, files: &[&str]) -> Result<()> {
    let sources = source::check(files, Kind::Fairy)?;
    let scale: f32 = scale.parse()?;
    let mut samples = Vec::new();
    for file in files {
        let bytes = fs::read(file)?;
        samples.extend(bytes.chunks_exact(BYTES).map(|b| unpack(b, scale)));
    }
    println!("{} thế", samples.len());
    // Thang điểm khớp kết quả ván nhất. Hai thầy lệch nhau ở đây thì chỉnh bằng hệ số điểm.
    for width in [200.0, 300.0, 400.0, 500.0, 650.0, 800.0] {
        let miss = |s: &Sample| {
            let guess = 1.0 / (1.0 + (-f64::from(s.score) / width).exp());
            (guess - f64::from(s.result) / 2.0).powi(2)
        };
        let ended = |s: &&Sample| s.result != Sample::STOPPED;
        let some = || samples.iter().step_by(17).filter(ended);
        let mean = some().map(miss).sum::<f64>() / some().count().max(1) as f64;
        println!("thang {width}: lệch {mean:.4}");
    }
    let recipe = Recipe {
        epochs: epochs.parse()?,
        batch: 4_096,
        rate: rate.parse()?,
        threads: cores(),
        ..Recipe::default()
    };
    let started = Instant::now();
    let done = fit(None, &samples, recipe, |epoch, miss| {
        println!("vòng {}: {miss:.6}, {:.0?}", epoch + 1, started.elapsed());
        true
    });
    println!(
        "chưa luyện: {:.6}. Mạng {}",
        done.held_out[0],
        done.net.id()
    );
    fs::write(out, done.net.to_bytes())?;
    source::record_net(Path::new(out), None, &sources)
}

/// `100ms` hay `2000` nút cho cả hai bên. `100ms:800ms` là bên kia 100 ms, bên mình 800 ms.
fn limits(text: &str) -> Result<(String, Limits)> {
    if let Some((theirs, ours)) = text.split_once(':') {
        return Ok((limits(theirs)?.0, limits(ours)?.1));
    }
    let mut limits = Limits::default();
    let theirs = match text.strip_suffix("ms") {
        Some(ms) => {
            limits.time = Some(Duration::from_millis(ms.parse()?));
            format!("movetime {ms}")
        }
        None => {
            limits.nodes = text.parse()?;
            format!("nodes {text}")
        }
    };
    Ok((theirs, limits))
}

/// Mỗi khai cuộc đánh hai ván đổi màu, hai bên cùng giới hạn, mỗi bên một luồng.
fn duel(
    net: &str,
    name: &str,
    engine: &str,
    limit: &str,
    pairs: &str,
    round: &str,
    log: Option<&str>,
) -> Result<()> {
    let teacher = teacher(name)?;
    let player = arena::Player::parse(net)?;
    let log = log.map(File::create).transpose()?.map(Mutex::new);
    // `100ms@wxf`: cấm chiếu mãi như luật thi đấu, thay vì cho hòa như luật thường.
    let (limit, terms) = match limit.strip_suffix("@wxf") {
        Some(limit) => (limit, Terms::new(Ruleset::Wxf2018, Pace::Standard)),
        None => (limit, terms()),
    };
    let (theirs, ours) = limits(limit)?;
    let (games, round): (u64, u64) = (pairs.parse::<u64>()? * 2, round.parse()?);
    let (next, results) = (AtomicU64::new(0), Mutex::new(([0u32; 3], BTreeMap::new())));
    everywhere(|_| {
        let mut uci =
            Uci::start_with(teacher, Path::new(engine), DUEL_MB).map_err(|e| e.to_string())?;
        let mut searcher = Searcher::with_net(DUEL_MB << 20, player.net.clone());
        loop {
            let game = next.fetch_add(1, Ordering::Relaxed);
            if game >= games {
                return Ok(());
            }
            let from = opening((1 << 41) + round * 1_000_000 + game / 2, 8, crate::terms());
            let side = if game % 2 == 0 {
                Color::Red
            } else {
                Color::Black
            };
            uci.new_game().map_err(|e| e.to_string())?;
            let fen = from.fen();
            let options = player.options;
            let (points, story) = play(
                &mut uci,
                &mut searcher,
                options,
                terms,
                &fen,
                side,
                &theirs,
                ours,
            )?;
            if let Some(log) = &log {
                let mut log = log.lock().map_err(|_| "một luồng bị lỗi")?;
                writeln!(log, "{game}\t{side:?}\t{points}\t{fen}\t{story}")?;
            }
            let mut results = results.lock().map_err(|_| "một luồng bị lỗi")?;
            results.0[points] += 1;
            let reason = story.split('\t').next().unwrap_or_default().to_owned();
            *results.1.entry((points, reason)).or_insert(0u32) += 1;
        }
    })?;
    let ([losses, draws, wins], ends) = results.into_inner().map_err(|_| "một luồng bị lỗi")?;
    let score = (f64::from(wins) + f64::from(draws) / 2.0) / f64::from(losses + draws + wins);
    println!(
        "thắng {wins}, hòa {draws}, thua {losses}, được {:.1}%",
        score * 100.0
    );
    // `TooLong` là hết số lượt cho phép, không phải hòa theo luật.
    for ((points, reason), count) in ends {
        println!(
            "  {} vì {reason}: {count}",
            ["thua", "hòa", "thắng"][points]
        );
    }
    Ok(())
}

/// 0 là mình thua, 1 là hòa, 2 là mình thắng. Kèm lý do hết ván, rồi từng nước với điểm và độ sâu
/// nhìn từ bên đi.
#[allow(clippy::too_many_arguments)]
fn play(
    uci: &mut Uci,
    searcher: &mut Searcher,
    options: Options,
    terms: Terms,
    fen: &str,
    side: Color,
    theirs: &str,
    ours: Limits,
) -> Result<(usize, String)> {
    let mut story = String::new();
    let mut pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
    while pos.ply() <= 300 {
        if let Some(end) = pos.outcome_under(terms) {
            let points = match (end.winner, side) {
                (Winner::Draw, _) => 1,
                (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 2,
                _ => 0,
            };
            return Ok((points, format!("{:?}\t{story}", end.reason)));
        }
        let mv = if pos.turn() == side {
            let cancel = CancelToken::default();
            match searcher.search(&pos, terms, ours, options, &cancel, |_| {}) {
                Finish::Best { mv, report } => {
                    story += &format!("{mv}/{}/{} ", report.value, report.depth);
                    mv
                }
                other => return Err(format!("engine dừng lạ: {other:?}").into()),
            }
        } else {
            let moves: Vec<Move> = pos.moves().collect();
            let answer = uci.think(fen, &moves, theirs).map_err(|e| e.to_string())?;
            story += &format!("{}/{}/{} ", answer.mv, answer.score, answer.depth);
            answer.mv
        };
        pos.try_make(mv).map_err(|e| e.to_string())?;
    }
    Ok((1, format!("TooLong\t{story}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sample_turns_back_into_the_same_position() {
        for seed in 0..50 {
            let pos = opening(seed, 20, terms());
            let sample = Sample {
                board: *pos.board(),
                red_to_move: pos.turn() == Color::Red,
                score: 0,
                result: 1,
            };
            let same = Position::from_fen(&fen(&sample)).unwrap();
            assert_eq!(same.board(), pos.board());
            assert_eq!(same.turn(), pos.turn());
        }
    }
}
