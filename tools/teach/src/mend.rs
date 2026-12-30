//! Ván hai ghế cùng sửa: đánh hết một ván, bên thua (hay bên để tuột thế thắng) lùi về chỗ cuối cùng còn
//! nước giữ được, đi lại từ đó, rồi tới lượt bên kia. Cứ thế tới khi không ai sửa được nữa.
//!
//! Kết quả ghi cho mỗi thế vì vậy là kết quả sau khi hai bên đã sửa sai, không phải của một ván có lỗi. Phần
//! ván bị bỏ đi cũng được ghi, vì từ chỗ sai trở đi thì đúng là thua.

use std::{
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
    CancelToken, Finish, Limits, Options, Report, Searcher,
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
/// Từng hơn chừng này mà chỉ hòa thì coi như để tuột đường thắng.
const AHEAD: i32 = 120;
/// Khi sắp lặp lại thế cũ, nghĩ lại một lần mà chê hòa chừng này điểm.
const DISLIKE: i32 = 60;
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
        self.look_with(pos, nodes, self.player.options)
    }

    fn look_with(
        &mut self,
        pos: &Position,
        nodes: u64,
        options: Options,
    ) -> Option<(Move, Report)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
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
            let mut played = step(pos, mv, &report);
            // Chưa bí mà đi lại thế cũ thì tìm đường khác. Điểm ghi lại vẫn là điểm thật, chỉ nước đi đổi.
            if returns(pos, mv) && report.value > HOLDS {
                let mut options = self.player.options;
                options.tune.dislike_draw = DISLIKE;
                if let Some((other, _)) = self.look_with(pos, nodes, options) {
                    played.mv = other;
                }
            }
            let mv = played.mv;
            line.push(played);
            pos.make(mv);
        }
    }
}

/// Đi `mv` thì trở lại một thế đã gặp.
fn returns(pos: &Position, mv: Move) -> bool {
    let mut next = pos.clone();
    next.make(mv);
    next.repetitions() > 1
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

/// Các lần sửa của một ván hay cả đợt.
#[derive(Clone, Copy, Default)]
struct Mends {
    /// Ván hòa mà một bên từng có đường thắng, và ván hòa thật.
    draws: [u64; 2],
    /// Thua thành hòa, thua thành thắng, hòa thành thắng, đi lại mà không khá hơn.
    turned: [u64; 4],
}

impl Mends {
    fn add(&mut self, other: &Self) {
        let ours = self.draws.iter_mut().chain(&mut self.turned);
        for (sum, one) in ours.zip(other.draws.iter().chain(&other.turned)) {
            *sum += one;
        }
    }
}

/// Lùi ván về chỗ bên `red` còn được từ `least` trở lên mà có nước khác giữ được điều đó. `pos` ở cuối
/// `line`, và trở lại đúng chỗ ấy khi không tìm được.
fn better(
    table: &mut Table,
    pos: &mut Position,
    line: &[Step],
    own: impl Fn(usize) -> bool,
    least: i32,
) -> Option<(usize, Step)> {
    let last = (0..line.len())
        .rev()
        .find(|&i| own(i) && line[i].score >= least)?;
    // Chỗ sai thường nằm ngay sau hay ngay trước chỗ điểm còn ổn.
    let around = (0..line.len().min(last + 3))
        .rev()
        .filter(|&i| own(i))
        .take(LOOKS);
    let mut at = line.len();
    for i in around {
        while at > i {
            pos.unmake();
            at -= 1;
        }
        let Some((mv, report)) = table.look(pos, table.nodes * LONGER) else {
            break;
        };
        if mv != line[i].mv && report.value >= least {
            return Some((i, step(pos, mv, &report)));
        }
    }
    line[at..].iter().for_each(|step| pos.make(step.mv));
    None
}

/// Một ván từ `begin`, sửa tới khi không ai sửa được nữa.
fn mended(table: &mut Table, begin: &Position) -> (Vec<Sample>, Mends) {
    let mut out = Vec::new();
    let mut line: Vec<Step> = Vec::new();
    let mut pos = begin.clone();
    let mut winner = table.play_on(&mut pos, &mut line);
    let mut mends = Mends::default();
    let first_red = begin.turn() == Color::Red;
    let red_at = |i: usize| i.is_multiple_of(2) == first_red;
    for _ in 0..ROUNDS {
        // Ai cần sửa, và điểm nào thì coi như chưa hỏng. Ván hòa thì cả hai bên đều có thể đã bỏ lỡ.
        let seats = match winner {
            Some(Winner::Red) => vec![(false, HOLDS)],
            Some(Winner::Black) => vec![(true, HOLDS)],
            Some(Winner::Draw) => {
                let most = |red| {
                    let own = line.iter().enumerate().filter(|&(i, _)| red_at(i) == red);
                    own.map(|(_, step)| step.score).max().unwrap_or(0)
                };
                let mut seats = vec![(most(true), true), (most(false), false)];
                seats.sort_by_key(|&(most, _)| -most);
                seats.retain(|&(most, _)| most >= AHEAD);
                mends.draws[usize::from(seats.is_empty())] += 1;
                let seats = seats.into_iter();
                seats.map(|(_, red)| (red, AHEAD * 3 / 4)).collect()
            }
            None => break,
        };
        let found = seats.into_iter().find_map(|(red, least)| {
            better(table, &mut pos, &line, |i| red_at(i) == red, least).map(|found| (red, found))
        });
        let Some((red, (at, better))) = found else {
            break;
        };
        let lost = line.split_off(at);
        keep(&lost[1..], winner, &mut out);
        pos.make(better.mv);
        line.push(better);
        let points = |winner| match winner {
            Some(Winner::Red) => 2 * i32::from(red),
            Some(Winner::Black) => 2 * i32::from(!red),
            _ => 1,
        };
        let before = points(winner);
        winner = table.play_on(&mut pos, &mut line);
        let turned = match (before, points(winner)) {
            (0, 1) => 0,
            (0, 2) => 1,
            (1, 2) => 2,
            _ => 3,
        };
        mends.turned[turned] += 1;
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
    let [games, total] = [0; 2].map(AtomicU64::new);
    let all = Mutex::new(Mends::default());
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
            all.lock().map_err(|_| "một luồng bị lỗi")?.add(&more);
            total.fetch_add(samples.len() as u64, Ordering::Relaxed);
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    let Mends { draws, turned } = all.into_inner().map_err(|_| "một luồng bị lỗi")?;
    let ([missed, real], [held, won, broke, same]) = (draws, turned);
    println!(
        "{} ván, {} thế. Lần sửa: thua thành hòa {held}, thua thành thắng {won}, hòa thành thắng {broke}, không khá hơn {same}. Ván hòa: {missed} có đường thắng bỏ lỡ, {real} hòa thật. Hạt giống tiếp theo: {}",
        games.into_inner(),
        total.into_inner(),
        next.into_inner()
    );
    Ok(())
}
