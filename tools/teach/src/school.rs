//! Đi học: engine mình đánh với thầy, thầy chấm mọi thế trong ván, cả thế tới lượt mình.
//!
//! Ván tự đấu chỉ đi vào những thế mà mình đã hiểu theo cùng một cách ở cả hai bên. Gặp đối thủ thật thì họ
//! dắt tới đúng những thế mà mình chấm sai, nên phải học ở đó.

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
    CancelToken, Finish, Limits,
    learn::{opening, random},
};
use dt_rules::{Color, Move, Winner};

use crate::{
    DECIDED, LONGEST, Result,
    arena::Player,
    calm, everywhere, fairy, pack, source, terms,
    uci::{Teacher, Uci},
};

/// `ours` là số nút mỗi nước của mình, `theirs` là của thầy, cũng là số nút thầy chấm mỗi thế.
pub fn run(
    side: &str,
    engine: &str,
    [seconds, ours, theirs, seed]: [&str; 4],
    dir: &str,
) -> Result<()> {
    let player = Player::parse(side)?;
    let end = Instant::now() + Duration::from_secs(seconds.parse()?);
    let (ours, first): (u64, u64) = (ours.parse()?, seed.parse()?);
    let label = fairy(
        engine,
        theirs,
        first,
        vec![source::hash_bytes(&player.net.to_bytes())],
    )?;
    let limit = format!("nodes {}", theirs.parse::<u64>()?);
    fs::create_dir_all(dir)?;
    let (next, total) = (AtomicU64::new(first), AtomicU64::new(0));
    let ends = Mutex::new([0u32; 3]);
    everywhere(|worker| {
        let mut uci =
            Uci::start_with(Teacher::Fairy, Path::new(engine), 16).map_err(|e| e.to_string())?;
        let path = Path::new(dir).join(format!("fairy-{theirs}-{first}-{worker}"));
        let mut file = BufWriter::new(File::create_new(&path)?);
        while Instant::now() < end {
            let seed = next.fetch_add(1, Ordering::Relaxed);
            let mut below = random(seed ^ 0x5c001);
            let start = opening(seed, 6 + (seed % 7) as usize, terms());
            let fen = start.fen();
            let color = [Color::Red, Color::Black][below(2)];
            let limits = Limits {
                nodes: ours * (75 + below(51) as u64) / 100,
                ..Limits::default()
            };
            let mut searcher = player.searcher();
            uci.new_game().map_err(|e| e.to_string())?;
            let mut pos = start.clone();
            let mut moves: Vec<Move> = Vec::new();
            let (mut samples, mut sure) = (Vec::new(), 0i32);
            let winner = loop {
                if let Some(end) = pos.outcome_under(terms()) {
                    break end.winner;
                }
                if moves.len() > LONGEST {
                    break Winner::Draw;
                }
                let answer = uci.think(&fen, &moves, &limit).map_err(|e| e.to_string())?;
                samples.extend(calm(&pos, &answer));
                sure = match answer.score * i32::from(pos.turn().sign()) {
                    r if r > DECIDED => sure.max(0) + 1,
                    r if r < -DECIDED => sure.min(0) - 1,
                    _ => 0,
                };
                match sure {
                    6.. => break Winner::Red,
                    ..=-6 => break Winner::Black,
                    _ => {}
                }
                let mv = if pos.turn() == color {
                    let cancel = CancelToken::default();
                    match searcher.search(&pos, terms(), limits, player.options, &cancel, |_| {}) {
                        Finish::Best { mv, .. } => mv,
                        _ => return Err("engine dừng lạ".into()),
                    }
                } else {
                    answer.mv
                };
                pos.try_make(mv).map_err(|e| e.to_string())?;
                moves.push(mv);
            };
            for sample in &mut samples {
                sample.result = match winner {
                    Winner::Draw => 1,
                    Winner::Red => 2 * u8::from(sample.red_to_move),
                    Winner::Black => 2 * u8::from(!sample.red_to_move),
                };
                file.write_all(&pack(sample))?;
            }
            total.fetch_add(samples.len() as u64, Ordering::Relaxed);
            let which = match (winner, color) {
                (Winner::Draw, _) => 1,
                (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 0,
                _ => 2,
            };
            ends.lock().map_err(|_| "một luồng bị lỗi")?[which] += 1;
        }
        file.flush()?;
        source::record(&path, &label).map(drop)
    })?;
    let [won, drawn, lost] = ends.into_inner().map_err(|_| "một luồng bị lỗi")?;
    println!(
        "{} thế, mình thắng {won}, hòa {drawn}, thua {lost}. Hạt giống tiếp theo: {}",
        total.into_inner(),
        next.into_inner()
    );
    Ok(())
}
