//! Đo sức phá cục: mỗi bên nhìn từng thế với cùng số nút, đếm số thế thấy thắng và tốn bao nhiêu
//! nút. Đây là điểm tìm, chưa phải bằng chứng.

use std::{
    fs,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use dt_engine::{CancelToken, Finish, Limits, mate_distance};
use dt_rules::Position;

use crate::{Result, arena::Player, everywhere, terms};

/// `file` mỗi dòng một thế: FEN, hoặc dòng của kho sách, có bàn cờ ở từ thứ ba của cột cuối.
pub fn run(nodes: &str, file: &str, sides: &[&str]) -> Result<()> {
    let nodes: u64 = nodes.parse()?;
    let text = fs::read_to_string(file)?;
    let boards = text.lines().filter_map(|line| match line.split_once('\t') {
        Some(_) => line.rsplit('\t').next()?.split(' ').nth(2),
        None => line.split(' ').next(),
    });
    let positions: Vec<Position> = boards
        .filter_map(|board| Position::from_fen(&format!("{board} w - - 0 1")).ok())
        .collect();
    let mut seen: Vec<Vec<bool>> = Vec::new();
    for side in sides {
        let player = Player::parse(side)?;
        let next = AtomicUsize::new(0);
        let found = Mutex::new(vec![None; positions.len()]);
        everywhere(|_| {
            loop {
                let index = next.fetch_add(1, Ordering::Relaxed);
                let Some(pos) = positions.get(index) else {
                    return Ok(());
                };
                let limits = Limits {
                    nodes,
                    ..Limits::default()
                };
                let mut first = None;
                let wins = |value: i32| value > 0 && mate_distance(value).is_some();
                let cancel = CancelToken::default();
                let mut searcher = player.searcher();
                let done = searcher.search(pos, terms(), limits, player.options, &cancel, |r| {
                    if first.is_none() && wins(r.value) {
                        first = Some(r.nodes);
                        cancel.cancel();
                    }
                });
                if let Finish::Best { report, .. } = done
                    && wins(report.value)
                {
                    first.get_or_insert(report.nodes);
                }
                found.lock().map_err(|e| e.to_string())?[index] = first;
            }
        })?;
        let found = found.into_inner().map_err(|e| e.to_string())?;
        let won: Vec<u64> = found.iter().flatten().copied().collect();
        // Thế không ra tính là tốn hết số nút.
        let spent = won.iter().sum::<u64>() + (found.len() - won.len()) as u64 * nodes;
        let here: Vec<bool> = found.iter().map(Option::is_some).collect();
        let fresh = |index: &usize| here[*index] && seen.iter().all(|before| !before[*index]);
        println!(
            "{side}: thấy thắng {}/{} thế, trung bình {} nút, {} thế các bên trước không thấy",
            won.len(),
            found.len(),
            spent / found.len().max(1) as u64,
            (0..here.len()).filter(fresh).count(),
        );
        seen.push(here);
    }
    Ok(())
}
