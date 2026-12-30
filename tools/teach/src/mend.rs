//! Ván hai ghế cùng sửa: đánh hết một ván, bên thua (hay bên để tuột thế thắng) lùi về chỗ cuối cùng còn
//! nước giữ được, đi lại từ đó, rồi tới lượt bên kia. Cứ thế tới khi không ai sửa được nữa.
//!
//! Kết quả ghi cho mỗi thế vì vậy là kết quả sau khi hai bên đã sửa sai, không phải của một ván có lỗi. Phần
//! ván bị bỏ đi cũng được ghi, vì từ chỗ sai trở đi thì đúng là thua.

use std::{
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Report, Searcher,
    learn::{Sample, random, start},
};
use dt_rules::{Color, Move, Position, Winner};

use crate::{
    Result,
    arena::Player,
    everywhere, pack,
    source::{self, Kind, Label},
    terms,
};

const LONGEST: usize = 240;
/// Hơn chừng này trong sáu lượt liền thì coi như đã thắng.
const SURE: i32 = 1_800;
/// Bên thua còn từng này trở lên thì coi như còn giữ được.
const HOLDS: i32 = -90;
/// Từng hơn chừng này mà chỉ hòa thì coi như để tuột thế thắng.
const AHEAD: i32 = 200;
/// Nghĩ lại thì nghĩ lâu gấp chừng này.
const LONGER: u64 = 8;
/// Mỗi lần sửa lùi xem nhiều nhất chừng này lượt của bên đó.
const LOOKS: usize = 6;
const ROUNDS: usize = 8;

struct Step {
    mv: Move,
    /// Điểm nhìn từ bên đi nước này.
    score: i32,
    sample: Option<Sample>,
}

struct Table<'a> {
    searcher: Searcher,
    player: &'a Player,
    nodes: u64,
    below: Box<dyn FnMut(usize) -> usize>,
}

impl Table<'_> {
    fn look(&mut self, pos: &Position, nodes: u64) -> Option<(Move, Report)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        let options = self.player.options;
        match self
            .searcher
            .search(pos, terms(), limits, options, &cancel, |_| {})
        {
            Finish::Best { mv, report } => Some((mv, report)),
            _ => None,
        }
    }

    /// Đánh tiếp `line` từ `pos` tới hết ván. Trả về bên thắng, trống khi ván dài quá.
    fn play_on(&mut self, pos: &mut Position, line: &mut Vec<Step>) -> Option<Winner> {
        let mut sure = 0;
        loop {
            if let Some(end) = pos.outcome_under(terms()) {
                return Some(end.winner);
            }
            if pos.ply() >= LONGEST {
                return None;
            }
            // Mỗi nước nghĩ lâu một khác, để hai ván từ cùng một chỗ không giống hệt nhau.
            let nodes = self.nodes * (75 + (self.below)(51) as u64) / 100;
            let (mv, report) = self.look(pos, nodes)?;
            let ahead = report.value * i32::from(pos.turn().sign());
            sure = match ahead {
                SURE.. => sure.max(0) + 1,
                _ if ahead <= -SURE => sure.min(0) - 1,
                _ => 0,
            };
            if sure >= 6 {
                return Some(Winner::Red);
            }
            if sure <= -6 {
                return Some(Winner::Black);
            }
            line.push(step(pos, mv, &report));
            pos.make(mv);
        }
    }
}

fn step(pos: &Position, mv: Move, report: &Report) -> Step {
    let calm = pos.board()[usize::from(mv.to())] == 0 && !pos.in_check();
    let sample = (calm && report.value.abs() < 3_000 && report.depth >= 2).then(|| Sample {
        board: *pos.board(),
        red_to_move: pos.turn() == Color::Red,
        score: report.value as i16,
        result: Sample::STOPPED,
    });
    Step {
        mv,
        score: report.value,
        sample,
    }
}

/// Ghi các thế của `steps` với kết quả `winner`.
fn keep(steps: &[Step], winner: Option<Winner>, out: &mut Vec<Sample>) {
    for sample in steps.iter().filter_map(|step| step.sample) {
        let red_view = match winner {
            None => Sample::STOPPED,
            Some(Winner::Draw) => 1,
            Some(Winner::Red) => 2 * u8::from(sample.red_to_move),
            Some(Winner::Black) => 2 * u8::from(!sample.red_to_move),
        };
        out.push(Sample {
            result: red_view,
            ..sample
        });
    }
}

/// Một ván từ `begin`, sửa tới khi không ai sửa được nữa. Trả về các thế và số lần sửa được.
fn mended(table: &mut Table, begin: &Position) -> (Vec<Sample>, u64) {
    let mut out = Vec::new();
    let mut line: Vec<Step> = Vec::new();
    let mut pos = begin.clone();
    let mut winner = table.play_on(&mut pos, &mut line);
    let mut mends = 0;
    let first_red = begin.turn() == Color::Red;
    let red_at = |i: usize| i.is_multiple_of(2) == first_red;
    for _ in 0..ROUNDS {
        // Ai cần sửa, và điểm nào thì coi như chưa hỏng.
        let (red, least) = match winner {
            Some(Winner::Red) => (false, HOLDS),
            Some(Winner::Black) => (true, HOLDS),
            Some(Winner::Draw) => {
                let most = |red| {
                    let own = line.iter().enumerate().filter(|&(i, _)| red_at(i) == red);
                    own.map(|(_, step)| step.score).max().unwrap_or(0)
                };
                let red = most(true) > most(false);
                if most(red) < AHEAD {
                    break;
                }
                (red, AHEAD * 3 / 4)
            }
            None => break,
        };
        let own = |i: &usize| red_at(*i) == red;
        let Some(last) = (0..line.len())
            .rev()
            .filter(own)
            .find(|&i| line[i].score >= least)
        else {
            break;
        };
        // Chỗ sai thường nằm ngay sau hay ngay trước chỗ điểm còn ổn.
        let around: Vec<usize> = (0..line.len().min(last + 3))
            .rev()
            .filter(own)
            .take(LOOKS)
            .collect();
        let mut at = line.len();
        let mut found = None;
        for i in around {
            while at > i {
                pos.unmake();
                at -= 1;
            }
            let nodes = table.nodes * LONGER;
            let Some((mv, report)) = table.look(&pos, nodes) else {
                break;
            };
            if mv != line[i].mv && report.value >= least {
                found = Some(step(&pos, mv, &report));
                break;
            }
        }
        let Some(better) = found else {
            break;
        };
        let lost = line.split_off(at);
        keep(&lost[1..], winner, &mut out);
        pos.make(better.mv);
        line.push(better);
        winner = table.play_on(&mut pos, &mut line);
        mends += 1;
    }
    keep(&line, winner, &mut out);
    (out, mends)
}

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
        nodes: crate::nodes_noted(nodes),
        seed: first.to_string(),
        from: Vec::new(),
    };
    fs::create_dir_all(dir)?;
    let next = AtomicU64::new(first);
    let [games, mends, total] = [0; 3].map(AtomicU64::new);
    everywhere(|worker| {
        let path = Path::new(dir).join(format!("own-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        let mut table = Table {
            searcher: Searcher::with_net(8 << 20, player.net.clone()),
            player: &player,
            nodes,
            below: Box::new(random(first * 64 + worker as u64)),
        };
        while Instant::now() < end {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            let (samples, more) = mended(&mut table, &start(seed, terms()));
            for sample in &samples {
                file.write_all(&pack(sample))?;
            }
            games.fetch_add(1, Ordering::Relaxed);
            mends.fetch_add(more, Ordering::Relaxed);
            total.fetch_add(samples.len() as u64, Ordering::Relaxed);
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    println!(
        "{} ván, {} lần sửa, {} thế. Hạt giống tiếp theo: {}",
        games.into_inner(),
        mends.into_inner(),
        total.into_inner(),
        next.into_inner()
    );
    Ok(())
}
