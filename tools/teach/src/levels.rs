//! Đo các mức chơi: từng nấc sức cách nhau bao xa, và người chơi giả thắng bao nhiêu phần sau khi
//! máy đã chỉnh theo họ.

use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use dt_engine::{
    CancelToken, Finish, Level, Limits, Model, Options, Searcher,
    gentle::{Manner, Rating, Strength, choose, rival},
    learn::opening,
};
use dt_rules::{Color, Move, Position, Winner};

use crate::{Result, everywhere, terms};

/// Ván dài hơn chừng này lượt thì tính hòa.
const LONGEST: usize = 300;

/// Một người chơi giả hoặc một nấc sức của máy.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    /// `120`: nấc 1,2 của máy.
    Step(Manner),
    /// `first=600`: engine gốc, là mức Dễ và Vừa của các bản trước.
    First(u64),
    /// `full=20000`: engine hiện nay, dùng hết sức với chừng này nút.
    Full(u64),
    /// `rush=30:2000`: engine gốc tính 2.000 nút, 30% số nước chỉ nhìn một tới ba lượt.
    Rush(u64, u64),
}

impl Kind {
    pub fn parse(text: &str) -> Result<Self> {
        Ok(match text.split_once('=') {
            None => Self::Step(Manner::at(text.parse()?)),
            Some(("first", nodes)) => Self::First(nodes.parse()?),
            Some(("full", nodes)) => Self::Full(nodes.parse()?),
            Some(("rush", rest)) => {
                let (rush, nodes) = rest.split_once(':').ok_or("thiếu số nút")?;
                Self::Rush(rush.parse()?, nodes.parse()?)
            }
            _ => return Err(format!("không hiểu {text:?}").into()),
        })
    }
}

pub struct Seat {
    kind: Kind,
    main: Searcher,
    glance: Searcher,
    options: Options,
}

impl Seat {
    pub fn new(kind: Kind) -> Self {
        let model = match kind {
            Kind::First(_) | Kind::Rush(..) => Model::default(),
            _ => Model::bundled(),
        };
        Self {
            kind,
            main: model.searcher(4 << 20),
            glance: model.searcher(1 << 20),
            options: model.options(),
        }
    }

    /// Bản máy ở mức sức `strength`. Hết sức thì tính bằng một triệu nút cho nhanh.
    fn at(strength: Strength) -> Self {
        Self::new(match strength.manner() {
            Some(manner) => Kind::Step(manner),
            None => Kind::Full(1_000_000),
        })
    }

    /// `luck` là số ngẫu nhiên của ván này ở lượt này.
    pub fn play(&mut self, pos: &Position, luck: u64) -> Result<Move> {
        let cancel = CancelToken::default();
        let time = Some(Duration::from_secs(5));
        let plain = |nodes| Limits {
            nodes,
            time,
            ..Limits::default()
        };
        let limits = match self.kind {
            Kind::Step(manner) => {
                let (main, glance) = (&mut self.main, &mut self.glance);
                let found = choose(
                    main,
                    glance,
                    pos,
                    terms(),
                    manner,
                    time,
                    self.options,
                    luck,
                    &cancel,
                    |_| {},
                );
                return best(found);
            }
            Kind::Rush(rush, _) if luck % 100 < rush => Limits {
                depth: 1 + (luck / 100 % 3) as u32,
                ..Limits::default()
            },
            Kind::First(nodes) | Kind::Full(nodes) | Kind::Rush(_, nodes) => plain(nodes),
        };
        best(
            self.main
                .search(pos, terms(), limits, self.options, &cancel, |_| {}),
        )
    }
}

fn best(finish: Finish) -> Result<Move> {
    match finish {
        Finish::Best { mv, .. } => Ok(mv),
        _ => Err("engine dừng lạ".into()),
    }
}

pub fn luck(game: u64, ply: usize) -> u64 {
    let mut seed = (game << 12 | ply as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    seed = (seed ^ seed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    (seed ^ seed >> 32) >> 8
}

/// Kết quả một ván: số nửa điểm của Đỏ và số lượt.
pub fn game(red: &mut Seat, black: &mut Seat, start: Position, id: u64) -> Result<(u64, usize)> {
    let mut pos = start;
    loop {
        let half = match pos.outcome_under(terms()) {
            Some(end) => match end.winner {
                Winner::Red => 2,
                Winner::Draw => 1,
                Winner::Black => 0,
            },
            None if pos.ply() >= LONGEST => 1,
            None => {
                let seat = if pos.turn() == Color::Red {
                    &mut *red
                } else {
                    &mut *black
                };
                let mv = seat.play(&pos, luck(id, pos.ply()))?;
                pos.make(mv);
                continue;
            }
        };
        return Ok((half, pos.ply()));
    }
}

/// Đấu lần lượt từng cặp cạnh nhau trong `sides`, mỗi khai cuộc hai ván đổi màu.
pub fn ladder(pairs: &str, round: &str, sides: &[&str]) -> Result<()> {
    let (pairs, round): (u64, u64) = (pairs.parse()?, round.parse()?);
    for pair in sides.windows(2) {
        let kinds = [Kind::parse(pair[0])?, Kind::parse(pair[1])?];
        let next = AtomicU64::new(0);
        // Thắng, hòa, thua của bên sau, và tổng số lượt.
        let table = Mutex::new([0u64; 4]);
        everywhere(|_| {
            loop {
                let turn = next.fetch_add(1, Ordering::Relaxed);
                if turn >= pairs {
                    return Ok(());
                }
                let id = round * 1_000_000 + turn;
                let start = opening((1 << 45) + id, 8, terms());
                for flip in [false, true] {
                    let [mut low, mut high] = kinds.map(Seat::new);
                    let (half, plies) = if flip {
                        game(&mut high, &mut low, start.clone(), 2 * id + 1)?
                    } else {
                        let (half, plies) = game(&mut low, &mut high, start.clone(), 2 * id)?;
                        (2 - half, plies)
                    };
                    let mut table = table.lock().map_err(|e| e.to_string())?;
                    table[2 - half as usize] += 1;
                    table[3] += plies as u64;
                }
            }
        })?;
        let [won, drawn, lost, plies] = table.into_inner().map_err(|e| e.to_string())?;
        let count = (won + drawn + lost).max(1) as f64;
        let mean = (won as f64 + drawn as f64 / 2.0) / count;
        let elo = |p: f64| -400.0 * (1.0 / p.clamp(0.002, 0.998) - 1.0).log10();
        let square = (won as f64 + drawn as f64 / 4.0) / count - mean * mean;
        let error = 1.96 * (square / count).sqrt();
        println!(
            "{} hơn {}: {won}-{drawn}-{lost}, {:.1}%, {:+.0} [{:+.0}, {:+.0}] điểm, ván dài {:.0} lượt",
            pair[1],
            pair[0],
            mean * 100.0,
            elo(mean),
            elo(mean - error),
            elo(mean + error),
            plies as f64 / count,
        );
    }
    Ok(())
}

/// Một lượt đánh liền của một người chơi giả.
struct Climb {
    /// Nửa điểm của từng ván.
    halves: Vec<u64>,
    plies: usize,
    rating: i32,
    machine: i32,
}

/// Mỗi người chơi giả đánh `games` ván liền với máy ở mức `level`, là một trong bốn mức tự chỉnh. Làm lại `copies` lần. Người chơi bắt đầu như người mới: máy chưa biết gì về họ.
pub fn climb(level: &str, games: &str, copies: &str, players: &[&str]) -> Result<()> {
    let level = Level::ALL.into_iter().find(|l| l.as_str() == level);
    let level = level.ok_or("không có mức này")?;
    let (games, copies): (usize, u64) = (games.parse()?, copies.parse()?);
    println!(
        "người chơi | ván 1–5 | 6–10 | 11–20 | 21 về sau: thắng-hòa-thua | điểm cuối | máy | dài"
    );
    for (number, player) in players.iter().enumerate() {
        let kind = Kind::parse(player)?;
        let next = AtomicU64::new(0);
        let runs = Mutex::new(Vec::<Climb>::new());
        everywhere(|_| {
            loop {
                let copy = next.fetch_add(1, Ordering::Relaxed);
                if copy >= copies {
                    return Ok(());
                }
                let mut rating = Rating::default();
                let mut halves = Vec::with_capacity(games);
                let mut long = 0;
                let mut machine = Strength::LEAST;
                for turn in 0..games {
                    machine = level
                        .wanted(rating.points())
                        .map_or(Strength::FULL, |wanted| rival(rating, wanted));
                    let (mut us, mut them) = (Seat::at(machine), Seat::new(kind));
                    let id = (number as u64 + 1) * 10_000_000 + copy * 10_000 + turn as u64;
                    let start = Position::initial();
                    let half = if turn % 2 == 0 {
                        let (half, plies) = game(&mut them, &mut us, start, id)?;
                        long += plies;
                        half
                    } else {
                        let (half, plies) = game(&mut us, &mut them, start, id)?;
                        long += plies;
                        2 - half
                    };
                    rating = rating.after(machine, half as u32);
                    halves.push(half);
                }
                let one = Climb {
                    halves,
                    plies: long,
                    rating: rating.points(),
                    machine: machine.points(),
                };
                runs.lock().map_err(|e| e.to_string())?.push(one);
            }
        })?;
        let runs = runs.into_inner().map_err(|e| e.to_string())?;
        let part = |from: usize, to: usize| {
            let halves = runs
                .iter()
                .flat_map(|run| run.halves.get(from..to.min(games)));
            let halves: Vec<u64> = halves.flatten().copied().collect();
            halves.iter().sum::<u64>() as f64 * 50.0 / halves.len().max(1) as f64
        };
        let late = |want: u64| {
            let late = runs.iter().flat_map(|run| run.halves.iter().skip(20));
            late.filter(|&&half| half == want).count()
        };
        let mean =
            |f: fn(&Climb) -> f64| runs.iter().map(f).sum::<f64>() / runs.len().max(1) as f64;
        println!(
            "{player} | {:.0}% | {:.0}% | {:.0}% | {:.0}%: {}-{}-{} | {:.0} | {:.0} | {:.0}",
            part(0, 5),
            part(5, 10),
            part(10, 20),
            part(20, games),
            late(2),
            late(1),
            late(0),
            mean(|run| f64::from(run.rating)),
            mean(|run| f64::from(run.machine)),
            mean(|run| run.plies as f64) / games.max(1) as f64,
        );
    }
    Ok(())
}
