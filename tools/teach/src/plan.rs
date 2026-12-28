//! Dựng kho khai cuộc: tìm những lối dẫn đối thủ vào chỗ dễ sai mà mình vẫn đứng vững.
//!
//! Cây bắt đầu từ thế đầu ván và mở dần ở những lối hay gặp nhất. Đến lượt mình thì lấy nước có
//! kỳ vọng cao nhất. Đến lượt đối thủ thì họ không phải lúc nào cũng đi đúng: một phần đi các nước
//! tốt mà engine thấy, phần còn lại đi nước mà người nhìn một tới sáu lượt sẽ chọn. Vì vậy một lối
//! hơi thiệt khi gặp người đi đúng vẫn được chọn, nếu nhiều người sẽ đi sai.

use std::{
    collections::HashMap,
    fs,
    sync::Mutex,
    time::{Duration, Instant},
};

use dt_engine::{
    CancelToken, Finish, Limits, Options, Searcher,
    plan::{Choices, Plan, mirrored},
};
use dt_rules::{Color, Move, Position};

use crate::{Result, arena::Player, everywhere, terms};

/// Kho dừng ở lượt này; sau đó engine tự tính.
const LAST: usize = 24;
/// Kém nước hay nhất quá chừng này thì không xét.
const NEAR: i32 = 90;
/// Ít lượt ghé hơn chừng này thì chưa đủ chắc để vào kho.
const TRUSTED: u32 = 6;

struct Edge {
    mv: Move,
    /// Phần đối thủ đi nước này. Đến lượt mình thì không dùng.
    share: f64,
    /// Điểm kỳ vọng của mình, 0 tới 1.
    value: f64,
    visits: u32,
}

struct Spot {
    edges: Vec<Edge>,
    value: f64,
}

/// Điểm của engine đổi ra phần điểm mong đợi mỗi ván.
fn expect(score: i32) -> f64 {
    1.0 / (1.0 + (-f64::from(score) / 250.0).exp())
}

struct Thinker {
    deep: Searcher,
    options: Options,
    naive: Searcher,
}

impl Thinker {
    fn look(&mut self, pos: &Position, nodes: u64) -> Option<(Move, i32)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        match self
            .deep
            .search(pos, terms(), limits, self.options, &cancel, |_| {})
        {
            Finish::Best { mv, report } => Some((mv, report.value)),
            _ => None,
        }
    }

    fn glance(&mut self, pos: &Position, depth: u32) -> Option<Move> {
        let limits = Limits {
            depth,
            nodes: 20_000,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        match self
            .naive
            .search(pos, terms(), limits, Options::FIRST, &cancel, |_| {})
        {
            Finish::Best { mv, .. } => Some(mv),
            _ => None,
        }
    }

    /// Các nước đáng xét ở `pos`, điểm nhìn từ bên đang đi.
    fn open(&mut self, pos: &Position, ours: bool, nodes: u64, sound: f64) -> Option<Spot> {
        let (best, top) = self.look(pos, nodes)?;
        let mut scored = vec![(best, top)];
        let mut below = |mv: Move, nodes: u64| -> Option<i32> {
            let mut next = pos.clone();
            next.make(mv);
            Some(-self.look(&next, nodes)?.1)
        };
        let symmetric = mirrored(pos.board()) == *pos.board();
        let mut rough: Vec<(Move, i32)> = pos
            .legal_moves()
            .into_iter()
            .filter(|&mv| mv != best && !(symmetric && mv.from() % 9 > 4))
            .filter_map(|mv| Some((mv, below(mv, nodes / 30)?)))
            .collect();
        rough.sort_by_key(|&(_, score)| -score);
        for (mv, score) in rough.into_iter().take(5) {
            if score >= top - NEAR {
                scored.push((mv, below(mv, nodes / 3)?.min(top)));
            }
        }
        scored.retain(|&(_, score)| score >= top - NEAR);
        let mut edges: Vec<Edge> = Vec::new();
        if ours {
            edges.extend(scored.iter().map(|&(mv, score)| Edge {
                mv,
                share: 0.0,
                value: expect(score),
                visits: 0,
            }));
        } else {
            let weight = |score: i32| (f64::from(score - top) / 30.0).exp();
            let total: f64 = scored.iter().map(|&(_, score)| weight(score)).sum();
            edges.extend(scored.iter().map(|&(mv, score)| Edge {
                mv,
                share: sound * weight(score) / total,
                value: 1.0 - expect(score),
                visits: 0,
            }));
            for depth in 1..=6 {
                let mv = self.glance(pos, depth)?;
                let share = (1.0 - sound) / 6.0;
                if let Some(edge) = edges.iter_mut().find(|edge| edge.mv == mv) {
                    edge.share += share;
                    continue;
                }
                let mut next = pos.clone();
                next.make(mv);
                let score = -self.look(&next, nodes / 3)?.1;
                edges.push(Edge {
                    mv,
                    share,
                    value: 1.0 - expect(score.min(top)),
                    visits: 0,
                });
            }
        }
        let mut spot = Spot { edges, value: 0.0 };
        spot.settle(ours);
        Some(spot)
    }
}

impl Spot {
    fn settle(&mut self, ours: bool) {
        self.value = if ours {
            self.edges.iter().map(|edge| edge.value).fold(0.0, f64::max)
        } else {
            let total: f64 = self.edges.iter().map(|edge| edge.share).sum();
            self.edges
                .iter()
                .map(|edge| edge.share * edge.value)
                .sum::<f64>()
                / total
        };
    }

    /// Lối đi tiếp theo khi mở cây.
    fn next(&mut self, ours: bool) -> Option<Move> {
        let visits = f64::from(self.edges.iter().map(|edge| edge.visits).sum::<u32>() + 1);
        let want = |edge: &Edge| {
            let seen = f64::from(edge.visits);
            if ours {
                edge.value + 0.04 * visits.sqrt() / (1.0 + seen)
            } else {
                edge.share * visits - seen
            }
        };
        let edge = self
            .edges
            .iter_mut()
            .max_by(|a, b| want(a).total_cmp(&want(b)))?;
        edge.visits += 1;
        Some(edge.mv)
    }
}

/// Mã trong cây: thế cờ và số lượt, nên cây không bao giờ đi vòng.
type Key = (u64, usize);

/// `sound` là phần đối thủ đi đúng như engine thấy, từ 0 tới 1. Càng nhỏ thì kho càng liều.
pub fn run(side: &str, nodes: &str, seconds: &str, sound: &str, out: &str) -> Result<()> {
    let player = Player::parse(side)?;
    let (nodes, sound): (u64, f64) = (nodes.parse()?, sound.parse()?);
    let time = Duration::from_secs(seconds.parse()?);
    let mut spots: Vec<(u64, Choices)> = Vec::new();
    for ours in [Color::Red, Color::Black] {
        let end = Instant::now() + time / 2;
        let tree: Mutex<HashMap<Key, Spot>> = Mutex::new(HashMap::new());
        everywhere(|_| {
            let mut thinker = Thinker {
                deep: player.searcher(),
                options: player.options,
                naive: Searcher::new(4 << 20),
            };
            while Instant::now() < end {
                let mut pos = Position::initial();
                let mut path: Vec<(Key, Move)> = Vec::new();
                loop {
                    let key = (pos.key(), pos.ply());
                    let mine = pos.turn() == ours;
                    if pos.ply() >= LAST || pos.outcome_under(terms()).is_some() {
                        break;
                    }
                    let step = {
                        let mut tree = tree.lock().map_err(|e| e.to_string())?;
                        tree.get_mut(&key).and_then(|spot| spot.next(mine))
                    };
                    if let Some(mv) = step {
                        path.push((key, mv));
                        pos.make(mv);
                        continue;
                    }
                    if let Some(spot) = thinker.open(&pos, mine, nodes, sound) {
                        let mut tree = tree.lock().map_err(|e| e.to_string())?;
                        tree.entry(key).or_insert(spot);
                        back_up(&mut tree, &path, key, ours);
                    }
                    break;
                }
            }
            Ok(())
        })?;
        let tree = tree.into_inner().map_err(|e| e.to_string())?;
        report(&tree, ours);
        for ((key, ply), spot) in &tree {
            let mine = (ply % 2 == 0) == (ours == Color::Red);
            let visits: u32 = spot.edges.iter().map(|edge| edge.visits).sum();
            if mine && visits >= TRUSTED {
                spots.push((*key, choices(spot)));
            }
        }
    }
    let plan = Plan::new(spots);
    let bytes = plan.to_bytes();
    println!("{} thế, {} byte", plan.len(), bytes.len());
    fs::write(out, bytes)?;
    Ok(())
}

fn back_up(tree: &mut HashMap<Key, Spot>, path: &[(Key, Move)], leaf: Key, ours: Color) {
    let mut value = tree[&leaf].value;
    for (key, mv) in path.iter().rev() {
        let mine = (key.1 % 2 == 0) == (ours == Color::Red);
        let Some(spot) = tree.get_mut(key) else {
            return;
        };
        if let Some(edge) = spot.edges.iter_mut().find(|edge| edge.mv == *mv) {
            edge.value = value;
        }
        spot.settle(mine);
        value = spot.value;
    }
}

/// Các nước gần ngang nước tốt nhất và đã được xem kỹ, mỗi nước một phần.
fn choices(spot: &Spot) -> Choices {
    let mut kept: Vec<(Move, u8)> = Vec::new();
    for edge in &spot.edges {
        let share = 100.0 * ((edge.value - spot.value) / 0.008).exp();
        if edge.visits >= 2 && share >= 10.0 {
            kept.push((edge.mv, share as u8));
        }
    }
    if kept.is_empty() {
        let best = spot.edges.iter().max_by(|a, b| a.value.total_cmp(&b.value));
        kept.extend(best.map(|edge| (edge.mv, 100)));
    }
    kept
}

/// In vài lối chính để người đọc xem engine định dắt đi đâu.
fn report(tree: &HashMap<Key, Spot>, ours: Color) {
    println!("{ours:?}: {} thế trong cây", tree.len());
    let mut pos = Position::initial();
    let mut line = String::new();
    while let Some(spot) = tree.get(&(pos.key(), pos.ply())) {
        let mine = pos.turn() == ours;
        let edge = spot.edges.iter().max_by(|a, b| match mine {
            true => a.value.total_cmp(&b.value),
            false => a.share.total_cmp(&b.share),
        });
        let Some(edge) = edge else { break };
        line += &format!("{} ({:.3}, {}) ", edge.mv, edge.value, edge.visits);
        pos.make(edge.mv);
    }
    println!("{line}");
}
