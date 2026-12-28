//! Bản thử engine biết gài: giữa các nước gần ngang nhau, chọn nước mà câu trả lời trông tự nhiên
//! nhất lại thua. Đo bằng hai trận cùng khai cuộc, cùng tổng số nút, trước cùng một đối thủ yếu
//! hơn: một trận có gài, một trận không.

use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

use dt_engine::{CancelToken, Finish, Limits, Options, Searcher, learn::opening};
use dt_rules::{Color, Move, Position, Winner};

use crate::{Result, arena::Player, everywhere, terms};

/// Đối thủ nhìn nông chừng này nút thì thấy nước nào là hay nhất.
const GLANCE: u64 = 120;

struct Setter {
    deep: Searcher,
    glance: Searcher,
    options: Options,
    nodes: u64,
    /// Được chọn nước kém nước hay nhất chừng này điểm.
    margin: i32,
    /// Phần trăm tin rằng đối thủ sẽ đi nước tự nhiên. 0 là không gài.
    belief: i32,
}

fn value(
    searcher: &mut Searcher,
    pos: &Position,
    only: Option<Move>,
    nodes: u64,
    options: Options,
) -> Option<(Move, i32)> {
    let limits = Limits {
        nodes: nodes.max(1),
        ..Limits::default()
    };
    let cancel = CancelToken::default();
    let end = match only {
        Some(mv) => searcher.search_move(pos, terms(), mv, limits, options, &cancel, |_| {}),
        None => searcher.search(pos, terms(), limits, options, &cancel, |_| {}),
    };
    match end {
        Finish::Best { mv, report } => Some((mv, report.value)),
        _ => None,
    }
}

/// Điểm của `mover` ở thế sau khi `mv` đi, khi bên kia nhìn nông rồi trả lời.
impl Setter {
    fn after_glance(&mut self, pos: &Position, mv: Move, nodes: u64) -> Option<i32> {
        let mover = pos.turn();
        let mut next = pos.clone();
        next.make(mv);
        let won = |pos: &Position| {
            pos.outcome_under(terms()).map(|end| match end.winner {
                Winner::Draw => 0,
                Winner::Red => 3_000 * i32::from(mover.sign()),
                Winner::Black => -3_000 * i32::from(mover.sign()),
            })
        };
        if let Some(end) = won(&next) {
            return Some(end);
        }
        let (reply, _) = value(&mut self.glance, &next, None, GLANCE, self.options)?;
        next.make(reply);
        if let Some(end) = won(&next) {
            return Some(end);
        }
        let (_, score) = value(&mut self.deep, &next, None, nodes, self.options)?;
        Some(score.clamp(-3_000, 3_000))
    }

    fn think(&mut self, pos: &Position) -> Option<Move> {
        if self.belief == 0 {
            return value(&mut self.deep, pos, None, self.nodes, self.options).map(|(mv, _)| mv);
        }
        let part = |percent: u64| self.nodes * percent / 100;
        // Bản thử: kiểm mọi nước kỹ như nước chính, chưa tính tới chuyện tốn thêm.
        let (main, glance, check, reply) = (part(100), part(100), part(100), part(100));
        let (best, score) = value(&mut self.deep, pos, None, main, self.options)?;
        // Đang thắng hay thua rõ thì gài không còn ý nghĩa.
        if score.abs() > 600 {
            return Some(best);
        }
        let moves = pos.legal_moves();
        let each = glance / moves.len().max(1) as u64;
        let mut rough: Vec<(i32, Move)> = Vec::new();
        for mv in moves.into_iter().filter(|&mv| mv != best) {
            let (_, score) = value(&mut self.glance, pos, Some(mv), each, self.options)?;
            rough.push((score, mv));
        }
        rough.sort_by_key(|&(score, _)| -score);
        let others = rough.into_iter().take(3).map(|(_, mv)| mv);
        let mut chosen: Option<(i32, Move)> = None;
        let mut floor = i32::MIN;
        for mv in [best].into_iter().chain(others) {
            let (_, sound) = value(&mut self.deep, pos, Some(mv), check, self.options)?;
            if mv == best {
                floor = sound - self.margin;
            } else if sound < floor {
                continue;
            }
            let hoped = self.after_glance(pos, mv, reply)?.max(sound);
            let worth = sound + (hoped - sound).min(400) * self.belief / 100;
            if chosen.is_none_or(|(old, _)| worth > old) {
                chosen = Some((worth, mv));
            }
        }
        chosen.map(|(_, mv)| mv)
    }
}

/// `nodes` nút cho mình, `theirs` nút cho đối thủ, là engine chấm điểm viết tay `Options::FIRST`.
pub fn run(
    side: &str,
    nodes: &str,
    theirs: &str,
    pairs: &str,
    round: &str,
    margin: &str,
    belief: &str,
) -> Result<()> {
    let player = Player::parse(side)?;
    let (nodes, theirs): (u64, u64) = (nodes.parse()?, theirs.parse()?);
    let (pairs, round): (u64, u64) = (pairs.parse()?, round.parse()?);
    let (margin, belief): (i32, i32) = (margin.parse()?, belief.parse()?);
    let next = AtomicU64::new(0);
    // Thắng, hòa, thua của bản thường rồi bản gài, và tổng số lượt của các ván thắng.
    let table = Mutex::new([[0u64; 4]; 2]);
    let gaps = Mutex::new(Vec::new());
    everywhere(|_| {
        let make = |belief| Setter {
            deep: player.searcher(),
            glance: player.searcher(),
            options: player.options,
            nodes,
            margin,
            belief,
        };
        let mut sides = [make(0), make(belief)];
        let mut foe = Searcher::new(4 << 20);
        loop {
            let turn = next.fetch_add(1, Ordering::Relaxed);
            if turn >= pairs {
                break;
            }
            let start = opening((1 << 44) + round * 1_000_000 + turn, 8, terms());
            let mut points = [0i32; 2];
            for (which, setter) in sides.iter_mut().enumerate() {
                for color in [Color::Red, Color::Black] {
                    let mut pos = start.clone();
                    let winner = loop {
                        if let Some(end) = pos.outcome_under(terms()) {
                            break end.winner;
                        }
                        if pos.ply() >= 240 {
                            break Winner::Draw;
                        }
                        let mv = if pos.turn() == color {
                            setter.think(&pos)
                        } else {
                            value(&mut foe, &pos, None, theirs, Options::FIRST).map(|(mv, _)| mv)
                        };
                        pos.make(mv.ok_or("engine dừng lạ")?);
                    };
                    let mut table = table.lock().map_err(|e| e.to_string())?;
                    let mine = matches!(
                        (winner, color),
                        (Winner::Red, Color::Red) | (Winner::Black, Color::Black)
                    );
                    let slot = if winner == Winner::Draw {
                        1
                    } else if mine {
                        0
                    } else {
                        2
                    };
                    table[which][slot] += 1;
                    points[which] += 2 - slot as i32;
                    if mine {
                        table[which][3] += pos.ply() as u64;
                    }
                }
            }
            gaps.lock()
                .map_err(|e| e.to_string())?
                .push(f64::from(points[1] - points[0]) / 4.0);
        }
        Ok(())
    })?;
    let table = table.into_inner().map_err(|e| e.to_string())?;
    for (name, [won, drawn, lost, plies]) in ["thường", "gài"].iter().zip(table) {
        let games = (won + drawn + lost).max(1) as f64;
        println!(
            "{name}: {won} thắng, {drawn} hòa, {lost} thua, {:.1}%, ván thắng dài {} lượt",
            (won as f64 + drawn as f64 / 2.0) / games * 100.0,
            plies / won.max(1)
        );
    }
    let gaps = gaps.into_inner().map_err(|e| e.to_string())?;
    let count = gaps.len().max(1) as f64;
    let mean = gaps.iter().sum::<f64>() / count;
    let spread = gaps.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / count;
    let error = 1.96 * (spread / count).sqrt();
    println!(
        "gài hơn thường {:+.1} ± {:.1} điểm phần trăm",
        mean * 100.0,
        error * 100.0
    );
    Ok(())
}
