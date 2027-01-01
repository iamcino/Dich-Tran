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

macro_rules! knobs {
    ($($(#[$note:meta])* $name:ident = $at:expr, $low:expr, $high:expr;)*) => {
        /// Các con số của cách tìm, để đo từng thứ bằng ván đấu.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub struct Knobs {
            $($(#[$note])* pub $name: i32,)*
        }

        impl Default for Knobs {
            fn default() -> Self {
                Self { $($name: $at,)* }
            }
        }

        impl Knobs {
            /// Tên từng số, kèm mức thấp nhất và cao nhất được dùng khi chỉnh.
            pub const RANGES: &[(&str, i32, i32)] = &[$((stringify!($name), $low, $high),)*];

            pub fn get_mut(&mut self, name: &str) -> Option<&mut i32> {
                match name {
                    $(stringify!($name) => Some(&mut self.$name),)*
                    _ => None,
                }
            }
        }
    };
}

knobs! {
    /// Độ sâu còn lại nhiều nhất mà nước lật quân chỉ xét bằng quân giá trung bình.
    blur = 0, 0, 3;
    /// Xét từng khả năng thì tìm nông hơn chừng này lượt.
    chance_less = 1, 0, 3;
    /// Cho thử nhường lượt.
    null_move = 1, 0, 1;
    /// Cho bớt độ sâu của nước xét sau.
    reductions = 1, 0, 1;
    /// Biên cắt sớm mỗi độ sâu. 0 là tắt.
    margin = 239, 20, 250;
    /// Cắt sớm theo biên khi độ sâu không quá chừng này.
    margin_depth = 4, 2, 9;
    /// Bớt độ sâu khi nhường lượt.
    pass_less = 5, 2, 6;
    /// Điểm tĩnh hơn cửa sổ mỗi chừng này thì nhường lượt bớt thêm một lượt. 0 là tắt.
    pass_gap = 302, 0, 600;
    /// Khả năng lật có xác suất dưới một phần này thì tìm nông thêm một lượt. 0 là tắt.
    rare = 0, 0, 30;
    /// Ở nút hẹp còn nông, chỉ xét chừng này nước yên tĩnh, cộng thêm bình phương độ sâu. 0 là tắt.
    late = 11, 0, 40;
    /// Ở nút hẹp còn nông, bỏ nước yên tĩnh khi điểm tĩnh cộng chừng này mỗi độ sâu vẫn chưa tới
    /// cửa sổ. 0 là tắt.
    futile = 209, 0, 400;
    /// Bớt độ sâu của nước xét sau theo tích hai logarit, tính bằng phần trăm. 0 là bậc thang cũ.
    slope = 67, 0, 120;
    /// Cộng vào độ giảm khi có `slope`, phần trăm lượt.
    slope_base = -26, -100, 200;
    /// Nước có lịch sử tốt chừng này thì giảm bớt một lượt, tệ chừng này thì giảm thêm. 0 là tắt.
    soften = 10_442, 0, 40_000;
    /// Thế đang xấu đi so với hai lượt trước thì giảm thêm chừng này phần trăm lượt. Cần `slope`.
    worse = 9, 0, 200;
    /// Chưa có nước gợi ý thì tìm nông hơn một lượt, từ độ sâu này. 0 là tắt.
    hintless = 0, 0, 10;
    /// Phần của lịch sử nước nào hay đi sau nước vừa đi, phần 1024. 0 là tắt.
    follow_one = 2_379, 0, 3072;
    /// Như `follow_one`, theo nước của chính mình lượt trước.
    follow_two = 819, 0, 3072;
    /// Thưởng nước đưa quân đang bị dọa đi chỗ khác, nhân với giá quân. 0 là tắt.
    flee = 18, 0, 60;
    /// Phạt nước đưa quân vào chỗ bị bắt lỗ, nhân với giá quân. 0 là tắt.
    enter = 30, 0, 60;
    /// Giữ lại chừng này phần 1024 lịch sử của lần tìm trước trong cùng ván. 0 là quên hết.
    keep = 528, 0, 1024;
    /// Điểm thưởng lịch sử mỗi bình phương độ sâu.
    praise = 29, 4, 60;
    /// Ở cuối đường tính, chừa chừng này điểm khi bỏ nước ăn quân không đủ kéo lại thế.
    spare = 244, 30, 500;
    /// Ăn quân rẻ hơn quân đi quá chừng này mà có quân giữ thì là ăn lỗ.
    risk = 81, 0, 300;
    /// Bù điểm tĩnh theo quân của từng bên, phần 1024. 0 là tắt.
    fix_side = 1_204, 0, 2048;
    /// Bù điểm tĩnh theo nước vừa đi.
    fix_last = 532, 0, 2048;
    /// Kéo dài nước hay hơn hẳn các nước khác, từ độ sâu này. 0 là tắt.
    single = 8, 0, 12;
    /// Hơn hẳn là cách chừng này mỗi độ sâu, phần 16.
    single_gap = 86, 8, 200;
    /// Kéo dài thêm một lượt nữa khi cách hơn chừng này.
    single_twice = 1, 0, 200;
    /// Nước vừa đi mà đối phương không gỡ được thì được thưởng, phần 1024 của mức thưởng thường. 0 là tắt.
    blame = 91, 0, 2048;
    /// 1 là dùng bảng cả khi chỉ còn xét bắt quân.
    table_deep = 1, 0, 1;
    /// Nửa bề rộng cửa sổ đầu tiên ở gốc.
    window = 87, 8, 120;
}

/// Đổi một con số theo tên, để đấu thử. `false` khi không có tên này.
pub fn change(knobs: &mut Knobs, weights: &mut Weights, name: &str, value: i32) -> bool {
    match name {
        "advisor" => weights.advisor = value,
        "elephant" => weights.elephant = value,
        "dark" => weights.dark = value,
        "tempo" => weights.tempo = value,
        "horse" => weights.horse = value,
        "chariot" => weights.chariot = value,
        "cannon" => weights.cannon = value,
        "soldier" => weights.soldier = value,
        _ => match knobs.get_mut(name) {
            Some(knob) => *knob = value,
            None => return false,
        },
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
    /// Lịch sử nước hay của lần tìm trước, xem [`Knobs::keep`].
    memory: Memory,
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
            memory: Memory::default(),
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
        let begin = |memory: Memory| Run {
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
            memory,
            guesses: [0; DEEPEST + 2],
            without: [None; DEEPEST + 2],
            buffers: vec![Vec::new(); DEEPEST + 2],
        };
        let mut memory = std::mem::take(&mut self.memory);
        memory.renew(&self.knobs);
        let (best, peeked, memory) = thread::scope(|scope| {
            // Cả khi luồng chính lỗi, luồng phụ vẫn phải dừng.
            let _done = Done(&done);
            for index in 1..limits.threads {
                let begin = &begin;
                let memory = memory.clone();
                // Luồng phụ chỉ giúp qua bảng nhớ chung. Nơi không mở được luồng thì luồng chính tìm
                // một mình.
                let _ = thread::Builder::new()
                    .name("cino-co-up-phu".into())
                    .spawn_scoped(scope, move || {
                        begin(memory).deepen(1 + index as i32 % 2, forced, |_| {});
                    });
            }
            let mut run = begin(memory);
            run.peek = self.peek.then_some(1);
            let best = run.deepen(1, forced, &mut on_depth);
            (best, run.peeked, run.memory)
        });
        self.peeked = peeked;
        self.memory = memory;
        (!cancel.is_cancelled()).then_some(best)
    }
}

/// Hạng tạm của nước yên tĩnh chưa xếp hạng: sau mọi nước ăn có lời, trước mọi nước ăn lỗ.
const LATER: i32 = 1_500_000;

/// Số chỗ cho một quân đứng ở một ô.
const SLOTS: usize = super::view::CODES * 90;

/// Nước yên tĩnh nào hay, học ngay trong lúc tìm.
#[derive(Clone, Default)]
struct Memory {
    /// Theo quân và ô đến.
    plain: Vec<i16>,
    /// Theo nước đi trước, rồi quân và ô đến.
    follow: Vec<i16>,
    /// Điểm tĩnh thường sai bao nhiêu, theo bên đến lượt rồi quân của Đỏ, quân của Đen, nước vừa đi.
    fixes: Vec<i16>,
}

/// Số chỗ của mỗi phần trong `fixes`.
const FIXES: usize = 1 << 14;
/// Giá trị lớn nhất trong `fixes`, bằng 64 điểm.
const FIX_MOST: i32 = 8_192;

impl Memory {
    /// Sẵn sàng cho lần tìm mới với `knobs`.
    fn renew(&mut self, knobs: &Knobs) {
        let fixing = knobs.fix_side + knobs.fix_last > 0;
        let paired = knobs.follow_one > 0 || knobs.follow_two > 0;
        for (part, size) in [
            (&mut self.plain, SLOTS),
            (&mut self.follow, if paired { SLOTS * SLOTS } else { 0 }),
            (&mut self.fixes, if fixing { 6 * FIXES } else { 0 }),
        ] {
            if part.len() != size || knobs.keep == 0 {
                *part = vec![0; size];
            } else {
                let kept = |v: i16| (i32::from(v) * knobs.keep / 1024) as i16;
                part.iter_mut().for_each(|v| *v = kept(*v));
            }
        }
    }
}

/// Dời `score` về phía `bonus`, không bao giờ quá `most`.
fn nudge(score: &mut i16, bonus: i32, most: i32) {
    let old = i32::from(*score);
    *score = (old + bonus - old * bonus.abs() / most) as i16;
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
    memory: Memory,
    /// Điểm tĩnh ở từng lượt của đường đang xét.
    guesses: [i32; DEEPEST + 2],
    /// Nước không được xét ở nút này, khi đang hỏi nó có hơn hẳn các nước khác không.
    without: [Option<Move>; DEEPEST + 2],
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
        let mut width = self.knobs.window;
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
        let without = self.without[ply];
        if let Some(known) = known
            && ply > 0
            && without.is_none()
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
        self.guesses[ply] = guess;
        let worse = ply >= 2 && guess < self.guesses[ply - 2];
        let hopeless = hint.is_none() && self.knobs.hintless > 0 && depth >= self.knobs.hintless;
        let depth = depth - i32::from(hopeless);
        if narrow && !check && ply > 0 && beta.abs() < WIN_BOUND && without.is_none() {
            if self.knobs.margin > 0
                && depth <= self.knobs.margin_depth
                && guess - self.knobs.margin * depth >= beta
            {
                return guess;
            }
            if self.knobs.null_move > 0 && !passed && depth >= 3 && guess >= beta {
                let slides = self.view.pass();
                let more = match self.knobs.pass_gap {
                    0 => 0,
                    gap => ((guess - beta) / gap).min(3),
                };
                let value = -self.node(
                    depth - self.knobs.pass_less - depth / 4 - more,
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

        // Nước trong bảng hơn hẳn mọi nước khác thì đáng xem kỹ hơn.
        let mut extra = 0;
        if self.knobs.single > 0
            && depth >= self.knobs.single
            && ply > 0
            && without.is_none()
            && hint.is_some()
            && let Some(known) = known
            && matches!(known.bound, Bound::Lower | Bound::Exact)
            && i32::from(known.depth) >= depth - 3
        {
            let score = from_table(known.score, ply);
            if score.abs() < WIN_BOUND {
                let target = score - self.knobs.single_gap * depth / 16;
                self.without[ply] = hint;
                let value = self.node((depth - 1) / 2, target - 1, target, ply, passed);
                self.without[ply] = None;
                if self.stopped {
                    return 0;
                }
                if value < target {
                    extra = 1 + i32::from(
                        self.knobs.single_twice > 0 && value < target - self.knobs.single_twice,
                    );
                } else if narrow && target >= beta {
                    return target;
                } else if score >= beta {
                    extra = -1;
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
            if moves[index].0 == LATER {
                self.rank_quiets(passed, &mut moves[index..]);
                pull_best(&mut moves[index..]);
            }
            let (rank, mv) = moves[index];
            if Some(mv) == without {
                continue;
            }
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
            let next = depth - 1 + if Some(mv) == hint { extra } else { 0 };
            let mut less = 0;
            if self.knobs.reductions > 0 && depth >= 3 && tried > 3 && quiet && !check && !checks {
                less = match self.knobs.slope {
                    0 => 1 + i32::from(tried > 8) + i32::from(tried > 20 && depth >= 6),
                    slope => {
                        let base = slope * LOG[depth as usize] * LOG[(tried as usize).min(63)];
                        let more = self.knobs.slope_base + i32::from(worse) * self.knobs.worse;
                        (base / 10_000 + more) / 100
                    }
                } - i32::from(!narrow);
                if self.knobs.soften > 0 && rank < 1_000_000 {
                    less -= (rank / self.knobs.soften).clamp(-2, 2);
                }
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
                        self.praise(ply, mv, depth, passed, &moves[..index]);
                    }
                    break;
                }
            }
        }
        self.buffers[ply] = moves;
        if self.stopped {
            return 0;
        }
        if without.is_some() {
            return if best_move.is_some() {
                best
            } else {
                first_alpha
            };
        }
        let Some(best_move) = best_move else {
            return ply as i32 - WIN;
        };
        // Không nước nào gỡ được, nên nước yên tĩnh đối phương vừa đi là nước hay.
        if self.knobs.blame > 0 && best <= first_alpha && !passed && ply > 0 {
            self.credit_last(depth);
        }
        if !self.memory.fixes.is_empty()
            && !check
            && best.abs() < WIN_BOUND
            && self.view.board[usize::from(best_move.to())] == 0
            && !(best >= beta && best <= guess)
            && !(best <= first_alpha && best >= guess)
        {
            let bonus = ((best - guess) * depth * 2).clamp(-FIX_MOST / 4, FIX_MOST / 4);
            for slot in self.fix_slots() {
                nudge(&mut self.memory.fixes[slot], bonus, FIX_MOST);
            }
        }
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
        if self.knobs.table_deep > 0
            && beta - alpha == 1
            && let Some(known) = self.table.get(self.view.key())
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
        if all {
            self.rank_quiets(true, &mut moves);
        }
        let mut tried = 0;
        for index in 0..moves.len() {
            pull_best(&mut moves[index..]);
            let (rank, mv) = moves[index];
            let target = self.view.board[usize::from(mv.to())];
            if !all && (rank < 0 || stand + self.price(target) + self.knobs.spare <= alpha) {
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
        let score = match self.net {
            Some(net) => plain + self.eye.correction(net, &self.view),
            None => plain,
        };
        if self.memory.fixes.is_empty() {
            return score;
        }
        let [red, black, last] = self
            .fix_slots()
            .map(|slot| i32::from(self.memory.fixes[slot]));
        let fix = (red + black) * self.knobs.fix_side + last * self.knobs.fix_last;
        score + fix / (1 << 17)
    }

    /// Chỗ trong `fixes` của thế đang xét.
    fn fix_slots(&self) -> [usize; 3] {
        let view = &self.view;
        let last = view.past.last();
        let last = last.map_or(0, |past| code(past.now) * 90 + usize::from(past.mv.to()));
        let part = |side: usize| view.parts[side] as usize % FIXES;
        let parts = [part(0), part(1), last];
        std::array::from_fn(|i| (i * 2 + view.turn as usize) * FIXES + parts[i])
    }

    /// Thưởng nước yên tĩnh vừa đi, như khi nó gây cắt ở nút trước.
    fn credit_last(&mut self, depth: i32) {
        let past = &self.view.past;
        let Some(last) = past.last().filter(|last| last.captured == 0) else {
            return;
        };
        let bonus = (depth * depth * self.knobs.praise).min(1_600) * self.knobs.blame / 1024;
        let slot = code(last.moved) * 90 + usize::from(last.mv.to());
        nudge(&mut self.memory.plain[slot], bonus, 16_384);
        for (back, share) in [(2, self.knobs.follow_one), (3, self.knobs.follow_two)] {
            if share > 0
                && let Some(before) = past.len().checked_sub(back).map(|at| &past[at])
            {
                let at = (code(before.now) * 90 + usize::from(before.mv.to())) * SLOTS + slot;
                nudge(&mut self.memory.follow[at], bonus, 16_384);
            }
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

    /// Chỗ trong lịch sử của hai nước vừa đi. `passed` là lượt trước vừa nhường.
    fn befores(&self, passed: bool) -> [Option<usize>; 2] {
        let past = &self.view.past;
        let at = |back: usize| {
            let past = &past[past.len().checked_sub(back)?];
            Some((code(past.now) * 90 + usize::from(past.mv.to())) * SLOTS)
        };
        match passed {
            true => [None; 2],
            false => [
                at(1).filter(|_| self.knobs.follow_one > 0),
                at(2).filter(|_| self.knobs.follow_two > 0),
            ],
        }
    }

    /// Nước yên tĩnh chỉ nhận hạng [`LATER`]; tới lượt chúng thì mới gọi [`Run::rank_quiets`].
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
                let bad = risk > gain + self.knobs.risk && view.guarded(mv);
                gain * 16 - risk + if bad { -5_000_000 } else { 5_000_000 }
            } else if killers[0] == Some(mv) {
                2_000_001
            } else if killers[1] == Some(mv) {
                2_000_000
            } else {
                LATER
            };
            moves.push((rank, mv));
        });
    }

    fn rank_quiets(&mut self, passed: bool, moves: &mut [(i32, Move)]) {
        let view = &self.view;
        let knobs = &self.knobs;
        let befores = self.befores(passed);
        let risks = (knobs.flee + knobs.enter > 0).then(|| view.risks());
        for (rank, mv) in moves.iter_mut().filter(|entry| entry.0 == LATER) {
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            let piece = view.board[from];
            let slot = code(piece) * 90 + to;
            *rank = i32::from(self.memory.plain[slot]);
            for (before, share) in befores.iter().zip([knobs.follow_one, knobs.follow_two]) {
                if let Some(before) = before {
                    *rank += i32::from(self.memory.follow[before + slot]) * share / 1024;
                }
            }
            if let Some(risks) = &risks
                && piece.abs() != 1
            {
                let price = self.price(piece);
                if risks.holds(piece, from) {
                    *rank += price * knobs.flee;
                }
                if risks.holds(piece, to) {
                    *rank -= price * knobs.enter;
                }
            }
        }
    }

    /// Nước yên tĩnh `mv` vừa gây cắt.
    fn praise(&mut self, ply: usize, mv: Move, depth: i32, passed: bool, tried: &[(i32, Move)]) {
        let killers = &mut self.killers[ply];
        if killers[0] != Some(mv) {
            *killers = [Some(mv), killers[0]];
        }
        let bonus = (depth * depth * self.knobs.praise).min(1_600);
        let befores = self.befores(passed);
        let tried = tried.iter().map(|&(_, mv)| (mv, -bonus));
        for (mv, bonus) in tried.chain([(mv, bonus)]) {
            let board = &self.view.board;
            if board[usize::from(mv.to())] == 0 {
                let slot = code(board[usize::from(mv.from())]) * 90 + usize::from(mv.to());
                nudge(&mut self.memory.plain[slot], bonus, 16_384);
                for before in befores.iter().flatten() {
                    nudge(&mut self.memory.follow[before + slot], bonus, 16_384);
                }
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
