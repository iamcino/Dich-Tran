//! Trận kiểm định: bản mới chỉ được thay bản cũ khi hơn rõ ràng về thống kê.

use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
};

use dt_rules::{Color, Position, Terms, Winner};
use serde::{Deserialize, Serialize};

use super::games::{LONGEST, opening, random};
use crate::{CancelToken, Finish, Limits, Net, Options, Searcher};

/// Khai cuộc kiểm định bắt đầu từ hạt giống này, tự đấu không bao giờ dùng tới.
const HELD_OUT: u64 = 1 << 40;
const RESAMPLES: usize = 10_000;

/// Điều kiện của một trận, chốt trước khi đánh.
#[derive(Clone, Copy, Debug)]
pub struct Match {
    /// Mỗi cặp là một khai cuộc đánh hai ván đổi màu.
    pub pairs: usize,
    /// Mỗi đợt kiểm định dùng số khác để có khai cuộc mới.
    pub round: u64,
    pub limits: Limits,
    /// Cách tìm của bản mới và bản cũ.
    pub options: [Options; 2],
    pub threads: usize,
    pub terms: Terms,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Verdict {
    pub pairs: usize,
    pub wins: usize,
    pub draws: usize,
    pub losses: usize,
    /// Điểm trung bình của bản mới: thắng 1, hòa 0,5.
    pub score: f64,
    /// Khoảng tin cậy 95%, lấy mẫu lại theo cặp.
    pub low: f64,
    pub high: f64,
}

impl Verdict {
    /// Ngang sức hoặc chưa đủ bằng chứng thì không thay.
    pub fn better(&self) -> bool {
        self.low > 0.5
    }
}

/// Đấu `new` với `old`. `None` khi bị hủy, vì không được kết luận từ trận dở.
pub fn compare(
    new: Option<&Arc<Net>>,
    old: Option<&Arc<Net>>,
    rules: Match,
    cancel: &CancelToken,
    on_pair: impl Fn(usize) + Sync,
) -> Option<Verdict> {
    let next = AtomicUsize::new(0);
    let mut results: Vec<(usize, [u8; 2])> = thread::scope(|scope| {
        let workers: Vec<_> = (0..rules.threads.max(1))
            .map(|_| {
                scope.spawn(|| {
                    let mut players = [new, old].map(|net| Searcher::maybe_with_net(16 << 20, net));
                    let mut done = Vec::new();
                    loop {
                        let pair = next.fetch_add(1, Ordering::Relaxed);
                        if pair >= rules.pairs || cancel.is_cancelled() {
                            return done;
                        }
                        let seed = HELD_OUT + rules.round * 1_000_000 + pair as u64;
                        let start = opening(seed, 8, rules.terms);
                        let played = [Color::Red, Color::Black]
                            .map(|side| play(&mut players, side, start.clone(), rules, cancel));
                        if let [Some(a), Some(b)] = played {
                            done.push((pair, [a, b]));
                            on_pair(pair);
                        }
                    }
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("luồng đấu không được lỗi"))
            .collect()
    });
    if results.len() < rules.pairs || rules.pairs == 0 {
        return None;
    }
    results.sort_unstable();
    let games: Vec<[u8; 2]> = results.into_iter().map(|(_, games)| games).collect();
    Some(judge(&games))
}

/// Nửa điểm của người chơi 0 cầm `side`: thắng 2, hòa 1, thua 0.
fn play(
    players: &mut [Searcher; 2],
    side: Color,
    mut pos: Position,
    rules: Match,
    cancel: &CancelToken,
) -> Option<u8> {
    while pos.ply() < LONGEST {
        if let Some(end) = pos.outcome_under(rules.terms) {
            return Some(match (end.winner, side) {
                (Winner::Draw, _) => 1,
                (Winner::Red, Color::Red) | (Winner::Black, Color::Black) => 2,
                _ => 0,
            });
        }
        let who = usize::from(pos.turn() != side);
        let options = rules.options[who];
        match players[who].search(&pos, rules.terms, rules.limits, options, cancel, |_| {}) {
            Finish::Best { mv, .. } => pos.make(mv),
            _ => return None,
        }
    }
    Some(1)
}

fn judge(games: &[[u8; 2]]) -> Verdict {
    let count = |want| games.iter().flatten().filter(|&&g| g == want).count();
    let pairs: Vec<f64> = games.iter().map(|&[a, b]| f64::from(a + b) / 4.0).collect();
    let mean = |sum: f64| sum / pairs.len() as f64;
    let mut below = random(0x5eed);
    let mut means: Vec<f64> = (0..RESAMPLES)
        .map(|_| mean((0..pairs.len()).map(|_| pairs[below(pairs.len())]).sum()))
        .collect();
    means.sort_by(f64::total_cmp);
    Verdict {
        pairs: pairs.len(),
        wins: count(2),
        draws: count(1),
        losses: count(0),
        score: mean(pairs.iter().sum()),
        low: means[RESAMPLES * 25 / 1000],
        high: means[RESAMPLES * 975 / 1000 - 1],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_or_a_thin_lead_is_not_enough() {
        assert!(!judge(&[[1, 1]; 200]).better());
        assert!(!judge(&[[2, 0]; 200]).better());
        let mut thin = vec![[1, 1]; 200];
        thin[0] = [2, 2];
        assert!(!judge(&thin).better());
        let clear = (0..200).map(|i| if i % 2 == 0 { [2, 1] } else { [1, 1] });
        let clear = judge(&clear.collect::<Vec<_>>());
        assert!(clear.better());
        assert_eq!((clear.wins, clear.draws, clear.losses), (100, 300, 0));
        assert!(clear.low < clear.score && clear.score < clear.high);
    }
}
