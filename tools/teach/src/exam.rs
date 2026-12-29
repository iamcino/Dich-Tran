//! Bài kiểm tra: ở mỗi thế, nước engine chọn kém nước tốt nhất bao nhiêu theo thầy nhìn sâu.
//!
//! Nhạy hơn đấu ván nhiều lần, vì hai bản trả lời đúng cùng các thế và ván hòa không che mất lỗi.
//! Chỉ để đo và chọn hướng. Bản nào nhận vào vẫn phải thắng khi đấu ván.

use std::{
    collections::HashMap,
    fs,
    io::Write,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use dt_engine::{CancelToken, Finish, Limits, Options, Searcher, learn::opening};
use dt_rules::{Move, Position};

use crate::{Result, arena::Player, everywhere, limits, teacher, terms, uci::Uci};

/// Thế trong ván tự đấu ngắn, từ khai cuộc tới tàn cuộc, chưa ngã ngũ.
pub fn write(count: &str, seed: &str, out: &str) -> Result<()> {
    let (count, seed): (u64, u64) = (count.parse()?, seed.parse()?);
    let player = Player::parse("-")?;
    let next = AtomicUsize::new(0);
    let found = Mutex::new(Vec::new());
    everywhere(|_| {
        let mut searcher = player.searcher();
        loop {
            let turn = next.fetch_add(1, Ordering::Relaxed) as u64;
            if found.lock().map_err(|_| "lỗi")?.len() as u64 >= count {
                return Ok(());
            }
            let mut pos = opening((1 << 43) + seed * 1_000_000 + turn, 8, terms());
            // Mỗi ván lấy một thế, ở lượt bất kỳ.
            let stop = 8 + (turn * 7_919 % 90) as usize;
            let few = Limits {
                nodes: 3_000,
                ..Limits::default()
            };
            let cancel = CancelToken::default();
            while let Finish::Best { mv, report } =
                searcher.search(&pos, terms(), few, player.options, &cancel, |_| {})
            {
                if pos.ply() >= stop {
                    if report.value.abs() < 500 && pos.legal_moves().len() > 5 {
                        found.lock().map_err(|_| "lỗi")?.push(pos.fen());
                    }
                    break;
                }
                pos.make(mv);
            }
        }
    })?;
    let mut found = found.into_inner().map_err(|_| "lỗi")?;
    found.truncate(count as usize);
    Ok(fs::write(out, found.join("\n"))?)
}

/// Phần thắng ứng với điểm của thầy.
fn chance(score: i32) -> f64 {
    1.0 / (1.0 + (-f64::from(score) / 300.0).exp())
}

/// `sides` cách nhau bằng dấu cách. Bên đầu là mốc để so.
pub fn run(
    sides: &[&str],
    limit: &str,
    fens: &str,
    name: &str,
    engine: &str,
    depth: &str,
) -> Result<()> {
    let text = fs::read_to_string(fens)?;
    let fens_list: Vec<&str> = text.lines().collect();
    let (_, limits) = limits(limit)?;
    // `self` là để chính engine này nhìn sâu, `engine` khi đó là một bên như trong `sides`.
    let own = (name == "self")
        .then(|| Player::parse(engine))
        .transpose()?;
    let teacher = if own.is_some() {
        teacher("fairy")?
    } else {
        teacher(name)?
    };
    // Điểm thầy đã chấm, mỗi dòng: số thứ tự, nước, điểm.
    let cache = if own.is_some() {
        format!("{fens}.self.{depth}")
    } else {
        format!("{fens}.{depth}")
    };
    let known: HashMap<(usize, String), i32> = fs::read_to_string(&cache)
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let mut words = line.split(' ');
            let at = words.next()?.parse().ok()?;
            let mv = words.next()?.to_owned();
            Some(((at, mv), words.next()?.parse().ok()?))
        })
        .collect();
    let known = Mutex::new(known);
    let file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&cache)?;
    let file = Mutex::new(file);
    let players: Vec<Player> = sides
        .iter()
        .map(|s| Player::parse(s))
        .collect::<Result<_>>()?;
    let next = AtomicUsize::new(0);
    let answers = Mutex::new(vec![vec![String::new(); fens_list.len()]; sides.len()]);
    everywhere(|_| {
        let mut uci = None;
        let mut seats = players
            .iter()
            .map(Player::seat)
            .collect::<Result<Vec<_>>>()?;
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(fen) = fens_list.get(at) else {
                return Ok(());
            };
            let pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
            let mut wanted: Vec<Option<Move>> = vec![None];
            for (i, seat) in seats.iter_mut().enumerate() {
                let (mv, _) = seat.think(fen, &pos, limits)?;
                answers.lock().map_err(|_| "lỗi")?[i][at] = mv.to_string();
                wanted.push(Some(mv));
            }
            // Thêm nước thầy tự chọn, để biết nước tốt nhất đáng bao nhiêu.
            for mv in wanted {
                let key = (at, mv.map_or("-".to_owned(), |mv| mv.to_string()));
                if known.lock().map_err(|_| "lỗi")?.contains_key(&key) {
                    continue;
                }
                if let Some(own) = &own {
                    let score = own.judge(&pos, mv, depth.parse()?)?;
                    let line = format!("{} {} {score}\n", key.0, key.1);
                    file.lock().map_err(|_| "lỗi")?.write_all(line.as_bytes())?;
                    known.lock().map_err(|_| "lỗi")?.insert(key, score);
                    continue;
                }
                if uci.is_none() {
                    let new = Uci::start(teacher, Path::new(engine)).map_err(|e| e.to_string())?;
                    uci = Some(new);
                }
                let uci = uci.as_mut().ok_or("thiếu thầy")?;
                uci.say("ucinewgame")?;
                let only = mv.map_or(String::new(), |mv| {
                    format!(" searchmoves {}", uci.write(mv))
                });
                let answer = uci
                    .think(fen, &[], &format!("nodes {depth}{only}"))
                    .map_err(|e| e.to_string())?;
                let line = format!("{} {} {}\n", key.0, key.1, answer.score);
                file.lock().map_err(|_| "lỗi")?.write_all(line.as_bytes())?;
                known.lock().map_err(|_| "lỗi")?.insert(key, answer.score);
            }
        }
    })?;
    let known = known.into_inner().map_err(|_| "lỗi")?;
    let answers = answers.into_inner().map_err(|_| "lỗi")?;
    // Để xem lại từng thế: số thứ tự rồi nước của từng bên.
    let lines = (0..fens_list.len()).map(|at| {
        let moves = answers.iter().map(|side| side[at].as_str());
        format!("{at} {}", moves.collect::<Vec<_>>().join(" "))
    });
    fs::write(
        format!("{fens}.answers"),
        lines.collect::<Vec<_>>().join("\n"),
    )?;
    let mut best = vec![f64::MIN; fens_list.len()];
    for (&(at, _), &score) in &known {
        best[at] = best[at].max(chance(score));
    }
    let losses = |i: usize| -> Vec<f64> {
        (0..fens_list.len())
            .map(|at| best[at] - chance(known[&(at, answers[i][at].clone())]))
            .collect()
    };
    let first = losses(0);
    for (i, side) in sides.iter().enumerate() {
        let mine = losses(i);
        let count = mine.len() as f64;
        let mean = mine.iter().sum::<f64>() / count;
        let gaps: Vec<f64> = first.iter().zip(&mine).map(|(a, b)| a - b).collect();
        let gap = gaps.iter().sum::<f64>() / count;
        let var = gaps.iter().map(|g| (g - gap).powi(2)).sum::<f64>() / count;
        println!(
            "mất {:.2}%, hơn mốc {:+.3} ± {:.3}: {side}",
            mean * 100.0,
            gap * 100.0,
            196.0 * (var / count).sqrt()
        );
    }
    Ok(())
}

/// Phần số nước mà đối thủ chỉ liếc rồi đi, cho các cột của [`lure`].
const HASTE: [f64; 4] = [0.0, 0.2, 0.5, 1.0];

/// Như [`run`] nhưng chấm nước đi theo điều xảy ra sau câu trả lời của người: họ đáp đúng nhất, hoặc
/// chỉ liếc một tới bốn lượt rồi đi. Nhờ vậy thấy được một nước gài đáng hay không trước từng loại
/// đối thủ, nhạy hơn đếm ván thắng nhiều lần. `judge` là một bên như trong `sides`, nhìn `nodes` nút.
pub fn lure(limit: &str, fens: &str, judge: &str, nodes: &str, sides: &[&str]) -> Result<()> {
    let text = fs::read_to_string(fens)?;
    let list: Vec<&str> = text.lines().collect();
    let (_, limits) = limits(limit)?;
    let (judge, nodes) = (Player::parse(judge)?, nodes.parse()?);
    let players: Vec<Player> = sides
        .iter()
        .map(|side| Player::parse(side))
        .collect::<Result<_>>()?;
    let next = AtomicUsize::new(0);
    // Của từng thế: mỗi bên được bao nhiêu phần thắng ở mỗi cột, và có đổi nước so với mốc không.
    let rows = Mutex::new(Vec::new());
    everywhere(|_| {
        let mut naive = Searcher::new(1 << 20);
        loop {
            let Some(fen) = list.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return Ok(());
            };
            let pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
            let mut worth: Vec<(Move, [f64; 4])> = Vec::new();
            let mut row = Vec::new();
            for player in &players {
                let (mv, _) = player.seat()?.think(fen, &pos, limits)?;
                if let Some(known) = worth.iter().find(|known| known.0 == mv) {
                    row.push(*known);
                    continue;
                }
                let mut after = pos.clone();
                after.make(mv);
                if after.outcome_under(terms()).is_some() {
                    worth.push((mv, [1.0; 4]));
                    row.push((mv, [1.0; 4]));
                    continue;
                }
                let mine = |reply: Option<Move>| -> Result<f64> {
                    Ok(chance(-judge.judge(&after, reply, nodes)?))
                };
                let sound = mine(None)?;
                let mut hasty = 0.0;
                for depth in 1..=4 {
                    let glance = Limits {
                        depth,
                        ..Limits::default()
                    };
                    let cancel = CancelToken::default();
                    let end =
                        naive.search(&after, terms(), glance, Options::FIRST, &cancel, |_| {});
                    hasty += match end {
                        Finish::Best { mv, .. } => mine(Some(mv))? / 4.0,
                        _ => sound / 4.0,
                    };
                }
                let all = HASTE.map(|part| (1.0 - part) * sound + part * hasty);
                worth.push((mv, all));
                row.push((mv, all));
            }
            rows.lock().map_err(|_| "lỗi")?.push(row);
        }
    })?;
    let rows = rows.into_inner().map_err(|_| "lỗi")?;
    let count = rows.len() as f64;
    println!("phần thắng hơn mốc khi đối thủ đi vội 0%, 20%, 50%, 100% số nước, trên {count} thế");
    for (i, side) in sides.iter().enumerate() {
        let cells = (0..HASTE.len()).map(|column| {
            let gaps = rows.iter().map(|row| row[i].1[column] - row[0].1[column]);
            let gap = gaps.clone().sum::<f64>() / count;
            let var = gaps.map(|g| (g - gap).powi(2)).sum::<f64>() / count;
            let error = 1.96 * (var / count).sqrt();
            format!("{:+.2} ± {:.2}", gap * 100.0, error * 100.0)
        });
        let cells = cells.collect::<Vec<_>>().join(" | ");
        let other = rows.iter().filter(|row| row[i].0 != row[0].0).count();
        println!("{cells} | đổi {other} nước: {side}");
    }
    Ok(())
}

/// Điểm một lần nhìn nông của `side` lệch điểm trong tệp dữ liệu bao nhiêu, cùng thang với `fit`.
/// Mỗi bên nhìn sâu trung bình mấy lượt với cùng giới hạn, trên các thế trong tệp.
pub fn depths(limit: &str, fens: &str, sides: &[&str]) -> Result<()> {
    let (_, limits) = limits(limit)?;
    let text = fs::read_to_string(fens)?;
    let list: Vec<&str> = text.lines().take(600).collect();
    for side in sides {
        let player = Player::parse(side)?;
        let next = AtomicUsize::new(0);
        let total = Mutex::new((0u64, 0u64));
        everywhere(|_| {
            let mut searcher = player.searcher();
            while let Some(fen) = list.get(next.fetch_add(1, Ordering::Relaxed)) {
                let pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
                let cancel = CancelToken::default();
                let found = searcher.search(&pos, terms(), limits, player.options, &cancel, |_| {});
                if let Finish::Best { report, .. } = found {
                    let mut total = total.lock().map_err(|_| "lỗi")?;
                    total.0 += u64::from(report.depth);
                    total.1 += 1;
                }
            }
            Ok(())
        })?;
        let (sum, count) = total.into_inner().map_err(|_| "lỗi")?;
        println!("sâu {:.2}: {side}", sum as f64 / count.max(1) as f64);
    }
    Ok(())
}

pub fn spread(side: &str, limit: &str, file: &str) -> Result<()> {
    let player = Player::parse(side)?;
    let (_, limits) = limits(limit)?;
    let bytes = fs::read(file)?;
    let samples: Vec<&[u8]> = bytes
        .chunks_exact(crate::BYTES)
        .step_by(97)
        .take(8_000)
        .collect();
    let next = AtomicUsize::new(0);
    let total = Mutex::new((0.0, 0.0));
    everywhere(|_| {
        let mut seat = player.seat()?;
        loop {
            let Some(bytes) = samples.get(next.fetch_add(1, Ordering::Relaxed)) else {
                return Ok(());
            };
            let sample = crate::unpack(bytes, 1.0);
            let turn = if sample.red_to_move {
                dt_rules::Color::Red
            } else {
                dt_rules::Color::Black
            };
            let pos = Position::from_board(sample.board, turn).map_err(|e| e.to_string())?;
            if pos.outcome_under(terms()).is_some() {
                continue;
            }
            let (_, score) = seat.think(&pos.fen(), &pos, limits)?;
            let mut total = total.lock().map_err(|_| "lỗi")?;
            total.0 += (chance(score) - chance(sample.score.into())).powi(2);
            total.1 += 1.0;
        }
    })?;
    let (total, count) = total.into_inner().map_err(|_| "lỗi")?;
    println!("{:.6} trên {count} thế: {side} {limit}", total / count);
    Ok(())
}

/// Từng vòng tìm ở một thế, sau khi đi `moves`.
pub fn look(side: &str, limit: &str, fen: &str, moves: &[&str]) -> Result<()> {
    let player = Player::parse(side)?;
    let (_, limits) = limits(limit)?;
    let mut pos = Position::from_fen(fen).map_err(|e| e.to_string())?;
    for mv in moves {
        let mv = mv.parse().map_err(|_| "nước lạ")?;
        pos.try_make(mv).map_err(|e| e.to_string())?;
    }
    println!("điểm tĩnh {}", player.net.evaluate(&pos));
    let cancel = CancelToken::default();
    let mut searcher = player.searcher();
    let end = searcher.search(
        &pos,
        player.terms,
        limits,
        player.options,
        &cancel,
        |report| {
            let line: Vec<String> = report.pv.iter().map(|mv| mv.to_string()).collect();
            println!(
                "{} {} {} {}",
                report.depth,
                report.value,
                report.nodes,
                line.join(" ")
            );
        },
    );
    if let Finish::Best { mv, report } = end {
        println!("{mv} {}", report.value);
    }
    Ok(())
}

/// Điểm tĩnh của mỗi bên lệch bao nhiêu so với điểm thầy nhìn sâu, tính bằng phần thắng. Dùng điểm
/// đã chấm sẵn khi thi. Mỗi bên được chọn hệ số điểm hợp nhất, vì hai thang điểm có thể khác nhau.
pub fn deep(fens: &str, depth: &str, sides: &[&str]) -> Result<()> {
    let text = fs::read_to_string(fens)?;
    let fens_list: Vec<&str> = text.lines().collect();
    let mut known = Vec::new();
    for line in fs::read_to_string(format!("{fens}.{depth}"))?.lines() {
        if let [at, "-", score] = line.split(' ').collect::<Vec<_>>()[..] {
            let (at, score): (usize, i32) = (at.parse()?, score.parse()?);
            let pos = Position::from_fen(fens_list[at]).map_err(|e| e.to_string())?;
            if score.abs() < 1_000 && !pos.in_check() {
                known.push((pos, chance(score)));
            }
        }
    }
    println!("{} thế", known.len());
    for side in sides {
        let player = Player::parse(side)?;
        let scores: Vec<i32> = known
            .iter()
            .map(|(pos, _)| player.net.evaluate(pos))
            .collect();
        let miss = |scale: i32| {
            let each = scores.iter().zip(&known).map(|(&score, (_, truth))| {
                let guess = 1.0 / (1.0 + (-f64::from(score * scale) / 6_000.0).exp());
                (guess - truth).powi(2)
            });
            (each.sum::<f64>() / known.len() as f64).sqrt()
        };
        let best = (4..60).min_by(|&a, &b| miss(a).total_cmp(&miss(b)));
        let best = best.ok_or("không có thế nào")?;
        println!(
            "lệch {:.2}% (hệ số {:.2}): {side}",
            miss(best) * 100.0,
            f64::from(best) / 20.0
        );
    }
    Ok(())
}
