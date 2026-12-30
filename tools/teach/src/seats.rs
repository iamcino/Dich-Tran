//! Mổ ván đã thua hay hòa từ cả hai ghế.
//!
//! Ghế mình: thế cuối cùng còn giữ được (ván thua) hay còn đường thắng (ván hòa) mà đi trật. Ghế người
//! thắng: nước nào của họ làm nên chuyện mà cách tìm của mình không thấy. Người chấm là engine của mình nghĩ
//! lâu cùng thầy CC0. Điểm mà đối thủ ghi trong ván không bao giờ được dùng, và tệp ra chỉ để đọc: không
//! nước nào hay thế nào trong đó được đem đi dạy.

use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use dt_engine::{CancelToken, Finish, Limits, Options, Searcher, puzzle::Guide};
use dt_rules::{Color, Move, Position};

use crate::{Result, arena::Player, everywhere, terms, uci::Teacher, uci::Uci};

/// Còn từng này trở lên thì coi như còn giữ được.
const HOLDS: i32 = -100;
/// Hơn chừng này mà rồi hòa thì coi như để tuột đường thắng.
const CHANCE: i32 = 130;
/// Nước kém nước tốt nhất chừng này trở lên mới là chỗ trật.
const SLIP: i32 = 40;
/// Mỗi nước trong ván coi như nghĩ chừng này nút, bằng khoảng 0,1 giây.
const USUAL: u64 = 75_000;
/// Nghĩ lâu gấp chừng này mà thấy thì lỗi là nhìn nông, vẫn không thấy thì lỗi là chấm sai.
const LONGER: u64 = 8;
/// Từ chỗ ngoặt, mình đánh cả hai bên chừng này lần để xem có giữ hay thắng được không.
const REPLAYS: u32 = 6;
const LONGEST: usize = 200;

struct Game {
    side: Color,
    /// 0 thua, 1 hòa.
    points: usize,
    fen: String,
    reason: String,
    moves: Vec<Move>,
}

fn read(text: &str) -> Result<Vec<Game>> {
    let mut games = Vec::new();
    for line in text.lines() {
        let [_, side, points, fen, reason, story] = line.split('\t').collect::<Vec<_>>()[..] else {
            return Err(format!("dòng lạ: {line}").into());
        };
        let moves = story.split_whitespace().map(|word| {
            let mv = word.split('/').next().unwrap_or_default();
            mv.parse().map_err(|_| format!("nước lạ: {word}").into())
        });
        games.push(Game {
            side: if side == "Red" {
                Color::Red
            } else {
                Color::Black
            },
            points: points.parse()?,
            fen: fen.to_owned(),
            reason: reason.to_owned(),
            moves: moves.collect::<Result<_>>()?,
        });
    }
    Ok(games)
}

fn worth(cell: i8) -> i32 {
    [0, 0, 2, 2, 4, 9, 4, 1][usize::from(cell.unsigned_abs())]
}

/// Quân mà bên đến lượt ăn được có lời ở ô `at`, xét một lượt ăn và một lượt ăn lại.
fn takes_well(pos: &mut Position, mv: Move) -> bool {
    let gain = worth(pos.board()[usize::from(mv.to())]);
    let risk = worth(pos.board()[usize::from(mv.from())]);
    pos.make(mv);
    let again = pos.legal_moves().iter().any(|m| m.to() == mv.to());
    pos.unmake();
    gain > if again { risk } else { 0 }
}

fn threats(pos: &mut Position) -> usize {
    let mut moves = pos.legal_moves();
    moves.retain(|mv| pos.board()[usize::from(mv.to())] != 0);
    let mut targets: Vec<_> = moves
        .into_iter()
        .filter(|&mv| takes_well(pos, mv))
        .map(|mv| mv.to())
        .collect();
    targets.sort_unstable();
    targets.dedup();
    targets.len()
}

/// Nước này là nước gì, theo cái nhìn của người đánh cờ.
fn kind(pos: &Position, mv: Move) -> &'static str {
    let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
    let mut now = pos.clone();
    let taken = worth(pos.board()[to]);
    let mover = worth(pos.board()[from]);
    let us = pos.turn();
    now.make(mv);
    let check = now.in_check();
    let lost = now.legal_moves().into_iter().any(|m| {
        m.to() == mv.to() && {
            now.make(m);
            let again = now.legal_moves().iter().any(|n| n.to() == mv.to());
            now.unmake();
            !again || worth(pos.board()[usize::from(m.from())].abs()) < mover
        }
    });
    if taken > 0 {
        return match (lost, taken >= mover) {
            (false, _) => "ăn quân",
            (true, true) => "đổi quân",
            (true, false) => "thí quân",
        };
    }
    if lost && mover > 1 {
        return "thí quân";
    }
    if check {
        return "chiếu";
    }
    let after = |board, turn| Position::from_board(board, turn).ok();
    let count = |pos: Option<Position>| pos.map_or(0, |mut pos| threats(&mut pos));
    let mine = after(*now.board(), us);
    if count(mine) > count(after(*pos.board(), us)) {
        return "dọa bắt";
    }
    let theirs = |board| after(board, now.turn()).map_or(0, |pos| pos.legal_moves().len());
    if theirs(*now.board()) + 3 <= theirs(*pos.board()) {
        return "bó quân địch";
    }
    let cell = pos.board()[from].abs();
    let red = us == Color::Red;
    match cell {
        1..=3 => "sửa cung",
        7 => "tiến tốt",
        _ if to / 9 != from / 9 && (to / 9 > from / 9) == red => "lùi quân",
        _ => "điều quân",
    }
}

fn phase(pos: &Position) -> &'static str {
    let heavy = pos.board().iter().filter(|c| worth(**c) >= 4).count();
    match heavy {
        10.. => "đầu trung cuộc",
        6..10 => "trung cuộc",
        _ => "tàn cuộc",
    }
}

/// Ba vạch của một bên: hơn quân, đang giữ nhịp, Tướng yên. `+` là có, `-` là không.
fn lines_of(pos: &Position, side: Color) -> String {
    let sum = |red: bool| -> i32 {
        let own = pos.board().iter().filter(|&&c| c != 0 && (c > 0) == red);
        own.map(|&c| worth(c)).sum()
    };
    let red = side == Color::Red;
    let other = if red { Color::Black } else { Color::Red };
    let count = |turn| Position::from_board(*pos.board(), turn).map_or(0, |mut p| threats(&mut p));
    // Bên kia đến lượt mà chiếu được mà không mất quân thì Tướng chưa yên.
    let checked = Position::from_board(*pos.board(), other).is_ok_and(|p| {
        p.legal_moves()
            .into_iter()
            .any(|mv| kind(&p, mv) == "chiếu")
    });
    let marks = [
        sum(red) > sum(!red),
        count(side) > count(other) || pos.in_check() && pos.turn() == other,
        !(checked || pos.in_check() && pos.turn() == side),
    ];
    marks
        .map(|yes| if yes { '+' } else { '-' })
        .iter()
        .collect()
}

struct Room<'a> {
    player: &'a Player,
    searcher: Searcher,
    judge: Uci,
    limit: String,
}

impl Room<'_> {
    fn look(&mut self, pos: &Position, nodes: u64, options: Options) -> Option<(Move, i32)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        let found = self
            .searcher
            .search(pos, terms(), limits, options, &cancel, |_| {});
        match found {
            Finish::Best { mv, report } => Some((mv, report.value)),
            _ => None,
        }
    }

    /// Nước tốt nhất và điểm nhìn từ bên đến lượt, theo thầy.
    fn ask(&mut self, fen: &str, moves: &[Move]) -> Result<(Move, i32)> {
        let answer = self
            .judge
            .think(fen, moves, &self.limit)
            .map_err(|e| e.to_string())?;
        Ok((answer.mv, answer.score.clamp(-3_000, 3_000)))
    }

    /// Mình đánh cả hai bên từ `pos`: hơn, hòa, thua nhìn từ bên đến lượt.
    fn replay(&mut self, pos: &Position, first: Move) -> [u32; 3] {
        let (us, mut count) = (pos.turn(), [0; 3]);
        for round in 0..REPLAYS {
            let mut now = pos.clone();
            now.make(first);
            let stop = now.ply() + LONGEST;
            let points = loop {
                if let Some(end) = now.outcome_under(terms()) {
                    break match end.winner {
                        dt_rules::Winner::Draw => 1,
                        winner if (winner == dt_rules::Winner::Red) == (us == Color::Red) => 2,
                        _ => 0,
                    };
                }
                if now.ply() >= stop {
                    break 1;
                }
                let nodes = USUAL / 5 * u64::from(8 + (round * 7 + now.ply() as u32 * 3) % 5) / 10;
                let Some((mv, value)) = self.look(&now, nodes, self.player.options) else {
                    break 1;
                };
                if value.abs() > 1_500 {
                    break if (value > 0) == (now.turn() == us) {
                        2
                    } else {
                        0
                    };
                }
                now.make(mv);
            };
            count[points] += 1;
        }
        count
    }
}

/// Ván thua là một thế "bên kia thắng". Từ cuối ván lùi dần, chừng nào bộ giải còn chứng minh được là họ
/// thắng. Trả về số thế đã chứng minh, thế sớm nhất trong đó, và ngay trước nó bên thua còn nước nào thoát
/// theo cách nhìn lâu của mình.
fn proved(room: &mut Room, game: &Game) -> Result<Option<(usize, String, Option<Move>)>> {
    let start = Position::from_fen(&game.fen).map_err(|e| e.to_string())?;
    let mut line = vec![start];
    for &mv in &game.moves {
        let mut next = line[line.len() - 1].clone();
        next.make(mv);
        line.push(next);
    }
    let player = room.player;
    let mut searcher = Searcher::with_net(32 << 20, player.net.clone());
    let mut guide = Guide::new(&mut searcher, terms(), 6_000, 3_000);
    let theirs = (0..line.len())
        .rev()
        .filter(|&i| line[i].turn() != game.side && line[i].has_legal_move());
    let (mut count, mut edge, mut failed) = (0, None, 0);
    for i in theirs.take(40) {
        // Bằng chứng chỉ xét bàn cờ, không tính những thế đã lặp trong ván.
        let Ok(fresh) = Position::from_board(*line[i].board(), line[i].turn()) else {
            break;
        };
        match guide.prove(&fresh, 60_000) {
            Some(_) => {
                count += 1 + failed;
                (edge, failed) = (Some(i), 0);
            }
            None if failed == 1 => break,
            None => failed += 1,
        }
    }
    let Some(i) = edge else {
        return Ok(None);
    };
    let escape = i.checked_sub(1).and_then(|before| {
        let (mv, value) = room.look(&line[before], USUAL * LONGER, player.options)?;
        (mv != game.moves[before] && value > -600).then_some(mv)
    });
    Ok(Some((count, line[i].fen(), escape)))
}

#[derive(Default)]
struct Sums {
    /// Ván thua có chỗ đã chứng minh, tổng số thế đã chứng minh, số ván mà ngay trước đó còn nước thoát.
    proved: [usize; 3],
    /// Theo ghế, loại nước, vì sao không thấy.
    missed: BTreeMap<(&'static str, &'static str, &'static str), (u32, i64)>,
    phases: BTreeMap<(&'static str, &'static str), u32>,
    /// Theo kết quả ván: số ván, số có chỗ ngoặt, số giữ hay thắng lại được.
    games: BTreeMap<&'static str, [u32; 4]>,
}

/// `log` là tệp ghi ván của `duel`. Ghi vào `out` mỗi chỗ trật một dòng, và các thế ngoặt ra `out.fen`.
pub fn run(log: &str, side: &str, judge: &str, nodes: &str, out: &str) -> Result<()> {
    let games = read(&fs::read_to_string(log)?)?;
    let player = Player::parse(side)?;
    let nodes: u64 = nodes.parse()?;
    let lines = Mutex::new((
        File::create_new(out)?,
        File::create_new(format!("{out}.fen"))?,
        File::create_new(format!("{out}.thang"))?,
    ));
    let (next, sums) = (AtomicUsize::new(0), Mutex::new(Sums::default()));
    everywhere(|_| {
        let mut room = Room {
            player: &player,
            searcher: Searcher::with_net(32 << 20, player.net.clone()),
            judge: Uci::start_with(Teacher::Fairy, Path::new(judge), 64)
                .map_err(|e| e.to_string())?,
            limit: format!("nodes {nodes}"),
        };
        loop {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(game) = games.get(at) else {
                return Ok(());
            };
            if game.points == 2 {
                continue;
            }
            room.judge.new_game().map_err(|e| e.to_string())?;
            let mut pos = Position::from_fen(&game.fen).map_err(|e| e.to_string())?;
            let red_first = pos.turn() == Color::Red;
            let mut seen = Vec::new();
            for i in 0..game.moves.len() {
                seen.push(room.ask(&game.fen, &game.moves[..i])?);
                pos.make(game.moves[i]);
            }
            let ours = |i: usize| (i.is_multiple_of(2) == red_first) == (game.side == Color::Red);
            let least = if game.points == 0 { HOLDS } else { CHANCE };
            let turning = (0..seen.len())
                .rev()
                .find(|&i| ours(i) && seen[i].1 >= least);
            let label = if game.points == 0 { "thua" } else { "hòa" };
            let mut text = String::new();
            let mut found = Vec::new();
            let mut back = Position::from_fen(&game.fen).map_err(|e| e.to_string())?;
            let mut result = None;
            for i in 0..seen.len() {
                let mine = ours(i);
                let near = turning.is_some_and(|t| i + 30 >= t && i <= t + 6);
                let played = game.moves[i];
                // Điểm của nước đã đi, nhìn từ bên đi nước đó.
                let got = seen.get(i + 1).map_or(seen[i].1, |next| -next.1);
                let good = if mine { seen[i].0 } else { played };
                let slipped = mine && seen[i].1 - got >= SLIP && good != played;
                if near && (slipped || !mine) && seen[i].1.abs() < 1_500 {
                    // Ở ghế nào cũng hỏi: cách tìm của mình có thấy nước hay này không?
                    let (choice, _) = room.look(&back, USUAL, player.options).unwrap_or((good, 0));
                    let mut tried = game.moves[..i].to_vec();
                    tried.push(choice);
                    let gap = if choice == good {
                        0
                    } else {
                        let best = if mine { seen[i].1 } else { got.max(seen[i].1) };
                        best - -room.ask(&game.fen, &tried)?.1
                    };
                    if gap >= SLIP && (mine || got + SLIP / 2 >= seen[i].1) {
                        let long = room.look(&back, USUAL * LONGER, player.options);
                        let why = if long.is_some_and(|(mv, _)| mv == good) {
                            "nhìn nông"
                        } else {
                            "chấm sai"
                        };
                        let seat = if mine {
                            "ghế mình"
                        } else {
                            "ghế người thắng"
                        };
                        let what = kind(&back, good);
                        found.push((seat, what, why, phase(&back), gap));
                        text += &format!(
                            "{at}\t{label}\t{i}\t{seat}\t{what}\t{why}\t{}\t{good}\t{choice}\t{gap}\t{}/{}\t{}\n",
                            phase(&back),
                            lines_of(&back, back.turn()),
                            lines_of(
                                &back,
                                if mine == (game.side == Color::Red) {
                                    Color::Black
                                } else {
                                    Color::Red
                                }
                            ),
                            back.fen()
                        );
                    }
                }
                if turning == Some(i) {
                    result = Some((back.fen(), room.replay(&back, seen[i].0)));
                }
                back.make(played);
            }
            let mut files = lines.lock().map_err(|_| "một luồng bị lỗi")?;
            files.0.write_all(text.as_bytes())?;
            if let Some((fen, [lost, drawn, won])) = &result {
                let reason = &game.reason;
                writeln!(
                    files.1,
                    "{fen}\t{at}\t{label}\t{reason}\t{won}-{drawn}-{lost}"
                )?;
            }
            drop(files);
            if game.points == 0
                && let Some((count, fen, escape)) = proved(&mut room, game)?
            {
                let mut files = lines.lock().map_err(|_| "một luồng bị lỗi")?;
                let out = escape.map_or("-".to_owned(), |mv| mv.to_string());
                writeln!(files.2, "{fen}\t{at}\t{count}\t{out}")?;
                let mut sums = sums.lock().map_err(|_| "một luồng bị lỗi")?;
                sums.proved[0] += 1;
                sums.proved[1] += count;
                sums.proved[2] += usize::from(escape.is_some());
            }
            let mut sums = sums.lock().map_err(|_| "một luồng bị lỗi")?;
            for (seat, what, why, when, gap) in found {
                let entry = sums.missed.entry((seat, what, why)).or_default();
                entry.0 += 1;
                entry.1 += i64::from(gap.min(1_000));
                *sums.phases.entry((seat, when)).or_default() += 1;
            }
            let entry = sums.games.entry(label).or_default();
            entry[0] += 1;
            if let Some((_, [lost, _, won])) = result {
                entry[1] += 1;
                entry[2] += u32::from(lost * 2 < REPLAYS);
                entry[3] += u32::from(won > 0);
            }
        }
    })?;
    let sums = sums.into_inner().map_err(|_| "một luồng bị lỗi")?;
    for (label, [all, turns, held, won]) in sums.games {
        println!(
            "{label}: {all} ván, {turns} ván có chỗ ngoặt, đánh lại thì {held} ván thua dưới một nửa số lần, {won} ván có lần thắng"
        );
    }
    let [games, count, escapes] = sums.proved;
    println!(
        "Ván thua mà đoạn cuối đã chứng minh được là bên kia thắng: {games}, cả thảy {count} thế; {escapes} ván ngay trước đó còn nước thoát"
    );
    let mut missed: Vec<_> = sums.missed.into_iter().collect();
    missed.sort_by_key(|(_, (count, _))| std::cmp::Reverse(*count));
    for ((seat, what, why), (count, gap)) in missed {
        let each = gap / i64::from(count);
        println!("  {seat}, {what}, {why}: {count} nước, mỗi nước mất {each}");
    }
    for ((seat, when), count) in sums.phases {
        println!("  {seat}, {when}: {count}");
    }
    Ok(())
}
