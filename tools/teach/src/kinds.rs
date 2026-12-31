//! Lối đánh nào hợp với quẻ nào: cùng một thế, cùng đối thủ, mỗi lối đánh hết ván một lần.

use std::{
    fs,
    sync::atomic::{AtomicUsize, Ordering},
};

use dt_engine::trigram::{NAMES, trigram};
use dt_rules::{Color, Position, Winner};

use crate::{
    Result,
    arena::Player,
    everywhere, limits, terms,
    trap::{careless, manner, think},
};

fn read(file: &str) -> Result<Vec<Position>> {
    let text = fs::read_to_string(file)?;
    let boards = text.lines().map(|line| {
        let fen = line.split('\t').next().unwrap_or_default();
        Position::from_fen(fen).map_err(|e| format!("{line}: {e}").into())
    });
    boards.collect()
}

fn pair(pos: &Position, side: Color) -> String {
    let name = |side| NAMES[trigram(pos, side)];
    format!("{}\t{}", name(side), name(side.opposite()))
}

/// In quẻ của bên đến lượt và của bên kia, để chọn thế cho đều.
pub fn tags(file: &str) -> Result<()> {
    for pos in read(file)? {
        println!("{}\t{}", pair(&pos, pos.turn()), pos.fen());
    }
    Ok(())
}

/// Mỗi dòng ra: số thế, bên mình cầm, quẻ mình, quẻ họ, số thứ tự lối đánh, 1 thắng 0 hòa -1 thua.
pub fn run(file: &str, foe: &str, limit: [&str; 2], sides: &[&str]) -> Result<()> {
    let starts = read(file)?;
    let (hidden, rush, foe) = manner(foe)?;
    let foe = Player::parse(foe)?;
    let ours: Vec<Player> = sides
        .iter()
        .map(|s| Player::parse(s))
        .collect::<Result<_>>()?;
    let ((_, limit), (_, theirs)) = (limits(limit[0])?, limits(limit[1])?);
    let next = AtomicUsize::new(0);
    everywhere(|_| {
        loop {
            let job = next.fetch_add(1, Ordering::Relaxed);
            let (which, seat) = (job % ours.len(), job / ours.len());
            let (color, number) = ([Color::Red, Color::Black][seat % 2], seat / 2);
            let Some(start) = starts.get(number) else {
                return Ok(());
            };
            let player = &ours[which];
            let (mut mine, mut other) = (player.searcher(), foe.searcher());
            let mut pos = start.clone();
            let winner = loop {
                if let Some(end) = pos.outcome_under(terms()) {
                    break end.winner;
                }
                if pos.moves().count() >= 240 {
                    break Winner::Draw;
                }
                let (searcher, limit, options) = if pos.turn() == color {
                    (&mut mine, limit, player.options)
                } else {
                    let rush = if pos.moves().count() < hidden {
                        50
                    } else {
                        rush
                    };
                    let glance = careless(rush, number as u64, false, &pos);
                    (&mut other, glance.unwrap_or(theirs), foe.options)
                };
                let mv = think(searcher, &pos, limit, options)?.0;
                pos.make(mv);
            };
            let points = match (winner, color) {
                (Winner::Draw, _) => 0,
                (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 1,
                _ => -1,
            };
            println!(
                "{number}\t{color:?}\t{}\t{which}\t{points}",
                pair(start, color)
            );
        }
    })
}
