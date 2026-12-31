//! Ngồi đánh cờ úp với người: vừa sức họ, và khi dùng hết sức thì biết gài.
//!
//! Mọi thứ ở đây chỉ dùng [`View`], tức đúng những gì ghế của máy được thấy. Quân chưa lật là gì thì
//! máy không biết, nên không gài bằng nước lật quân: kết quả của nước đó còn tùy may rủi.

use std::sync::Arc;

use dt_rules::Move;

use super::{
    Best, Searcher, View,
    net::{Net, bundled},
    search::WIN_BOUND,
};
use crate::{CancelToken, Limits, gentle::Manner};

/// Nước gài được kém nước hay nhất nhiều nhất chừng này khi đối phương trả lời đúng.
const COST: i32 = 15;
/// Gặp người hay mất điểm thì được kém thêm nhiều nhất chừng này.
const BOLD: i32 = 45;
/// Đối phương mắc bẫy thì mình phải hơn thêm ít nhất chừng này.
const GAIN: i32 = 100;
const PRIZE: i32 = 600;
/// Cái lợi mong đợi phải hơn cái giá chừng này mới gài.
const WORTH: i32 = 20;
/// Đối phương phải mất trung bình chừng này điểm mỗi nước thì mới gài.
const REIN: i32 = 20;
/// Dưới điểm này thì coi như đang thua.
const LOSING: i32 = -150;
/// Phần trăm ngân sách dành để gài: một phần ba để tìm bẫy, một phần ba để kiểm lại cái bẫy đã chọn, một
/// phần ba để nhìn lại nước hay nhất cho công bằng.
const SHARE: u64 = 24;
const GLANCES: u32 = 3;
/// Xét nhiều nhất chừng này nước để gài.
const TRIED: usize = 12;
const SLIP: i32 = 250;
const CARELESS: i32 = 60;

/// Những gì đã thấy về đối phương trong ván này. Hết ván là quên.
#[derive(Default)]
struct Foe {
    game: u64,
    ply: usize,
    value: i32,
    /// Số quân chưa lật lúc đó. Có quân vừa lật thì điểm đổi vì may rủi, không phải vì họ sai.
    dark: usize,
    moves: i32,
    lost: i32,
    /// Nước vừa rồi của mình có phải là bẫy không, và trong ván đã gài mấy lần, dính mấy lần.
    baited: bool,
    baits: i32,
    bitten: i32,
}

impl Foe {
    /// Đối phương trong ván này có hay sai không.
    fn careless(&self, game: u64, view: &View) -> bool {
        self.game == game && self.ply + 2 == view.plies() && self.lost / (self.moves + 6) >= REIN
    }
}

/// Người chơi cờ úp của máy.
pub struct Player {
    pub searcher: Searcher,
    glancer: Searcher,
    foe: Foe,
}

impl Player {
    /// `hash` là số byte của bảng nhớ.
    pub fn new(hash: usize) -> Self {
        let mut player = Self {
            searcher: Searcher::new(hash),
            glancer: Searcher::new(1 << 20),
            foe: Foe::default(),
        };
        player.use_net(Some(bundled()));
        player
    }

    /// Đổi mạng chấm thế, `None` là chấm bằng giá quân.
    pub fn use_net(&mut self, net: Option<Arc<Net>>) {
        self.searcher.net.clone_from(&net);
        self.glancer.net = net;
    }

    /// Nước vừa sức, theo `manner`. `luck` quyết định có lơ là hay không, nên đi lại thì vẫn ra
    /// nước cũ.
    pub fn gentle(
        &mut self,
        view: &View,
        manner: Manner,
        limits: Limits,
        luck: u64,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Best),
    ) -> Option<Best> {
        let limits = Limits {
            nodes: manner.nodes,
            ..limits
        };
        let best = self.searcher.search(view, limits, cancel, on_depth)?;
        if luck % 1000 >= u64::from(manner.lapse) || best.value.abs() >= WIN_BOUND {
            return Some(best);
        }
        let natural = if luck / 1_000_000_000 % 1_000 < u64::from(manner.whim) {
            let moves = view.legal_moves();
            moves[(luck % 9_973) as usize % moves.len()]
        } else {
            let depth = 1 + (luck / 1_000 % u64::from(manner.glance)) as u32 / 100;
            self.glance(view, depth, cancel)?
        };
        if natural == best.mv {
            return Some(best);
        }
        let check = Limits {
            nodes: manner.nodes.max(2_000),
            ..limits
        };
        let after = self.glancer.search_move(view, natural, check, cancel)?;
        Some(if after.value >= best.value - manner.slack {
            after
        } else {
            best
        })
    }

    /// Nước hay nhất, hoặc một nước gần ngang mà câu trả lời trông tự nhiên lại thua. `game` là số
    /// riêng của ván.
    pub fn cunning(
        &mut self,
        view: &View,
        limits: Limits,
        game: u64,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Best),
    ) -> Option<Best> {
        // Chưa thấy họ sai thì dồn hết sức vào nước hay nhất.
        if !self.foe.careless(game, view) {
            let best = self.searcher.search(view, limits, cancel, on_depth)?;
            self.watch(view, game, best.value);
            return Some(best);
        }
        let main = Limits {
            nodes: limits.nodes / 100 * (100 - SHARE),
            time: limits.time.map(|time| time * (100 - SHARE as u32) / 100),
            ..limits
        };
        let best = self.searcher.search(view, main, cancel, on_depth)?;
        let margin = self.watch(view, game, best.value);
        if best.value.abs() >= WIN_BOUND || best.depth < 4 {
            return Some(best);
        }
        // Chưa thua thì liều gì cũng không được rơi xuống thế thua.
        let margin = match best.value < LOSING {
            true => margin + COST,
            false => margin.min(best.value - LOSING),
        };
        let checks = 4 * TRIED as u64;
        let small = Limits {
            depth: best.depth - 1,
            nodes: (limits.nodes / 100 * SHARE / 3 / checks).max(200),
            time: limits
                .time
                .map(|time| time * SHARE as u32 / 300 / checks as u32),
            // Lần tìm quá ngắn thì mở thêm luồng chỉ tốn giờ.
            threads: 1,
            ..limits
        };
        // Tìm nông thì điểm khác tìm sâu, nên chỉ so với nước hay nhất khi nhìn cùng ngân sách này.
        let base = self
            .searcher
            .search_move(view, best.mv, small, cancel)?
            .value;
        let bite = (self.foe.bitten + 1) * 1024 / (self.foe.baits + 3);
        let mut chosen = (WORTH, None);
        let mut moves = view.legal_moves();
        moves.retain(|&mv| mv != best.mv && !view.flips(mv) && !view.takes_dark(mv));
        // Nước nhìn qua đã kém thì khỏi thử.
        let mut ranked: Vec<(i32, Move)> = Vec::new();
        for mv in moves {
            let look = Limits {
                depth: 2,
                nodes: small.nodes,
                ..small
            };
            let value = self.glancer.search_move(view, mv, look, cancel)?.value;
            ranked.push((-value, mv));
        }
        ranked.sort_by_key(|&(value, mv)| (value, mv.from(), mv.to()));
        let first = (!view.flips(best.mv) && !view.takes_dark(best.mv)).then_some(best.mv);
        let others = ranked.into_iter().map(|(_, mv)| mv).take(TRIED);
        for mv in first.into_iter().chain(others) {
            let plain = mv == best.mv;
            let mut price = 0;
            if !plain {
                let value = self.searcher.search_move(view, mv, small, cancel)?.value;
                price = (base - value).max(0);
                if price > margin {
                    continue;
                }
            }
            let mut next = view.clone();
            if next.advance(mv, None, None).is_none() || next.legal_moves().is_empty() {
                continue;
            }
            let mut hope = 0;
            for depth in 1..=GLANCES {
                let reply = self.glance(&next, depth, cancel)?;
                // Lật ra quân gì thì chưa biết, nên nước lật không tính là mắc bẫy.
                if next.flips(reply) {
                    continue;
                }
                let after = self.searcher.search_move(&next, reply, small, cancel)?;
                let gain = -after.value - base;
                if gain >= GAIN {
                    hope += gain.min(PRIZE);
                }
            }
            // Lợi khi họ mắc, theo tỉ lệ họ đã mắc trong ván này, phải hơn cái giá khi họ đáp đúng.
            let worth = hope / GLANCES as i32 * bite / 1024 - price;
            if worth > chosen.0 {
                chosen = (worth, Some(mv));
            }
        }
        let Some(mv) = chosen.1 else {
            return Some(best);
        };
        let value = if mv == best.mv {
            best.value
        } else {
            let check = Limits {
                depth: best.depth,
                nodes: (limits.nodes / 100 * SHARE / 3).max(200),
                time: limits.time.map(|time| time * SHARE as u32 / 300),
                ..limits
            };
            let plain = self
                .searcher
                .search_move(view, best.mv, check, cancel)?
                .value;
            let value = self.searcher.search_move(view, mv, check, cancel)?.value;
            if value < plain - margin / 2 {
                return Some(best);
            }
            best.value - (plain - value).max(0)
        };
        self.foe.baited = true;
        Some(Best { mv, value, ..best })
    }

    fn glance(&mut self, view: &View, depth: u32, cancel: &CancelToken) -> Option<Move> {
        let limits = Limits {
            depth,
            nodes: 20_000,
            ..Limits::default()
        };
        let best = self.glancer.search(view, limits, cancel, |_| {})?;
        Some(best.mv)
    }

    /// Ghi lại đối phương vừa mất bao nhiêu điểm, và trả về mức được phép kém để gài.
    fn watch(&mut self, view: &View, game: u64, value: i32) -> i32 {
        let foe = &mut self.foe;
        if foe.game != game || foe.ply + 2 != view.plies() {
            *foe = Foe {
                game,
                ..Foe::default()
            };
        } else if value.abs() < WIN_BOUND
            && foe.value.abs() < WIN_BOUND
            && foe.dark == view.dark_left()
        {
            foe.moves += 1;
            foe.lost += (value - foe.value).clamp(0, SLIP);
            foe.baits += i32::from(foe.baited);
            foe.bitten += i32::from(foe.baited && value - foe.value >= GAIN);
        }
        foe.baited = false;
        (foe.ply, foe.value, foe.dark) = (view.plies(), value, view.dark_left());
        COST + BOLD * (foe.lost / (foe.moves + 6)).min(CARELESS) / CARELESS
    }
}
