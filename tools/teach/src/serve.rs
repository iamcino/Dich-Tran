//! Một bản engine chạy ở tiến trình riêng, để so hai bản dựng khác nhau, kể cả khác dạng mạng.
//!
//! Mỗi dòng vào: `<100ms hoặc số nút> <FEN sáu phần> <nước> <nước>...`. Mỗi dòng ra: nước, điểm
//! nhìn từ bên đi, độ sâu. Tệp này chỉ dùng phần công khai của engine, nên chép sang một bản cũ là
//! dựng được bản cũ đó.

use std::{
    io::{BufRead, Write},
    sync::Arc,
    time::Duration,
};

use dt_engine::{CancelToken, Finish, Limits, Net, Options, Searcher};
use dt_rules::{Pace, Position, Ruleset, Terms};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub fn serve(net: Net, options: Options) -> Result<()> {
    let mut searcher = Searcher::with_net(16 << 20, Arc::new(net));
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let words: Vec<&str> = line.split_whitespace().collect();
        let [limit, fen @ ..] = &words[..] else {
            continue;
        };
        let (fen, moves) = fen.split_at(6);
        let mut pos = Position::from_fen(&fen.join(" ")).map_err(|e| e.to_string())?;
        for mv in moves {
            let mv = mv.parse().map_err(|_| "nước lạ")?;
            pos.try_make(mv).map_err(|e| e.to_string())?;
        }
        let mut limits = Limits::default();
        match limit.strip_suffix("ms") {
            Some(ms) => limits.time = Some(Duration::from_millis(ms.parse()?)),
            None => limits.nodes = limit.parse()?,
        }
        let terms = Terms::new(Ruleset::CasualV1, Pace::Standard);
        let cancel = CancelToken::default();
        match searcher.search(&pos, terms, limits, options, &cancel, |_| {}) {
            Finish::Best { mv, report } => {
                writeln!(out, "{mv} {} {}", report.value, report.depth)?;
            }
            _ => return Err("engine dừng lạ".into()),
        }
        out.flush()?;
    }
    Ok(())
}
