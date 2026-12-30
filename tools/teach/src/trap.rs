//! Đo xem gài có làm đối thủ yếu mắc lỗi nhiều hơn không. Mỗi khai cuộc đánh bốn ván: bản thường và
//! bản gài, mỗi bản cầm cả hai màu, trước cùng một đối thủ.

use std::{
    fs,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use dt_engine::{
    CancelToken, Finish, Limits, Options, Report, Searcher, known::Known, learn::opening,
    plan::Plan,
};
use dt_rules::{Color, Move, Position, Winner};

use crate::{Result, arena::Player, everywhere, limits, terms};

/// Đối thủ mất thêm chừng này điểm trong một nước thì tính là mắc lỗi.
const BLUNDER: i32 = 150;
/// Hơn kém quá chừng này thì ván coi như đã ngã ngũ, không đếm lỗi nữa.
const DECIDED: i32 = 800;

#[derive(Clone, Copy, Default, Debug)]
struct Count {
    won: u64,
    drawn: u64,
    lost: u64,
    /// Tổng số lượt của các ván thắng.
    plies: u64,
    /// Nước của mình khi ván còn giằng co, và số nước trong đó là bẫy.
    ours: u64,
    traps: u64,
    /// Lỗi của đối thủ sau một nước thường, và sau một cái bẫy.
    plain_blunders: u64,
    trap_blunders: u64,
    /// Nước lấy từ kho khai cuộc.
    planned: u64,
    /// Số ván tới được một thế trong kho đã biết chắc thắng, lúc tới lượt mình.
    reached: u64,
    /// Thắng, hòa, thua khi cầm Đen.
    black: [u64; 3],
}

pub(crate) fn think(
    searcher: &mut Searcher,
    pos: &Position,
    limits: Limits,
    options: Options,
) -> Result<(Move, Report)> {
    match searcher.search(
        pos,
        terms(),
        limits,
        options,
        &CancelToken::default(),
        |_| {},
    ) {
        Finish::Best { mv, report } => Ok((mv, report)),
        _ => Err("engine dừng lạ".into()),
    }
}

/// Nước mà người hay lơ là đi: phần lớn thì tính kỹ, còn `rush` phần trăm số nước chỉ nhìn một tới
/// bốn lượt rồi đi luôn.
///
/// Khi ván bắt đầu từ thế gốc (`fresh`) thì mười lượt đầu đi vội một nửa số nước, để các ván khác
/// nhau. Ít hơn thì nhiều ván trùng hệt nhau, và số đo thành số của vài ván lặp lại.
pub(crate) fn careless(rush: u64, turn: u64, fresh: bool, pos: &Position) -> Option<Limits> {
    let rush = match (fresh, pos.ply()) {
        (true, 0..10) => rush.max(50),
        _ => rush,
    };
    // Trộn số ván với số lượt để hai bản gặp cùng những lúc lơ là.
    let mut seed = (turn << 20 | pos.ply() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    seed = (seed ^ seed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    seed ^= seed >> 32;
    (seed % 100 < rush).then(|| Limits {
        depth: 1 + (seed / 100 % 4) as u32,
        ..Limits::default()
    })
}

/// Tách `kho.bin@bản` thành kho khai cuộc và phần còn lại.
fn planned(side: &str) -> Result<(Option<Plan>, &str)> {
    let Some((file, side)) = side.split_once('@') else {
        return Ok((None, side));
    };
    let plan = Plan::from_bytes(&fs::read(file)?).ok_or("kho khai cuộc hỏng")?;
    Ok((Some(plan), side))
}

/// Tách `heo=40,rush=30,đối thủ` thành số lượt giả yếu, phần trăm số nước đi vội, và đối thủ.
///
/// `heo=40` là đối thủ giả yếu: bốn mươi lượt đầu đi vội một nửa số nước, rồi đánh hết sức.
pub(crate) fn manner(foe: &str) -> Result<(usize, u64, &str)> {
    let (hidden, foe) = match foe.strip_prefix("heo=") {
        Some(rest) => rest.split_once(',').ok_or("thiếu tên đối thủ")?,
        None => ("0", foe),
    };
    let (rush, foe) = match foe.strip_prefix("rush=") {
        Some(rest) => rest.split_once(',').ok_or("thiếu tên đối thủ")?,
        None => ("0", foe),
    };
    Ok((hidden.parse()?, rush.parse()?, foe))
}

/// `side` là bản gài, `plain` là bản thường, `foe` là đối thủ. `foe` là `first` thì dùng engine gốc,
/// còn `rush=30,…` là đối thủ có 30% số nước đi vội.
pub fn run(sides: [&str; 3], limit: &str, theirs: &str, pairs: &str, round: &str) -> Result<()> {
    let [side, plain, foe] = sides;
    // `kho.bin@bản` là bản đi theo kho khai cuộc. Khi đó mọi ván bắt đầu từ thế gốc.
    let ((base, plain), (plan, side)) = (planned(plain)?, planned(side)?);
    let plans = [base, plan];
    let fresh = plans.iter().any(Option::is_some);
    let ours = [Player::parse(plain)?, Player::parse(side)?];
    let (hidden, rush, foe) = manner(foe)?;
    let foe = (foe != "first").then(|| Player::parse(foe)).transpose()?;
    let ((_, limit), (_, theirs)) = (limits(limit)?, limits(theirs)?);
    let pairs: u64 = pairs.parse()?;
    // Đợt là một số, hoặc là tệp thế cờ: khi đó ván bắt đầu từ các thế ấy, mình cầm cả hai bên.
    let (round, starts) = match round.parse::<u64>() {
        Ok(round) => (round, Vec::new()),
        Err(_) => {
            let text = fs::read_to_string(round)?;
            (0, text.lines().map(str::to_owned).collect::<Vec<_>>())
        }
    };
    let next = AtomicU64::new(0);
    let table = Mutex::new([Count::default(); 2]);
    let gaps = Mutex::new(Vec::new());
    everywhere(|_| {
        loop {
            let turn = next.fetch_add(1, Ordering::Relaxed);
            if turn >= pairs {
                return Ok(());
            }
            let turn = round * 1_000_000 + turn;
            let start = match (fresh, starts.is_empty()) {
                (_, false) => {
                    let fen = &starts[turn as usize % starts.len()];
                    Position::from_fen(fen).map_err(|e| e.to_string())?
                }
                (true, _) => Position::initial(),
                (false, _) => opening((1 << 44) + turn, 8, terms()),
            };
            let mut points = [0u64; 2];
            let mut counts = [Count::default(); 2];
            for (which, player) in ours.iter().enumerate() {
                let (count, points) = (&mut counts[which], &mut points[which]);
                for color in [Color::Red, Color::Black] {
                    let mut mine = player.searcher();
                    let (mut other, options) = match &foe {
                        Some(foe) => (foe.searcher(), foe.options),
                        None => (Searcher::new(4 << 20), Options::FIRST),
                    };
                    let mut rushed = Searcher::new(1 << 20);
                    let mut pos = start.clone();
                    let mut last: Option<(i32, bool)> = None;
                    let mut reached = 0;
                    let winner = loop {
                        if let Some(end) = pos.outcome_under(terms()) {
                            break end.winner;
                        }
                        if pos.ply() >= 240 {
                            break Winner::Draw;
                        }
                        if pos.turn() != color {
                            let rush = if pos.ply() < hidden { 50 } else { rush };
                            let mv = match careless(rush, turn, fresh, &pos) {
                                Some(glance) => think(&mut rushed, &pos, glance, Options::FIRST)?.0,
                                None => think(&mut other, &pos, theirs, options)?.0,
                            };
                            pos.make(mv);
                            continue;
                        }
                        if Known::bundled().moves(pos.key()).is_some() {
                            reached = 1;
                        }
                        let luck = turn.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 20;
                        let planned = plans[which].as_ref();
                        if let Some(mv) =
                            planned.and_then(|plan| plan.pick(&pos, luck + pos.ply() as u64))
                        {
                            count.planned += 1;
                            last = None;
                            pos.make(mv);
                            continue;
                        }
                        let (mv, report) = think(&mut mine, &pos, limit, player.options)?;
                        if let Some((before, trap)) = last
                            && report.value - before >= BLUNDER
                        {
                            *(if trap {
                                &mut count.trap_blunders
                            } else {
                                &mut count.plain_blunders
                            }) += 1;
                        }
                        last = (report.value.abs() < DECIDED)
                            .then_some((report.value, report.trap > 0));
                        if last.is_some() {
                            count.ours += 1;
                            count.traps += u64::from(report.trap > 0);
                        }
                        pos.make(mv);
                    };
                    if std::env::var_os("VAN").is_some() {
                        let end = pos.outcome_under(terms()).map(|end| end.reason);
                        let own = ["thường", "gài"][which];
                        println!(
                            "{turn} {own} {color:?} {winner:?} {end:?} {} {}",
                            pos.ply(),
                            pos.fen()
                        );
                    }
                    count.reached += reached;
                    if color == Color::Black {
                        count.black[match winner {
                            Winner::Black => 0,
                            Winner::Draw => 1,
                            Winner::Red => 2,
                        }] += 1;
                    }
                    match (winner, color) {
                        (Winner::Draw, _) => {
                            count.drawn += 1;
                            *points += 1;
                        }
                        (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => {
                            count.won += 1;
                            count.plies += pos.ply() as u64;
                            *points += 2;
                        }
                        _ => count.lost += 1,
                    }
                }
            }
            let mut table = table.lock().map_err(|e| e.to_string())?;
            for (all, one) in table.iter_mut().zip(counts) {
                all.won += one.won;
                all.drawn += one.drawn;
                all.lost += one.lost;
                all.plies += one.plies;
                all.planned += one.planned;
                all.reached += one.reached;
                for (all, one) in all.black.iter_mut().zip(one.black) {
                    *all += one;
                }
                all.ours += one.ours;
                all.traps += one.traps;
                all.plain_blunders += one.plain_blunders;
                all.trap_blunders += one.trap_blunders;
            }
            let gap = points[1] as f64 - points[0] as f64;
            gaps.lock().map_err(|e| e.to_string())?.push(gap / 4.0);
        }
    })?;
    let table = table.into_inner().map_err(|e| e.to_string())?;
    let part = |a: u64, b: u64| a as f64 / b.max(1) as f64 * 100.0;
    for (name, c) in ["thường", "gài"].iter().zip(table) {
        println!(
            "{name}: {}-{}-{}, {:.1}%, ván thắng dài {} lượt; bẫy {:.1}% số nước; đối thủ lỗi {:.1}% số lượt, \
             sau nước thường {:.1}%, sau bẫy {:.1}%; {:.1} nước mỗi ván theo kho; \
             {} ván tới thế đã biết; riêng cầm Đen {}-{}-{}",
            c.won,
            c.drawn,
            c.lost,
            part(2 * c.won + c.drawn, 2 * (c.won + c.drawn + c.lost)),
            c.plies / c.won.max(1),
            part(c.traps, c.ours),
            part(c.plain_blunders + c.trap_blunders, c.ours),
            part(c.plain_blunders, c.ours - c.traps),
            part(c.trap_blunders, c.traps),
            c.planned as f64 / (c.won + c.drawn + c.lost).max(1) as f64,
            c.reached,
            c.black[0],
            c.black[1],
            c.black[2],
        );
    }
    let gaps = gaps.into_inner().map_err(|e| e.to_string())?;
    let count = gaps.len().max(1) as f64;
    let mean = gaps.iter().sum::<f64>() / count;
    let spread = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / count;
    println!(
        "gài hơn thường {:+.1} ± {:.1} điểm phần trăm, {} ván mỗi bản",
        mean * 100.0,
        1.96 * (spread / count).sqrt() * 100.0,
        2 * gaps.len(),
    );
    Ok(())
}
