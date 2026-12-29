//! Đứng bên thua mà suy ngược: tìm thế cuối cùng bên thua còn giữ được, nước giữ được và nước nhìn
//! tự nhiên mà thua. Mỗi chỗ ngoặt cho bài học của cả hai bên.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Report, Searcher,
    learn::{Sample, random},
};
use dt_rules::{Color, Move, Position};

use crate::{
    BYTES, Result,
    arena::Player,
    everywhere,
    own::same_game,
    pack,
    source::{self, Kind, Label},
    terms, unpack,
};

/// Bên thua còn từng này điểm trở lên thì coi như còn giữ được.
const HOLDS: i32 = -90;
/// Nước tự nhiên phải kém nước giữ được ít nhất chừng này mới là chỗ ngoặt.
const TURN: i32 = 90;
/// Nước tự nhiên là nước tìm được khi chỉ nhìn chừng này nút.
const GLANCE: u64 = 1_000;
/// Đi theo mỗi đường tính sâu chừng này lượt để lấy thế.
const ALONG: usize = 8;

/// Các thế bên thua đến lượt quanh lúc bắt đầu thua hẳn, của mọi ván trong tệp.
fn suspects(bytes: &[u8]) -> Vec<Sample> {
    let read = |at: usize| unpack(&bytes[at * BYTES..][..BYTES], 1.0);
    let count = bytes.len() / BYTES;
    let (mut found, mut first) = (Vec::new(), 0);
    while first < count {
        let mut game = vec![read(first)];
        while first + game.len() < count {
            let next = read(first + game.len());
            if !same_game(&game[game.len() - 1], &next) {
                break;
            }
            game.push(next);
        }
        first += game.len();
        let red_won = |s: &Sample| (s.result == 2) == s.red_to_move;
        if !matches!(game[0].result, 0 | 2) {
            continue;
        }
        let loser_is_red = !red_won(&game[0]);
        let seen = |s: &Sample| {
            let score = i32::from(s.score);
            if s.red_to_move == loser_is_red {
                score
            } else {
                -score
            }
        };
        let Some(last) = game.iter().rposition(|s| seen(s) >= HOLDS) else {
            continue;
        };
        let around = last.saturating_sub(3)..(last + 3).min(game.len());
        let theirs = game[around]
            .iter()
            .filter(|s| s.red_to_move == loser_is_red);
        found.extend(theirs.cloned());
    }
    found
}

/// Mọi thế yên tĩnh trên đường tính của `report`, mang điểm nhìn sâu của cả đường.
fn along(mut pos: Position, report: &Report, out: &mut Vec<Sample>) {
    let mut score = report.value;
    for (at, &mv) in report.pv.iter().enumerate() {
        let takes = pos.board()[usize::from(mv.to())] != 0;
        // Thế có nước bắt quân ngay hoặc đang bị chiếu thì mạng không phải là người chấm.
        if at < ALONG && !takes && !pos.in_check() {
            out.push(Sample {
                board: *pos.board(),
                red_to_move: pos.turn() == Color::Red,
                score: score.clamp(-3_000, 3_000) as i16,
                result: Sample::STOPPED,
            });
        }
        pos.make(mv);
        score = -score;
    }
}

pub fn mine(
    side: &str,
    seconds: &str,
    nodes: &str,
    seed: &str,
    dir: &str,
    files: &[&str],
) -> Result<()> {
    let sources = source::check(files, Kind::Own)?;
    let player = Player::parse(side)?;
    let (nodes, first): (u64, u64) = (nodes.parse()?, seed.parse()?);
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let mut found = Vec::new();
    for file in files {
        found.extend(suspects(&fs::read(file)?));
    }
    // Ván tự đấu lặp lại nhau, nên mỗi thế chỉ xem một lần, theo thứ tự ngẫu nhiên.
    let mut known = HashSet::new();
    found.retain(|s: &Sample| known.insert((s.board, s.red_to_move)));
    let mut below = random(first);
    for at in (1..found.len()).rev() {
        found.swap(at, below(at + 1));
    }
    println!("{} thế nghi là chỗ ngoặt", found.len());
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
    let list = Path::new(dir).join(format!("cho-ngoat-{first}.tsv"));
    let list = Mutex::new(BufWriter::new(File::create_new(list)?));
    let [tried, turned, total] = [0; 3].map(AtomicU64::new);
    everywhere(|worker| {
        let path = Path::new(dir).join(format!("own-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        let mut searcher = Searcher::with_net(16 << 20, player.net.clone());
        let mut look = |pos: &Position, nodes: u64| {
            let limits = Limits {
                nodes,
                ..Limits::default()
            };
            let cancel = CancelToken::default();
            match searcher.search(pos, terms(), limits, player.options, &cancel, |_| {}) {
                Finish::Best { mv, report } => Some((mv, report)),
                _ => None,
            }
        };
        while Instant::now() < end {
            let index = tried.fetch_add(1, Ordering::Relaxed);
            let Some(sample) = found.get(index as usize) else {
                break;
            };
            let color = if sample.red_to_move {
                Color::Red
            } else {
                Color::Black
            };
            let Ok(pos) = Position::from_board(sample.board, color) else {
                continue;
            };
            let Some((natural, _)) = look(&pos, GLANCE) else {
                continue;
            };
            let Some((holding, held)) = look(&pos, nodes) else {
                continue;
            };
            if natural == holding || held.value < 2 * HOLDS {
                continue;
            }
            let after = |mv: Move| {
                let mut next = pos.clone();
                next.make(mv);
                next
            };
            let Some((_, lost)) = look(&after(natural), nodes) else {
                continue;
            };
            if held.value + lost.value < TURN {
                continue;
            }
            turned.fetch_add(1, Ordering::Relaxed);
            let mut lessons = Vec::new();
            along(pos.clone(), &held, &mut lessons);
            along(after(natural), &lost, &mut lessons);
            total.fetch_add(lessons.len() as u64, Ordering::Relaxed);
            for lesson in &lessons {
                file.write_all(&pack(lesson))?;
            }
            writeln!(
                list.lock().map_err(|_| "lỗi")?,
                "{}\t{holding}\t{}\t{natural}\t{}",
                pos.fen(),
                held.value,
                -lost.value
            )?;
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    list.into_inner().map_err(|_| "lỗi")?.flush()?;
    println!(
        "xem {} thế, {} chỗ ngoặt, {} bài học",
        tried.into_inner().min(found.len() as u64),
        turned.into_inner(),
        total.into_inner()
    );
    Ok(())
}
