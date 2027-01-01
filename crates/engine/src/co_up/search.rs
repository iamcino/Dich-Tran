//! Tìm nước cho cờ úp. Nước lật quân có nhiều kết quả, nên điểm của nó là trung bình theo xác suất
//! từng quân có thể lật ra. Xét đủ mọi khả năng thì đắt, nên trước hết thử với một quân "giá trung
//! bình", chỉ nước nào có vẻ hơn mới xét từng khả năng.

use std::{
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Instant,
};

use dt_rules::Move;

use super::{
    eval::{WEIGHTS, Weights},
    net::{Eye, Net},
    view::{BLUR, Cycle, DARK, View, code},
};
use crate::{
    CancelToken, Limits,
    table::{Bound, Table},
};

/// Thắng ngay. Trừ số lượt tới lúc thắng.
pub const WIN: i32 = 20_000;
pub(super) const WIN_BOUND: i32 = WIN - 1_000;
const INFINITY: i32 = 30_000;
/// Khi lấy trung bình, thắng chắc cũng chỉ tính bằng chừng này, để một khả năng hiếm không át hết.
const MOST: i32 = 3_000;
const DEEPEST: usize = 64;
/// Logarit tự nhiên nhân 100.
static LOG: LazyLock<[i32; DEEPEST]> =
    LazyLock::new(|| std::array::from_fn(|i| ((i.max(1) as f64).ln() * 100.0) as i32));
const CLOCK_PERIOD: u64 = 1_024;

/// Các con số của cách tìm, để đo từng thứ bằng ván đấu.
#[derive(Clone, Copy, Debug)]
pub struct Knobs {
    /// Độ sâu còn lại nhiều nhất mà nước lật quân chỉ xét bằng quân giá trung bình.
    pub blur: i32,
    /// Xét từng khả năng thì tìm nông hơn chừng này lượt.
    pub chance_less: i32,
    pub null_move: bool,
    pub reductions: bool,
    /// Biên cắt sớm mỗi độ sâu. 0 là tắt.
    pub margin: i32,
    /// Bớt độ sâu khi nhường lượt.
    pub pass_less: i32,
    /// Khả năng lật có xác suất dưới một phần này thì tìm nông thêm một lượt. 0 là tắt.
    pub rare: i32,
    /// Ở nút hẹp còn nông, chỉ xét chừng này nước yên tĩnh, cộng thêm bình phương độ sâu. 0 là tắt.
    pub late: i32,
    /// Ở nút hẹp còn nông, bỏ nước yên tĩnh khi điểm tĩnh cộng chừng này mỗi độ sâu vẫn chưa tới
    /// cửa sổ. 0 là tắt.
    pub futile: i32,
    /// Bớt độ sâu của nước xét sau theo tích hai logarit, tính bằng phần trăm. 0 là bậc thang cũ.
    pub slope: i32,
    /// Chưa có nước gợi ý thì tìm nông hơn một lượt, từ độ sâu này. 0 là tắt.
    pub hintless: i32,
}

impl Default for Knobs {
    fn default() -> Self {
        Self {
            blur: 0,
            chance_less: 1,
            null_move: true,
            reductions: true,
            margin: 90,
            pass_less: 3,
            rare: 0,
            late: 0,
            futile: 0,
            slope: 0,
            hintless: 0,
        }
    }
}

/// Đổi một con số theo tên, để đấu thử. `false` khi không có tên này.
pub fn change(knobs: &mut Knobs, weights: &mut Weights, name: &str, value: i32) -> bool {
    match name {
        "blur" => knobs.blur = value,
        "chance_less" => knobs.chance_less = value,
        "null_move" => knobs.null_move = value != 0,
        "reductions" => knobs.reductions = value != 0,
        "margin" => knobs.margin = value,
        "pass_less" => knobs.pass_less = value,
        "rare" => knobs.rare = value,
        "late" => knobs.late = value,
        "futile" => knobs.futile = value,
        "slope" => knobs.slope = value,
        "hintless" => knobs.hintless = value,
        "advisor" => weights.advisor = value,
        "elephant" => weights.elephant = value,
        "dark" => weights.dark = value,
        "tempo" => weights.tempo = value,
        "horse" => weights.horse = value,
        "chariot" => weights.chariot = value,
        "cannon" => weights.cannon = value,
        "soldier" => weights.soldier = value,
        _ => return false,
    }
    true
}

#[derive(Clone, Debug)]
pub struct Best {
    pub mv: Move,
    /// Điểm nhìn từ bên đến lượt.
    pub value: i32,
    pub depth: u32,
    pub nodes: u64,
}

pub struct Searcher {
    table: Table,
    pub knobs: Knobs,
    pub weights: Weights,
    /// Thiếu mạng thì chấm bằng giá quân.
    pub net: Option<Arc<Net>>,
    /// Giữ lại một thế ở cuối đường tính của lần tìm vừa rồi, để làm bài học. Chỉ dùng khi luyện.
    pub peek: bool,
    pub peeked: Option<View>,
}

impl Searcher {
    /// `hash` là số byte của bảng nhớ.
    pub fn new(hash: usize) -> Self {
        Self {
            table: Table::new(hash),
            knobs: Knobs::default(),
            weights: WEIGHTS,
            net: None,
            peek: false,
            peeked: None,
        }
    }

    /// Nước tốt nhất, `None` khi hết nước đi hoặc bị hủy trước khi có nước nào.
    pub fn search(
        &mut self,
        view: &View,
        limits: Limits,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Best),
    ) -> Option<Best> {
        self.run(view, None, limits, cancel, on_depth)
    }

    /// Như [`Searcher::search`], nhưng ở gốc chỉ xét `only`. `only` phải là nước hợp lệ.
    pub fn search_move(
        &mut self,
        view: &View,
        only: Move,
        limits: Limits,
        cancel: &CancelToken,
    ) -> Option<Best> {
        self.run(view, Some(only), limits, cancel, |_| {})
    }

    fn run(
        &mut self,
        view: &View,
        only: Option<Move>,
        limits: Limits,
        cancel: &CancelToken,
        mut on_depth: impl FnMut(&Best),
    ) -> Option<Best> {
        self.table.start_search(true);
        let moves = match only {
            Some(only) => vec![only],
            None => view.legal_moves(),
        };
        let &first = moves.first()?;
        let forced = moves.len() == 1 && only.is_none();
        let done = AtomicBool::new(false);
        let (table, started) = (&self.table, Instant::now());
        let begin = || Run {
            view: view.weighed(self.weights),
            eye: Eye::new(view),
            net: self.net.as_deref(),
            table,
            knobs: self.knobs,
            limits,
            cancel,
            done: &done,
            started,
            nodes: 0,
            stopped: false,
            only,
            root: Some((-INFINITY, first)),
            peek: None,
            peeked: None,
            killers: [[None; 2]; DEEPEST + 2],
            history: vec![0; super::view::CODES * 90],
            buffers: vec![Vec::new(); DEEPEST + 2],
        };
        let (best, peeked) = thread::scope(|scope| {
            // Cả khi luồng chính lỗi, luồng phụ vẫn phải dừng.
            let _done = Done(&done);
            for index in 1..limits.threads {
                let begin = &begin;
                // Luồng phụ chỉ giúp qua bảng nhớ chung. Nơi không mở được luồng thì luồng chính tìm
                // một mình.
                let _ = thread::Builder::new()
                    .name("cino-co-up-phu".into())
                    .spawn_scoped(scope, move || {
                        begin().deepen(1 + index as i32 % 2, forced, |_| {});
                    });
            }
            let mut run = begin();
            run.peek = self.peek.then_some(1);
            let best = run.deepen(1, forced, &mut on_depth);
            (best, run.peeked)
        });
        self.peeked = peeked;
        (!cancel.is_cancelled()).then_some(best)
    }
}

/// Báo cho luồng phụ dừng khi luồng chính xong.
struct Done<'a>(&'a AtomicBool);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

struct Run<'a> {
    view: View,
    eye: Eye,
    net: Option<&'a Net>,
    table: &'a Table,
    knobs: Knobs,
    limits: Limits,
    cancel: &'a CancelToken,
    done: &'a AtomicBool,
    started: Instant,
    nodes: u64,
    stopped: bool,
    /// Nước duy nhất được xét ở gốc.
    only: Option<Move>,
    /// Nước tốt nhất ở gốc của vòng đang tìm.
    root: Option<(i32, Move)>,
    /// Số thế đã gặp mà có thể giữ, khi cần giữ một thế.
    peek: Option<u64>,
    peeked: Option<View>,
    killers: [[Option<Move>; 2]; DEEPEST + 2],
    history: Vec<i32>,
    buffers: Vec<Vec<(i32, Move)>>,
}

impl Run<'_> {
    /// Tìm sâu dần từ độ sâu `from`. `forced` là chỉ có một nước để đi.
    fn deepen(&mut self, from: i32, forced: bool, mut on_depth: impl FnMut(&Best)) -> Best {
        let mut best = Best {
            mv: self.root.expect("mới dựng").1,
            value: 0,
            depth: 0,
            nodes: 0,
        };
        for depth in from..=(self.limits.depth.min(DEEPEST as u32 / 2) as i32).max(from) {
            let value = self.widen(depth, best.value);
            // Vòng dở luôn thử nước tốt nhất của vòng trước đầu tiên.
            if let Some((value, mv)) = self.root.filter(|r| r.0 > -INFINITY) {
                best.mv = mv;
                best.value = value;
            }
            best.nodes = self.nodes;
            if self.stopped {
                break;
            }
            best.value = value;
            best.depth = depth as u32;
            on_depth(&best);
            let late = self
                .limits
                .time
                .is_some_and(|t| self.started.elapsed() > t * 3 / 5);
            if forced || value.abs() >= WIN_BOUND || late {
                break;
            }
        }
        best
    }

    fn widen(&mut self, depth: i32, last: i32) -> i32 {
        let mut width = 40;
        let (mut alpha, mut beta) = if depth >= 4 && last.abs() < WIN_BOUND {
            (last - width, last + width)
        } else {
            (-INFINITY, INFINITY)
        };
        loop {
            self.root = None;
            let value = self.node(depth, alpha, beta, 0, false);
            if self.stopped || (value > alpha && value < beta) {
                return value;
            }
            width *= 4;
            if value <= alpha {
                alpha = if width > 1_000 {
                    -INFINITY
                } else {
                    value - width
                };
                self.root = None;
            } else {
                beta = if width > 1_000 {
                    INFINITY
                } else {
                    value + width
                };
            }
        }
    }

    fn stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        self.nodes += 1;
        let look = self.nodes.is_multiple_of(CLOCK_PERIOD);
        self.stopped = self.nodes >= self.limits.nodes
            || look
                && (self.cancel.is_cancelled()
                    || self.done.load(Ordering::Relaxed)
                    || self
                        .limits
                        .time
                        .is_some_and(|t| self.started.elapsed() >= t));
        self.stopped
    }

    fn node(&mut self, depth: i32, mut alpha: i32, mut beta: i32, ply: usize, passed: bool) -> i32 {
        if self.stop() {
            return 0;
        }
        if ply > 0 {
            if let Some(end) = self.over(ply) {
                return end;
            }
            // Không thể thua nhanh hơn thua ngay, hay thắng nhanh hơn thắng ở lượt sau.
            alpha = alpha.max(ply as i32 - WIN);
            beta = beta.min(WIN - ply as i32 - 1);
            if alpha >= beta {
                return alpha;
            }
        }
        let check = self.view.in_check();
        let depth = depth + i32::from(check);
        if depth <= 0 || ply >= DEEPEST {
            return self.captures(alpha, beta, ply, 0);
        }
        let narrow = beta - alpha == 1;
        let key = self.view.key();
        let known = self.table.get(key);
        if let Some(known) = known
            && ply > 0
            && narrow
            && i32::from(known.depth) >= depth
        {
            let score = from_table(known.score, ply);
            let usable = match known.bound {
                Bound::Order => false,
                Bound::Exact => true,
                Bound::Lower => score >= beta,
                Bound::Upper => score <= alpha,
            };
            if usable {
                return score;
            }
        }
        let hint = known.and_then(|e| e.mv());
        let guess = self.evaluate();
        let hopeless = hint.is_none() && self.knobs.hintless > 0 && depth >= self.knobs.hintless;
        let depth = depth - i32::from(hopeless);
        if narrow && !check && ply > 0 && beta.abs() < WIN_BOUND {
            if self.knobs.margin > 0 && depth <= 5 && guess - self.knobs.margin * depth >= beta {
                return guess;
            }
            if self.knobs.null_move && !passed && depth >= 3 && guess >= beta {
                let slides = self.view.pass();
                let value = -self.node(
                    depth - self.knobs.pass_less - depth / 4,
                    -beta,
                    1 - beta,
                    ply + 1,
                    true,
                );
                self.view.unpass(slides);
                if self.stopped {
                    return 0;
                }
                if value >= beta {
                    return value.min(WIN_BOUND - 1);
                }
            }
        }

        let mut moves = std::mem::take(&mut self.buffers[ply]);
        self.rank(ply, hint, false, &mut moves);
        if let Some(only) = self.only.filter(|_| ply == 0) {
            moves.retain(|&(_, mv)| mv == only);
        }
        let first_alpha = alpha;
        let (mut best, mut best_move, mut tried) = (-INFINITY, None, 0);
        for index in 0..moves.len() {
            pull_best(&mut moves[index..]);
            let (_, mv) = moves[index];
            let flips = self.view.flips(mv);
            let quiet = self.view.board[usize::from(mv.to())] == 0;
            if narrow && quiet && !check && ply > 0 && best > -WIN_BOUND && depth <= 6 {
                let many = self.knobs.late > 0 && tried >= self.knobs.late + depth * depth;
                let poor = self.knobs.futile > 0 && guess + self.knobs.futile * depth <= alpha;
                if many || poor {
                    continue;
                }
            }
            let blur = BLUR * self.view.turn.sign();
            self.view.make(mv, if flips { blur } else { 0 });
            if self.view.exposed() {
                self.view.unmake();
                continue;
            }
            tried += 1;
            let checks = self.view.settle();
            let next = depth - 1;
            let mut less = 0;
            if self.knobs.reductions && depth >= 3 && tried > 3 && quiet && !check && !checks {
                less = match self.knobs.slope {
                    0 => 1 + i32::from(tried > 8) + i32::from(tried > 20 && depth >= 6),
                    slope => {
                        slope * LOG[depth as usize] * LOG[(tried as usize).min(63)] / 1_000_000
                    }
                } - i32::from(!narrow);
                less = less.clamp(0, next - 1);
            }
            let mut value;
            if tried == 1 && !flips {
                value = -self.node(next, -beta, -alpha, ply + 1, false);
            } else {
                // Thử hẹp trước, với quân giá trung bình nếu là nước lật.
                value = if tried == 1 {
                    INFINITY
                } else {
                    -self.node(next - less, -alpha - 1, -alpha, ply + 1, false)
                };
                if value > alpha && less > 0 && !self.stopped {
                    value = -self.node(next, -alpha - 1, -alpha, ply + 1, false);
                }
                if value > alpha && !self.stopped {
                    if flips && next > self.knobs.blur {
                        self.view.unmake();
                        value = self.reveal(mv, next - self.knobs.chance_less, alpha, beta, ply);
                        self.view.make(mv, blur);
                    } else if value < beta || tried == 1 {
                        value = -self.node(next, -beta, -alpha, ply + 1, false);
                    }
                }
            }
            self.view.unmake();
            if self.stopped {
                break;
            }
            if value > best {
                best = value;
                best_move = Some(mv);
                if ply == 0 && (value > alpha || self.root.is_none()) {
                    self.root = Some((value, mv));
                }
                alpha = alpha.max(value);
                if value >= beta {
                    if quiet {
                        self.praise(ply, mv, depth, &moves[..index]);
                    }
                    break;
                }
            }
        }
        self.buffers[ply] = moves;
        if self.stopped {
            return 0;
        }
        let Some(best_move) = best_move else {
            return ply as i32 - WIN;
        };
        let bound = if best >= beta {
            Bound::Lower
        } else if best > first_alpha {
            Bound::Exact
        } else {
            Bound::Upper
        };
        if ply > 0 || self.only.is_none() {
            let score = to_table(best, ply);
            self.table
                .put(key, depth as u8, bound, score, Some(best_move));
        }
        best
    }

    /// Trung bình theo xác suất từng quân có thể lật ra, nhìn từ bên đi. Dừng sớm khi phần còn lại
    /// không đổi được kết luận so với cửa sổ.
    fn reveal(&mut self, mv: Move, depth: i32, alpha: i32, beta: i32, ply: usize) -> i32 {
        let turn = self.view.turn;
        let pool = self.view.unseen[turn as usize];
        let count = |kind: usize| i32::from(pool[kind]);
        let total: i32 = (0..6).map(count).sum();
        let mut kinds = [0, 1, 2, 3, 4, 5];
        kinds.sort_by_key(|&kind| -count(kind));
        let (low, high) = (alpha.max(-MOST) * total, beta.min(MOST) * total);
        let (mut sum, mut left) = (0, total);
        for kind in kinds {
            let n = count(kind);
            if n == 0 {
                break;
            }
            left -= n;
            // Điểm mà nếu không quá, hay đã đủ, thì khả năng này quyết định luôn.
            let floor = (low - sum - left * MOST)
                .div_euclid(n)
                .clamp(-MOST - 1, MOST);
            let ceiling = ((high - sum + left * MOST).div_euclid(n) + 1).clamp(-MOST, MOST + 1);
            let ceiling = ceiling.max(floor + 1);
            self.view.make(mv, (kind as i8 + 2) * turn.sign());
            self.view.settle();
            let rare = self.knobs.rare > 0 && n * self.knobs.rare < total;
            let value = -self.node(depth - i32::from(rare), -ceiling, -floor, ply + 1, false);
            self.view.unmake();
            if self.stopped {
                return 0;
            }
            sum += n * value.clamp(-MOST, MOST);
            if sum - left * MOST >= high {
                return (sum - left * MOST) / total;
            }
            if sum + left * MOST <= low {
                return (sum + left * MOST) / total;
            }
        }
        sum / total.max(1)
    }

    /// Kết quả ván tại nút này, trừ hết nước đi.
    fn over(&self, ply: usize) -> Option<i32> {
        if self.view.quiet >= 120 || self.view.bare() {
            return Some(0);
        }
        Some(match self.view.cycle()? {
            Cycle::Draw => 0,
            Cycle::Win => WIN_BOUND - 1 - ply as i32,
            Cycle::Loss => ply as i32 + 1 - WIN_BOUND,
        })
    }

    fn captures(&mut self, mut alpha: i32, beta: i32, ply: usize, run: usize) -> i32 {
        let check = self.view.in_check();
        let mut best = -INFINITY;
        if !check
            && run == 0
            && let Some(seen) = &mut self.peek
        {
            // Mỗi lần số thế đã gặp tăng thêm một phần tám thì đổi sang thế mới, nên thế được giữ
            // rải đều cả lần tìm.
            *seen += 1;
            if self.nodes.is_multiple_of(*seen / 8 + 1) {
                self.peeked = Some(self.view.clone());
            }
        }
        if !check || run > 6 {
            best = self.evaluate();
            if best >= beta || ply > DEEPEST || run > 8 {
                return best;
            }
            alpha = alpha.max(best);
        }
        let stand = best;
        let all = check && run <= 6;
        let mut moves = std::mem::take(&mut self.buffers[ply]);
        self.rank(ply, None, !all, &mut moves);
        let mut tried = 0;
        for index in 0..moves.len() {
            pull_best(&mut moves[index..]);
            let (rank, mv) = moves[index];
            let target = self.view.board[usize::from(mv.to())];
            if !all && (rank < 0 || stand + self.price(target) + 150 <= alpha) {
                continue;
            }
            let shown = if self.view.flips(mv) {
                BLUR * self.view.turn.sign()
            } else {
                0
            };
            self.view.make(mv, shown);
            if self.view.exposed() {
                self.view.unmake();
                continue;
            }
            tried += 1;
            let value = if self.stop() {
                0
            } else {
                -self.captures(-beta, -alpha, ply + 1, run + 1)
            };
            self.view.unmake();
            if self.stopped {
                break;
            }
            if value > best {
                best = value;
                alpha = alpha.max(value);
                if value >= beta {
                    break;
                }
            }
        }
        self.buffers[ply] = moves;
        if all && tried == 0 && !self.stopped {
            return ply as i32 - WIN;
        }
        best
    }

    fn evaluate(&mut self) -> i32 {
        let plain = self.view.evaluate();
        match self.net {
            Some(net) => plain + self.eye.correction(net, &self.view),
            None => plain,
        }
    }

    /// Giá để xếp thứ tự bắt quân.
    fn price(&self, cell: i8) -> i32 {
        match cell.abs() {
            0 => 0,
            1 => WIN,
            2 | 3 => 230,
            4 => 440,
            5 => 960,
            6 => 460,
            7 => 120,
            _ => self.view.mean(cell > 0),
        }
    }

    fn rank(&mut self, ply: usize, hint: Option<Move>, takes: bool, moves: &mut Vec<(i32, Move)>) {
        moves.clear();
        let view = &self.view;
        let killers = self.killers[ply];
        view.moves(|mv| {
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            let (piece, target) = (view.board[from], view.board[to]);
            if takes && target == 0 {
                return;
            }
            let rank = if hint == Some(mv) {
                10_000_000
            } else if target != 0 {
                let (gain, risk) = (self.price(target), self.price(piece));
                // Ăn lỗ mà quân kia có giữ thì để sau.
                let bad = risk > gain + 60 && view.guarded(mv);
                gain * 16 - risk + if bad { -5_000_000 } else { 5_000_000 }
            } else if killers[0] == Some(mv) {
                2_000_001
            } else if killers[1] == Some(mv) {
                2_000_000
            } else {
                self.history[code(piece) * 90 + to]
            };
            moves.push((rank, mv));
        });
    }

    /// Nước yên tĩnh `mv` vừa gây cắt.
    fn praise(&mut self, ply: usize, mv: Move, depth: i32, tried: &[(i32, Move)]) {
        let killers = &mut self.killers[ply];
        if killers[0] != Some(mv) {
            *killers = [Some(mv), killers[0]];
        }
        let bonus = (depth * depth * 16).min(1_600);
        let tried = tried.iter().map(|&(_, mv)| (mv, -bonus));
        for (mv, bonus) in tried.chain([(mv, bonus)]) {
            let board = &self.view.board;
            if board[usize::from(mv.to())] == 0 {
                let at = code(board[usize::from(mv.from())]) * 90 + usize::from(mv.to());
                let score = &mut self.history[at];
                *score += bonus - *score * bonus.abs() / 16_384;
            }
        }
    }
}

fn pull_best(moves: &mut [(i32, Move)]) {
    let mut best = 0;
    for i in 1..moves.len() {
        if moves[i].0 > moves[best].0 {
            best = i;
        }
    }
    moves.swap(0, best);
}

fn to_table(score: i32, ply: usize) -> i16 {
    let ply = ply as i32;
    (match score {
        s if s >= WIN_BOUND => s + ply,
        s if s <= -WIN_BOUND => s - ply,
        s => s,
    }) as i16
}

fn from_table(score: i16, ply: usize) -> i32 {
    let ply = ply as i32;
    match i32::from(score) {
        s if s >= WIN_BOUND => s - ply,
        s if s <= -WIN_BOUND => s + ply,
        s => s,
    }
}

const _: () = assert!(DARK < BLUR);
