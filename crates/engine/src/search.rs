//! Negamax alpha-beta tìm sâu dần. Mọi điểm bên trong nhìn từ bên đến lượt.

use std::{
    cmp::Reverse,
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    mem,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use dt_protocol::Score;
use dt_rules::{Color, Move, Outcome, Position, Ruleset, Terms, Winner};

use crate::{
    attack::{Aims, Reach, aims, cheapest, defended, reach, threat, wins},
    eval::{VALUE, can_attack, cell_score},
    known::Known,
    marks::Marks,
    net::{Net, Seen, Sums, regroups},
    shapes::{EVEN, Shapes, shape},
    table::{Bound, Entry, Table},
    trap::{Foe, ripe},
    tune::Tune,
};

/// Điểm khi ván đã thắng ngay tại nút. Thắng sau `n` lượt có điểm `MATE - n`.
pub const MATE: i32 = 30_000;
/// Số lượt xa nhất tính từ gốc.
pub const MAX_PLY: usize = 96;
pub(crate) const MATE_BOUND: i32 = MATE - 1_000;
const INFINITY: i32 = MATE + 1;
/// Điểm của bên không phải đổi nước khi đối phương chiếu dai trong luật thi đấu.
/// Dưới ngưỡng chiếu hết, vì bên kia còn được đổi nước.
pub(crate) const PERPETUAL: i32 = 15_000;
/// Số lượt bắt quân liên tiếp tối đa sau độ sâu chính. Nước đỡ chiếu không bị giới hạn này.
const MAX_CAPTURES: usize = 12;
/// Xem đồng hồ sau mỗi chừng này nút.
const CLOCK_PERIOD: u64 = 64;
/// Luồng phụ báo số nút sau mỗi chừng này nút.
const TALLY: u64 = 1024;
/// Số kết luận của luật thi đấu được nhớ trong một lần tìm.
const MAX_VERDICTS: usize = 1 << 16;

/// Số lượt đến khi hết ván, `None` khi điểm chưa phải điểm thắng chắc.
pub fn mate_distance(value: i32) -> Option<u32> {
    (value.abs() >= MATE_BOUND).then(|| (MATE - value.abs()) as u32)
}

/// Cờ dừng dùng chung giữa nơi gọi và luồng tìm. Hủy nhiều lần cũng như một.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// Dừng khi chạm giới hạn đầu tiên. Mặc định chỉ giới hạn độ sâu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub depth: u32,
    pub nodes: u64,
    pub time: Option<Duration>,
    /// Số luồng cùng tìm. Từ hai luồng trở lên thì cùng đầu vào có thể cho kết quả khác nhau.
    pub threads: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: MAX_PLY as u32 / 2,
            nodes: u64::MAX,
            time: None,
            threads: 1,
        }
    }
}

/// Bật tắt từng tối ưu để đo và đối chiếu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// Xét tiếp các nước bắt quân và đỡ chiếu khi hết độ sâu.
    pub quiescence: bool,
    pub ordering: bool,
    pub table: bool,
    /// Chỉ dùng điểm trong bảng khi đúng độ sâu, thay vì từ độ sâu đó trở lên.
    pub same_depth_only: bool,
    /// Thử các nước sau bằng cửa sổ rỗng (PVS).
    pub pvs: bool,
    /// Tìm nông hơn với các nước xếp cuối (LMR). Cần `pvs`.
    pub reductions: bool,
    /// Bỏ nhánh mà điểm tĩnh đã cách xa cửa sổ.
    pub futility: bool,
    /// Khi bị chiếu thì tìm sâu thêm một lượt.
    pub check_extension: bool,
    /// Coi thế quay lại trong cùng nhánh tìm là lặp mãi, không đợi đủ số lần của luật.
    pub cycles: bool,
    /// Nhường thử một lượt, đối phương vẫn không gỡ được thì bỏ nhánh.
    pub null_move: bool,
    /// Giảm độ sâu theo cả độ sâu lẫn thứ tự nước, thay vì chỉ một hai lượt. Cần `reductions`.
    pub deep_reductions: bool,
    /// Gần hết độ sâu thì bỏ các nước yên tĩnh xếp cuối hoặc quá xa cửa sổ.
    pub skip_quiets: bool,
    /// Bắt đầu mỗi vòng bằng cửa sổ hẹp quanh điểm của vòng trước.
    pub aspiration: bool,
    /// Trừ điểm nước yên tĩnh đã thử mà không gây cắt, và nhớ nước hay sau từng nước đối phương.
    pub better_history: bool,
    /// Nước bắt quân lỗ thì thử sau cùng, và bỏ qua khi đã hết độ sâu.
    pub losing_captures: bool,
    /// Nghĩ hết giới hạn, và lấy cả nước tốt nhất của vòng còn dở.
    pub full_budget: bool,
    /// Khi ván đi tiếp thì dùng lại những gì đã tính ở nước trước.
    pub carry_over: bool,
    /// Các con số của cách tìm.
    pub tune: Tune,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            quiescence: true,
            ordering: true,
            table: true,
            same_depth_only: false,
            pvs: true,
            reductions: true,
            futility: true,
            check_extension: true,
            cycles: true,
            null_move: true,
            deep_reductions: true,
            skip_quiets: true,
            aspiration: true,
            better_history: true,
            losing_captures: true,
            full_budget: true,
            carry_over: true,
            tune: Tune::BEST,
        }
    }
}

impl Options {
    /// Cách tìm để phá cục: xét đủ nước thí, xét cả nước chiếu ở cuối đường tính, để ý bên thủ đang
    /// bị dọa chiếu bí, và nhìn thêm một lượt khi bên thủ chỉ còn một nước đáp.
    pub(crate) fn daring() -> Self {
        let mut options = Self {
            losing_captures: false,
            carry_over: false,
            ..Self::default()
        };
        options.tune.swap_take = 0;
        options.tune.swap_quiet = 0;
        options.tune.checks = 1;
        options.tune.mate_look = 1;
        options.tune.few_replies = 1;
        options
    }

    /// Cách tìm của bản đầu tiên. Thang điểm người chơi, nhận xét nước đi và độ khó của kho thế
    /// đều đã đo bằng bản này, nên phải giữ nguyên để số cũ và số mới so được với nhau.
    pub const FIRST: Self = Self {
        quiescence: true,
        ordering: true,
        table: true,
        same_depth_only: false,
        pvs: true,
        reductions: true,
        futility: true,
        check_extension: true,
        cycles: true,
        null_move: false,
        deep_reductions: false,
        skip_quiets: false,
        aspiration: false,
        better_history: false,
        losing_captures: false,
        full_budget: false,
        carry_over: false,
        tune: Tune::OFF,
    };

    /// Cho đúng điểm của minimax cùng độ sâu: không cắt tỉa chọn lọc, không tìm thêm.
    pub const EXACT: Self = Self {
        quiescence: false,
        ordering: true,
        table: true,
        same_depth_only: true,
        pvs: true,
        reductions: false,
        futility: false,
        check_extension: false,
        cycles: false,
        ..Self::FIRST
    };
}

/// Kết quả của vòng sâu nhất đã tìm xong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    /// Điểm nhìn từ bên đến lượt ở gốc.
    pub value: i32,
    /// Biến chính. Rỗng khi chưa xong vòng đầu.
    pub pv: Vec<Move>,
    pub depth: u32,
    pub nodes: u64,
    pub elapsed: Duration,
    /// Nước này là một cái bẫy: trong sáu cách nhìn nông, chừng này cách sẽ trả lời bằng nước
    /// thua. 0 là nước thường.
    pub trap: u32,
}

impl Report {
    /// Điểm theo giao ước: dương nghiêng Đỏ.
    pub fn score(&self, turn: Color) -> Score {
        let red = self.value * i32::from(turn.sign());
        match mate_distance(self.value) {
            Some(plies) => Score::Mate(plies as i32 * red.signum()),
            None => Score::Cp(red),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finish {
    Best {
        mv: Move,
        report: Report,
    },
    /// Ván đã kết thúc ở thế gốc, không có nước để đi.
    Over(Outcome),
    Cancelled,
}

/// Điểm của một nút.
#[derive(Clone, Copy)]
struct Value {
    score: i32,
    /// Điểm dựa trên lịch sử ván (lặp thế, số lượt không bắt quân), nên không đúng
    /// cho cùng bàn cờ đó với lịch sử khác và không được ghi vào bảng.
    historic: bool,
}

impl Value {
    fn board(score: i32) -> Self {
        Self {
            score,
            historic: false,
        }
    }

    fn historic(score: i32) -> Self {
        Self {
            score,
            historic: true,
        }
    }
}

/// Một thế trên đường từ thế gốc của ván đến nút đang xét.
#[derive(Clone, Copy)]
struct Frame {
    key: u64,
    /// Điểm tĩnh, dương nghiêng Đỏ.
    red: i32,
    /// Số quân còn tấn công được của cả hai bên.
    attackers: u8,
    /// Số Xe, Pháo, Mã của Đỏ và của Đen.
    heavy: [u8; 2],
    /// Hệ số của nhóm quân, xem `shapes.rs`.
    factor: i32,
    captured: i8,
    /// Nước dẫn tới thế này: mã quân đi, ô đi, ô đến.
    moved: (i8, u8, u8),
    /// Bên đến lượt có đang bị chiếu không. Trống là chưa ai hỏi.
    check: Option<bool>,
    /// Số lần thế này đã xuất hiện, kể cả lần này.
    seen: u32,
    /// Chỗ thế này xuất hiện gần nhất trước đó.
    before: Option<usize>,
    /// Tóm tắt các thế đã lặp từ lần bắt quân gần nhất.
    repeated: u64,
    /// Tóm tắt cả đường đi.
    path: u64,
    /// Tóm tắt chỗ đứng của Tốt hai bên, rồi các quân khác của Đỏ và của Đen.
    parts: [u64; 3],
    /// Tóm tắt chỗ đứng của Sĩ và Tượng hai bên.
    guards: u64,
}

/// Khóa của quân `cell` ở `sq` trong `parts`, và phần nó thuộc về.
fn part(cell: i8, sq: usize) -> (usize, u64) {
    let which = match cell {
        7 | -7 => 0,
        1.. => 1,
        _ => 2,
    };
    (which, mix((slot(cell, sq) + 1) as u64))
}

enum Entered {
    Leaf(Value),
    Inside { check: bool },
}

pub struct Searcher {
    table: Table,
    net: Option<Arc<Net>>,
    /// Ván và cách tìm của lần trước, để biết lần này có đi tiếp ván đó không.
    last: Option<(Position, Terms, Options)>,
    memory: Memory,
    /// Như `memory`, của từng luồng phụ.
    others: Vec<Memory>,
    /// Đối phương trong ván này, khi gài.
    foe: Option<Box<Foe>>,
    /// Tìm đòn kết liễu theo lối của bộ giải cờ thế.
    striker: Option<Box<Searcher>>,
    /// Những thế bộ giải đã chứng minh là bên đến lượt thắng, và trong nhiều nhất mấy nước.
    wins: Wins,
}

/// Khóa của thế đã là số trộn đều nên không cần băm lại.
pub(crate) type Wins = HashMap<u64, u32, BuildHasherDefault<Plain>>;

#[derive(Default)]
pub(crate) struct Plain(u64);

impl Hasher for Plain {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0 << 8 | u64::from(byte);
        }
    }

    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }
}

/// Xem [`Run::correction`]. Càng nhỏ càng nhanh, nhưng càng hay bỏ qua sai phía; ở 120 thì dưới hai phần nghìn.
const FAR: i32 = 90;
/// Số chỗ nhớ điểm mạng chấm, đủ 16 bit thấp của khóa để hai thế khác nhau không lẫn. 1 MB mỗi luồng.
const CORRECTIONS: usize = 1 << 17;

/// Những gì học được về thứ tự nước đi, dùng tiếp cho nước sau của cùng ván.
#[derive(Default)]
struct Memory {
    history: Vec<[i32; 90]>,
    follow: Vec<i16>,
    taken: Vec<i16>,
    fixes: Vec<i16>,
    origin: Vec<i16>,
    danger: Vec<i16>,
    soil: Vec<i16>,
    /// Xem [`Run::corrections`]. Mạng của một `Searcher` không đổi nên không phải quên.
    corrections: Vec<u64>,
}

impl Memory {
    /// Trả mọi bảng về 0, dùng lại chỗ cũ vì `follow` lớn.
    fn forget(&mut self, options: Options) {
        let clear = |table: &mut Vec<i16>, size: usize| {
            table.clear();
            table.resize(size, 0);
        };
        let when = |used: bool, size: usize| if used { size } else { 0 };
        self.corrections.resize(CORRECTIONS, 0);
        self.history.clear();
        self.history.resize(15, [0; 90]);
        clear(
            &mut self.follow,
            when(options.better_history, SLOTS * SLOTS),
        );
        clear(&mut self.taken, when(options.tune.taken > 0, SLOTS * 8));
        clear(&mut self.fixes, when(options.tune.fixing(), 14 * FIXES));
        clear(&mut self.origin, when(options.tune.origin > 0, 2 * 90 * 90));
        clear(&mut self.danger, when(options.tune.danger > 0, 8 * 90 * 90));
        clear(&mut self.soil, when(options.tune.soil > 0, SOILS * SLOTS));
    }

    /// Chuẩn bị cho lần tìm mới, `keep` là vẫn trong ván trước.
    fn renew(&mut self, keep: bool, options: Options) {
        if keep && !self.history.is_empty() {
            let scores = self.history.iter_mut().flatten();
            scores.for_each(|score| *score /= 2);
        } else {
            self.forget(options);
        }
    }
}

impl Searcher {
    /// `table_bytes` là trần RAM của bảng chuyển vị.
    pub fn new(table_bytes: usize) -> Self {
        Self {
            table: Table::new(table_bytes),
            net: None,
            last: None,
            memory: Memory::default(),
            others: Vec::new(),
            foe: None,
            striker: None,
            wins: Wins::default(),
        }
    }

    /// Từ giờ gặp thế này ở đâu trong nhánh thì biết ngay bên đến lượt thắng trong `moves` nước.
    pub(crate) fn learn_win(&mut self, key: u64, moves: u32) {
        let known = self.wins.entry(key).or_insert(moves);
        *known = moves.min(*known);
    }

    /// Quên các thế thắng đã học, khi sang thế khác.
    pub(crate) fn forget_wins(&mut self) {
        self.wins.clear();
    }

    pub(crate) fn maybe_with_net(table_bytes: usize, net: Option<&Arc<Net>>) -> Self {
        match net {
            Some(net) => Self::with_net(table_bytes, net.clone()),
            None => Self::new(table_bytes),
        }
    }

    /// Như [`Searcher::new`], với điểm tĩnh do `net` chỉnh thêm.
    pub fn with_net(table_bytes: usize, net: Arc<Net>) -> Self {
        Self {
            net: Some(net),
            ..Self::new(table_bytes)
        }
    }

    /// RAM thật của bảng chuyển vị.
    pub fn table_bytes(&self) -> usize {
        self.table.bytes()
    }

    /// Tìm nước cho bên đến lượt. `on_depth` nhận kết quả sau mỗi vòng tìm xong.
    ///
    /// Khi giới hạn bằng số nút hoặc độ sâu, cùng đầu vào luôn cho cùng kết quả.
    pub fn search(
        &mut self,
        pos: &Position,
        terms: Terms,
        limits: Limits,
        options: Options,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Report),
    ) -> Finish {
        self.run(pos, terms, None, limits, options, cancel, on_depth)
    }

    /// Như [`Searcher::search`], nhưng ở gốc chỉ xét `only`, để so nước này với nước tốt nhất
    /// ở cùng thế và cùng độ sâu. `only` phải là nước hợp lệ.
    #[allow(clippy::too_many_arguments)]
    pub fn search_move(
        &mut self,
        pos: &Position,
        terms: Terms,
        only: Move,
        limits: Limits,
        options: Options,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Report),
    ) -> Finish {
        debug_assert!(pos.is_legal(only));
        self.run(pos, terms, Some(only), limits, options, cancel, on_depth)
    }

    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        pos: &Position,
        terms: Terms,
        only: Option<Move>,
        limits: Limits,
        options: Options,
        cancel: &CancelToken,
        mut on_depth: impl FnMut(&Report),
    ) -> Finish {
        let started = Instant::now();
        if cancel.is_cancelled() {
            return Finish::Cancelled;
        }
        if let Some(outcome) = pos.outcome_under(terms) {
            return Finish::Over(outcome);
        }
        // Tìm riêng một nước thì phải độc lập, để hai lần so được với nhau.
        let last = self.last.take();
        let carry = options.carry_over && only.is_none();
        let keep = carry
            && last.is_some_and(|(last, same_terms, same)| {
                same_terms == terms && same == options && continues(pos, &last)
            });
        self.table.start_search(keep);
        self.table.keep_deep = options.tune.table_keep as u8;
        if options.tune.strike > 0 && self.striker.is_none() {
            let striker = Self::maybe_with_net(8 << 20, self.net.as_ref());
            self.striker = Some(Box::new(striker));
        }
        // Từ đây là các con số của riêng lần tìm này.
        let asked = options;
        let options = match &self.foe {
            Some(foe) if options.tune.weave > 0 => foe.mood.tuned(options, ripe(pos)),
            _ => options,
        };
        let mut memory = mem::take(&mut self.memory);
        memory.renew(keep, options);
        let table = &self.table;
        let net = self.net.as_deref();
        let team = Team::default();
        let begin = |memory| {
            let mut run = Run::new(
                table, net, pos, terms, limits, options, cancel, started, memory, &team,
            );
            run.only = only;
            run.wins = (!self.wins.is_empty()).then_some(&self.wins);
            run
        };
        let helpers = limits.threads.saturating_sub(1);
        self.others.resize_with(helpers, Memory::default);
        let others = &mut self.others;
        let foe = &mut self.foe;
        let striker = self.striker.as_deref_mut();
        let (report, mut run) = thread::scope(|scope| {
            // Cả khi luồng chính lỗi, luồng phụ vẫn phải dừng.
            let _done = Done(&team);
            for (index, memory) in others.iter_mut().enumerate() {
                let begin = &begin;
                // Nơi không mở được luồng, như trình duyệt, thì chỉ luồng chính tìm.
                let _ = thread::Builder::new()
                    .name("cino-engine-phu".into())
                    .stack_size(STACK)
                    .spawn_scoped(scope, move || {
                        memory.renew(keep, options);
                        let mut run = begin(mem::take(memory));
                        run.helper = Some(index);
                        run.deepen(&mut |_| {});
                        *memory = run.memory();
                    });
            }
            let mut run = begin(memory);
            let (trap, strike) = (
                options.tune.trap.clamp(0, 45),
                options.tune.strike.clamp(0, 45),
            );
            let path = options.tune.path.clamp(0, 60);
            let share = (trap + strike).min(90 - path) as u32 + path as u32;
            if share == 0 || only.is_some() {
                return (run.deepen(&mut on_depth), run);
            }
            run.limits.time = limits.time.map(|time| time * (100 - share) / 100);
            run.limits.nodes = limits.nodes / 100 * u64::from(100 - share);
            let mut report = run.deepen(&mut on_depth);
            if path > 0
                && let Some(report) = &mut report
            {
                run.stopped = false;
                let upto = 100 - share + path as u32;
                run.limits.time = limits.time.map(|time| time * upto / 100);
                run.limits.nodes = limits.nodes / 100 * u64::from(upto);
                run.find_path(report);
            }
            run.limits = limits;
            if let Some(report) = &mut report {
                run.stopped = false;
                let before = report.value;
                let found = striker.and_then(|s| run.strike(s, strike as u32, report));
                let struck = found.as_ref().is_some_and(|f| f.value >= MATE_BOUND);
                if let (Some(found), Some(foe)) = (found, foe.as_mut()) {
                    foe.mood.near_miss(&found, before);
                }
                if !struck && trap > 0 {
                    match options.tune.weave > 0 {
                        true => run.weave(foe, report),
                        false => run.set_trap(foe, report),
                    }
                }
            }
            (report, run)
        });
        if cancel.is_cancelled() {
            return Finish::Cancelled;
        }
        let finish = match report {
            Some(report) => Finish::Best {
                mv: report.pv[0],
                report,
            },
            None => match (run.fallback(), only) {
                (Finish::Best { report, .. }, Some(mv)) => Finish::Best { mv, report },
                (finish, _) => finish,
            },
        };
        self.memory = run.memory();
        if carry {
            self.last = Some((pos.clone(), terms, asked));
        }
        finish
    }
}

/// `pos` có phải là `last` đi thêm vài nước không.
pub(crate) fn continues(pos: &Position, last: &Position) -> bool {
    let more = pos.ply().saturating_sub(last.ply());
    let mut back = pos.clone();
    (0..more).for_each(|_| {
        back.unmake();
    });
    more <= 4 && back == *last
}

/// Luồng tìm đệ quy sâu tới [`MAX_PLY`], rộng hơn ngăn xếp mặc định cho chắc.
pub(crate) const STACK: usize = 8 << 20;

/// Cái các luồng của một lần tìm dùng chung, ngoài bảng chuyển vị.
#[derive(Default)]
struct Team {
    /// Luồng chính đã xong.
    done: AtomicBool,
    /// Số nút các luồng phụ đã tìm.
    nodes: AtomicU64,
}

struct Done<'a>(&'a Team);

impl Drop for Done<'_> {
    fn drop(&mut self) {
        self.0.done.store(true, Ordering::Relaxed);
    }
}

pub(crate) struct Run<'a> {
    table: &'a Table,
    team: &'a Team,
    /// Số thứ tự của luồng phụ. Trống là luồng chính.
    helper: Option<usize>,
    net: Option<&'a Net>,
    /// Xem [`Searcher::learn_win`].
    wins: Option<&'a Wins>,
    /// Số nút đã dùng để đi ngược, xem [`Run::walk_back`].
    walked: u64,
    /// Lớp ẩn của các thế đầu trong `frames`, tính tới đâu dùng tới đó. Chỗ sau `known` là cũ.
    sums: Vec<Sums>,
    /// Của thế vừa chấm gần nhất, khi mạng dùng tới.
    marks: Option<Box<Marks>>,
    known: usize,
    /// Để Tướng đổi chỗ thì khỏi cộng lại cả bàn.
    seen: Option<Seen>,
    pos: Position,
    terms: Terms,
    limits: Limits,
    options: Options,
    /// Nước duy nhất được xét ở gốc.
    only: Option<Move>,
    cancel: &'a CancelToken,
    started: Instant,
    nodes: u64,
    stopped: bool,
    /// Độ sâu của vòng đang tìm.
    depth: u32,
    /// Vừa làm việc lâu, phải xem đồng hồ ngay ở nút sau.
    clock_due: bool,
    frames: Vec<Frame>,
    /// Chỗ của gốc tìm trong `frames`.
    root: usize,
    /// Biến chính tính từ mỗi lượt.
    pv: Vec<Vec<Move>>,
    /// Bộ đệm nước đi của mỗi lượt.
    moves: Vec<Vec<(i32, Move)>>,
    scratch: Vec<Move>,
    killers: Vec<[Option<Move>; 2]>,
    /// Điểm các nước yên tĩnh từng gây cắt, theo mã quân và ô đến.
    history: Vec<[i32; 90]>,
    /// Như `history`, nhưng theo cả nước đi trước đó một và hai lượt.
    follow: Vec<i16>,
    /// Như `history` cho nước bắt quân, theo cả loại quân bị bắt.
    taken: Vec<i16>,
    /// Điểm tĩnh thường sai bao nhiêu ở các thế giống thế này: Tốt, quân Đỏ, quân Đen, nước vừa
    /// đi. Mỗi phần `FIXES` chỗ cho từng bên đến lượt.
    fixes: Vec<i16>,
    /// Như `history`, nhưng theo ô đi và ô đến của từng bên. Rỗng khi `Tune::origin` là 0.
    origin: Vec<i16>,
    /// Như `origin`, chia bốn theo ô đi và ô đến có đang bị đối phương ngó tới không. Rỗng khi
    /// `Tune::danger` là 0.
    danger: Vec<i16>,
    /// Khóa của thế và mọi ô đối phương của thế ấy đang bắt được, để khỏi tính lại.
    /// Ô mà Đỏ rồi Đen bắt được, kèm khóa của thế đã tính.
    watched: [(u64, Reach); 2],
    /// Như `history`, nhưng theo cả chỗ đứng của Tốt hai bên.
    soil: Vec<i16>,
    /// Phần mạng chấm của các thế vừa gặp: nửa trên của khóa, rồi điểm ở 16 bit cuối. Một thế được
    /// hỏi lại nhiều lần, mà mạng là phần tốn nhất của một nút.
    corrections: Vec<u64>,
    /// Mọi ô đối phương đang bắt được, ở nút đang xếp nước.
    reach: u128,
    /// Theo loại quân của mình: những ô mà quân rẻ hơn của họ đang bắt được.
    cheaper: [u128; 8],
    /// Theo loại quân: những ô mà quân ấy của bên đến lượt đi vào thì dọa bắt được quân nào đó.
    aims: Aims,
    /// Quân của bên đến lượt đang bị dọa ăn có lời và cái giá, ở nút đang xếp nước.
    hanging: Vec<(u8, i32)>,
    /// Nước không được xét ở mỗi lượt, khi đang hỏi các nước khác có kém hẳn không.
    without: Vec<Option<Move>>,
    /// Số lần đã kéo dài thêm trong nhánh.
    doubled: Vec<u8>,
    /// Nút ở từng tầng có nằm trên, hay từng nằm trên nhánh chính.
    main: Vec<bool>,
    /// Số lần bị cắt ở mỗi lượt, tính từ lần cuối nút ông của nó được xét.
    cuts: Vec<u32>,
    /// Nút ở mỗi lượt vừa bị tìm nông đi mấy lượt.
    reduced: Vec<i32>,
    /// Nước tốt nhất ở gốc trong vòng đang tìm dở, kèm điểm và biến chính.
    partial: Option<(i32, Vec<Move>)>,
    /// Nước yên tĩnh vừa bác được một nước, theo mã quân và ô đến của nước bị bác.
    answers: Vec<[Option<Move>; 90]>,
    /// Các nước yên tĩnh đã thử ở mỗi lượt.
    tried: Vec<Vec<Move>>,
    /// Điểm tĩnh ở mỗi lượt, để biết thế đang tốt lên hay xấu đi.
    statics: Vec<Option<i32>>,
    /// Kết luận của luật thi đấu theo đường đi, vì phân xử vòng lặp rất chậm.
    verdicts: HashMap<u64, Option<Outcome>>,
    /// Bên đuổi dai trong từng vòng lặp đã gặp.
    chasers: HashMap<u64, Option<Color>>,
}

fn mix(x: u64) -> u64 {
    let x = (x ^ (x >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
    let x = (x ^ (x >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^ (x >> 32)
}

impl<'a> Run<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        table: &'a Table,
        net: Option<&'a Net>,
        pos: &Position,
        terms: Terms,
        limits: Limits,
        options: Options,
        cancel: &'a CancelToken,
        started: Instant,
        memory: Memory,
        team: &'a Team,
    ) -> Self {
        let played: Vec<Move> = pos.moves().collect();
        let mut start = pos.clone();
        while start.unmake().is_some() {}
        let cells = || start.board().iter().enumerate();
        let first = Frame {
            key: start.key(),
            red: cells().map(|(sq, &cell)| cell_score(cell, sq)).sum(),
            attackers: cells().filter(|&(_, &cell)| can_attack(cell)).count() as u8,
            factor: Shapes::bundled().factor(shape(start.board())),
            heavy: [1, -1].map(|side| cells().filter(|&(_, &c)| is_heavy(c * side)).count() as u8),
            captured: 0,
            moved: (0, 0, 0),
            check: None,
            seen: 1,
            before: None,
            repeated: 0,
            path: mix(start.key()),
            parts: cells().filter(|&(_, &cell)| cell != 0).fold(
                [0; 3],
                |mut parts, (sq, &cell)| {
                    let (which, key) = part(cell, sq);
                    parts[which] ^= key;
                    parts
                },
            ),
            guards: cells()
                .filter(|&(_, &cell)| matches!(cell, 2 | 3 | -2 | -3))
                .fold(0, |guards, (sq, &cell)| guards ^ part(cell, sq).1),
        };
        let sums: Vec<_> = net
            .map(|net| Sums::new(net, start.board()))
            .into_iter()
            .collect();
        let mut run = Self {
            table,
            team,
            helper: None,
            net,
            wins: None,
            walked: 0,
            known: sums.len(),
            marks: net
                .filter(|net| !net.marks.is_empty())
                .map(|_| Box::new(Marks::new())),
            sums,
            seen: net.map(Seen::new),
            pos: start,
            terms,
            limits,
            options,
            only: None,
            cancel,
            started,
            nodes: 0,
            stopped: false,
            depth: 0,
            clock_due: false,
            frames: vec![first],
            root: played.len(),
            pv: vec![Vec::new(); MAX_PLY + 2],
            moves: vec![Vec::new(); MAX_PLY + 2],
            scratch: Vec::new(),
            killers: vec![[None; 2]; MAX_PLY + 2],
            history: memory.history,
            follow: memory.follow,
            taken: memory.taken,
            fixes: memory.fixes,
            origin: memory.origin,
            danger: memory.danger,
            watched: [(0, Reach::default()); 2],
            soil: memory.soil,
            corrections: memory.corrections,
            reach: 0,
            cheaper: [0; 8],
            aims: Aims::default(),
            hanging: Vec::new(),
            without: vec![None; MAX_PLY + 2],
            doubled: vec![0; MAX_PLY + 3],
            main: vec![false; MAX_PLY + 3],
            cuts: vec![0; MAX_PLY + 4],
            reduced: vec![0; MAX_PLY + 3],
            partial: None,
            answers: vec![[None; 90]; 15],
            tried: vec![Vec::new(); MAX_PLY + 2],
            statics: vec![None; MAX_PLY + 2],
            verdicts: HashMap::new(),
            chasers: HashMap::new(),
        };
        for mv in played {
            run.make(mv);
        }
        run
    }

    fn memory(&mut self) -> Memory {
        Memory {
            history: mem::take(&mut self.history),
            follow: mem::take(&mut self.follow),
            taken: mem::take(&mut self.taken),
            fixes: mem::take(&mut self.fixes),
            origin: mem::take(&mut self.origin),
            danger: mem::take(&mut self.danger),
            soil: mem::take(&mut self.soil),
            corrections: mem::take(&mut self.corrections),
        }
    }

    /// Số nút của mọi luồng.
    fn total(&self) -> u64 {
        self.nodes + self.team.nodes.load(Ordering::Relaxed)
    }

    fn deepen(&mut self, on_depth: &mut impl FnMut(&Report)) -> Option<Report> {
        let only_move = self.pos.legal_moves().len() == 1;
        let mut done: Option<Report> = None;
        for depth in 1..=self.limits.depth.min(MAX_PLY as u32) {
            // Nửa số luồng phụ đi trước một lượt, để không cùng làm một việc.
            let depth = depth + self.helper.map_or(0, |index| index as u32 % 2);
            self.depth = depth;
            self.partial = None;
            let value = self.look(depth as i32, done.as_ref().map(|r| r.value));
            if self.stopped {
                // Vòng dở luôn thử nước tốt nhất của vòng trước đầu tiên, nên nước nó đang
                // giữ ít nhất cũng tốt bằng.
                if self.options.full_budget
                    && let Some(report) = &mut done
                    && let Some((value, pv)) = self.partial.take()
                {
                    report.value = value;
                    report.pv = pv;
                }
                break;
            }
            let report = Report {
                value: value.score,
                pv: self.pv[0].clone(),
                depth,
                nodes: self.total(),
                elapsed: self.started.elapsed(),
                trap: 0,
            };
            on_depth(&report);
            if self.options.tune.back > 0 && self.helper.is_none() && depth > 4 && !only_move {
                self.walk_back(&report);
            }
            done = Some(report);
            if self.stopped {
                break;
            }
            if only_move || mate_distance(value.score).is_some_and(|plies| plies <= depth) {
                break;
            }
            // Vòng sau thường tốn hơn tổng các vòng trước, bắt đầu cũng không kịp xong.
            let late = |limit: Duration| self.started.elapsed() > limit / 2;
            if self.options.full_budget {
                continue;
            }
            if self.total() > self.limits.nodes / 2 || self.limits.time.is_some_and(late) {
                break;
            }
        }
        // Số nút và thời gian gồm cả vòng bỏ dở.
        if let Some(report) = &mut done {
            report.nodes = self.total();
            report.elapsed = self.started.elapsed();
        }
        done
    }

    /// Đi hết đường đang tính, tới tàn cuộc hay trung cuộc ở cuối đường, rồi đi ngược về: ở mỗi chặng
    /// nhìn sâu hơn cách tìm xuôi, từ ghế của bên tới lượt. Kết quả nằm trong bảng, nên chặng trước
    /// đó thấy ngay. Bên nào hóa ra thua thì càng lùi càng nhìn kỹ, cho tới chỗ cuối cùng họ còn nước
    /// giữ được; vòng xuôi sau sẽ gặp lại nước ấy.
    fn walk_back(&mut self, report: &Report) {
        let tune = self.options.tune;
        let share = tune.back as u64;
        let total = self.total();
        if report.value.abs() >= MATE_BOUND || self.walked * 100 >= total * share {
            return;
        }
        let room = (total * share).saturating_sub(self.walked * 100) / 100 + total * share / 100;
        let limits = self.limits;
        self.limits.nodes = limits.nodes.min(total + room);
        let begin = self.nodes;
        let kept = (tune.back_apart > 0).then(|| {
            (
                self.history.clone(),
                self.follow.clone(),
                self.taken.clone(),
                self.fixes.clone(),
            )
        });
        let mut line = Vec::new();
        while line.len() < tune.back_far as usize {
            let next = match report.pv.get(line.len()) {
                Some(&mv) => Some(mv),
                None => self
                    .table
                    .get(self.table_key(1))
                    .and_then(|known| known.mv()),
            };
            let Some(mv) = next.filter(|mv| self.pos.legal_moves().contains(mv)) else {
                break;
            };
            self.make(mv);
            line.push(mv);
            if self.pos.repetitions() > 1 || self.pos.outcome_under(self.terms).is_some() {
                self.unmake();
                line.pop();
                break;
            }
        }
        let mut more = tune.back_more;
        let depth = report.depth as i32;
        // Hai ghế liền nhau cùng thấy đúng như đã tưởng thì đường này tin được, khỏi lùi tiếp.
        let mut calm = 0;
        for ply in (1..=line.len()).rev() {
            if !self.stopped && calm < 2 {
                let ours = if ply % 2 == 0 {
                    report.value
                } else {
                    -report.value
                };
                let deep = (depth - ply as i32).max(0) + more;
                let value = self.worth(
                    deep,
                    ours - tune.back_doubt - 20,
                    ours + tune.back_doubt + 20,
                    ply,
                );
                // Bên này không giữ được như đã tưởng: lùi thêm và nhìn kỹ hơn để tìm chỗ ngoặt.
                if self.stopped {
                    calm = 2;
                } else if value < ours - tune.back_doubt {
                    more = (more + 1).min(tune.back_more + 2);
                    calm = 0;
                } else if tune.back_calm > 0 && value < ours + tune.back_doubt {
                    calm += 1;
                }
            }
            self.unmake();
        }
        self.walked += self.nodes - begin;
        if let Some(kept) = kept {
            (self.history, self.follow, self.taken, self.fixes) = kept;
        }
        self.limits = limits;
        let late = limits
            .time
            .is_some_and(|time| self.started.elapsed() >= time);
        if self.total() < limits.nodes && !late && !self.cancel.is_cancelled() {
            self.stopped = false;
        }
    }

    /// Một vòng ở gốc. Cửa sổ hẹp trượt ra ngoài thì nới dần cho tới khi điểm nằm trong.
    fn look(&mut self, depth: i32, last: Option<i32>) -> Value {
        let tune = self.options.tune;
        let (mut alpha, mut beta, mut width) = (-INFINITY, INFINITY, 30);
        if tune.window > 0 {
            width = tune.window;
        }
        let mut less = 0;
        if let Some(last) = last
            && self.options.aspiration
            && depth >= 4
            && last.abs() < MATE_BOUND
        {
            (alpha, beta) = (last - width, last + width);
        }
        loop {
            let value = self.node((depth - less).max(1), alpha, beta, 0, false);
            let low = value.score <= alpha && alpha > -INFINITY;
            let high = value.score >= beta && beta < INFINITY;
            if self.stopped || !(low || high) {
                return value;
            }
            width *= if tune.window > 0 { 2 } else { 4 };
            less = if high { less + tune.window_less } else { 0 };
            let wide = width > 1_000 || value.score.abs() >= MATE_BOUND;
            if low {
                alpha = if wide { -INFINITY } else { value.score - width };
            } else {
                beta = if wide { INFINITY } else { value.score + width };
            }
        }
    }

    /// Nước hợp lệ khi chưa xong vòng đầu: nước tốt nhất trong số đã thử, còn nếu chưa
    /// thử xong nước nào thì bắt quân có lời trước và tránh nước thua ngay.
    fn fallback(&mut self) -> Finish {
        let value = self.static_score(None);
        self.pos.legal_moves_into(&mut self.scratch);
        self.rank(0, None, false);
        let mut moves = mem::take(&mut self.moves[0]);
        moves.sort_by_key(|&(rank, _)| -rank);
        let us = self.pos.turn();
        let loses = |pos: &mut Position, mv| {
            pos.make(mv);
            let end = pos.outcome_under(self.terms);
            pos.unmake();
            end.is_some_and(|end| end.winner == winner(us.opposite()))
        };
        let tried = self.pv[0].first().copied();
        let mv = tried
            .into_iter()
            .chain(moves.iter().map(|&(_, mv)| mv))
            .find(|&mv| !loses(&mut self.pos, mv))
            .unwrap_or(moves[0].1);
        Finish::Best {
            mv,
            report: Report {
                value,
                pv: Vec::new(),
                depth: 0,
                nodes: self.total(),
                elapsed: self.started.elapsed(),
                trap: 0,
            },
        }
    }

    /// Bên bị chiếu chỉ còn vài nước đáp thì nhìn thêm một lượt: chặn hết đường lui rồi mới đánh.
    fn cornered(&mut self, ply: usize) -> bool {
        let few = self.options.tune.few_replies;
        if few == 0 || ply as u32 > self.depth * 2 {
            return false;
        }
        self.pos.legal_moves_into(&mut self.scratch);
        self.scratch.len() as i32 <= few
    }

    /// Luồng này có canh lời dọa chiếu bí không. Canh ở mọi luồng thì đánh cả ván yếu đi, nên khi
    /// chơi cờ chỉ giao cho một luồng phụ.
    fn watching(&self) -> bool {
        match self.options.tune.mate_look {
            0 => false,
            1 => true,
            _ => self.helper == Some(0),
        }
    }

    /// Bên đến lượt mà đi nước vu vơ thì có bị chiếu bí ngay không. Điểm tĩnh không thấy được điều
    /// này, nên cắt theo điểm tĩnh sẽ bỏ sót những đòn thí quân.
    fn mated_if_idle(&mut self, ply: usize, cut: bool) -> bool {
        if ply == 0 || self.top().moved.0 == 0 {
            return false;
        }
        self.pass();
        let value = self.child(1, -MATE_BOUND, 1 - MATE_BOUND, ply, !cut);
        self.unmake();
        !self.stopped && value.score <= -MATE_BOUND
    }

    // Những chỗ mà `trap.rs` cần.

    pub(crate) fn options(&self) -> Options {
        self.options
    }

    pub(crate) fn terms(&self) -> Terms {
        self.terms
    }

    pub(crate) fn position(&self) -> &Position {
        &self.pos
    }

    pub(crate) fn play(&mut self, mv: Move) {
        self.make(mv);
    }

    pub(crate) fn undo(&mut self) {
        self.unmake();
    }

    /// Nếu mình nhường lượt thì đối phương muốn đi đường nào, và khi đó mình được bao nhiêu điểm.
    /// Trống khi đang bị chiếu hoặc hết giờ.
    pub(crate) fn their_plan(&mut self, depth: i32) -> Option<(Vec<Move>, i32)> {
        if self.pos.in_check() {
            return None;
        }
        self.pass();
        let score = -self.worth(depth.max(1), -MATE_BOUND, MATE_BOUND, 1);
        let line = self.pv[1].clone();
        self.unmake();
        (!self.stopped && !line.is_empty()).then_some((line, score))
    }

    /// Nước đầu của đường vừa tìm được ở nút cách gốc `ply` lượt.
    pub(crate) fn line_at(&self, ply: usize) -> Option<Move> {
        self.pv[ply].first().copied()
    }

    /// Giới hạn và lệnh hủy của lần tìm này, để việc phụ dùng chung.
    pub(crate) fn budget(&self) -> (Limits, &CancelToken) {
        (self.limits, self.cancel)
    }

    pub(crate) fn out_of_time(&self) -> bool {
        self.stopped
    }

    /// Điểm của bên đến lượt ở thế hiện tại, cách gốc `ply` lượt.
    pub(crate) fn worth(&mut self, depth: i32, alpha: i32, beta: i32, ply: usize) -> i32 {
        self.node(depth, alpha, beta, ply, false).score
    }

    fn top(&self) -> &Frame {
        self.frames.last().expect("luôn có thế gốc của ván")
    }

    /// Bên đến lượt có đang bị chiếu không, nhớ lại cho lần hỏi sau.
    fn check(&mut self) -> bool {
        let frame = self.frames.last_mut().expect("luôn có thế gốc của ván");
        *frame
            .check
            .get_or_insert_with(|| self.pos.checked_by_last())
    }

    /// `window` là cửa sổ đang hỏi, khi chỉ cần biết điểm nằm phía nào của nó, xem [`Run::correction`].
    fn static_score(&mut self, window: Option<(i32, i32)>) -> i32 {
        let mut score = self.raw_score(window);
        let stale = self.options.tune.stale;
        if stale > 0 {
            score -= score * (self.pos.quiet_plies() as i32).min(stale) / stale;
        }
        let share = self.options.tune.shape;
        if share == 0 {
            return score;
        }
        let heavy = self.top().heavy.map(i32::from);
        if heavy[0] + heavy[1] > self.options.tune.shape_heavy {
            return score;
        }
        let factor = self.top().factor.min(self.options.tune.shape_most);
        let factor = EVEN + (factor - EVEN) * share / 64;
        (score * factor / EVEN).clamp(1 - MATE_BOUND, MATE_BOUND - 1)
    }

    fn raw_score(&mut self, window: Option<(i32, i32)>) -> i32 {
        let turn = self.pos.turn();
        let plain = self.top().red * i32::from(turn.sign());
        let tension = self.tension();
        match self.net {
            Some(net) => {
                let window = window.map(|(low, high)| (low - plain, high - plain));
                let score = plain + self.correction(net, turn, window);
                debug_assert!(window.is_some() || score == net.evaluate(&self.pos));
                #[cfg(feature = "peek")]
                crate::learn::note(self.pos.board(), turn == Color::Red, score);
                score + tension
            }
            None => plain + tension,
        }
    }

    /// Phần chênh của mạng cho thế hiện tại, nhớ lại nếu vừa tính.
    ///
    /// Các đầu vào của `marks.rs` hiếm khi đổi điểm quá [`FAR`], mà tính chúng thì lâu. Nên khi có
    /// `window` và phần kia của mạng đã cho điểm nằm ngoài cửa sổ xa hơn thế, thì bỏ qua chúng.
    fn correction(&mut self, net: &Net, turn: Color, window: Option<(i32, i32)>) -> i32 {
        // Mỗi ô nhớ gồm khóa, một bit cho biết điểm còn thiếu phần `marks.rs`, rồi 16 bit điểm.
        const ROUGH: u64 = 1 << 16;
        const LOW: u64 = ROUGH | u16::MAX as u64;
        let far = |rough: i32| {
            window.is_some_and(|(low, high)| rough >= high + FAR || rough <= low - FAR)
        };
        let key = self.top().key;
        let slot = key as usize % CORRECTIONS;
        let known = self.corrections[slot];
        if (known ^ key) & !LOW == 0 {
            let score = i32::from(known as i16);
            if known & ROUGH == 0 || far(score) {
                return score;
            }
        }
        self.current_sums(net);
        let now = self.frames.len() - 1;
        let mut total = net.total(&self.sums[now], turn);
        let mut rough = false;
        if self.marks.is_some() {
            rough = far(net.scaled(&self.sums[now], total));
            if !rough {
                let by = [Color::Red, Color::Black].map(|color| self.watch(color));
                let sides = [Color::Red, Color::Black].map(|color| self.pos.cells_of(color));
                if let Some(marks) = &mut self.marks {
                    marks.follow(net, self.pos.board(), sides, &by);
                    total += net.added(&self.sums[now], marks, turn);
                }
            }
        }
        let score = net.scaled(&self.sums[now], total);
        self.corrections[slot] =
            (key & !LOW) | (u64::from(rough) * ROUGH) | u64::from(score as i16 as u16);
        score
    }

    /// Bên ở gốc muốn giữ thế căng: mỗi quân mạnh mất đi kể từ gốc, của bên nào cũng vậy, thì bên
    /// đó kém đi một ít. Bàn càng ít quân thì đối thủ càng dễ đi đúng và ván càng dễ hòa.
    fn tension(&self) -> i32 {
        let tension = self.options.tune.tension;
        if tension == 0 {
            return 0;
        }
        let count = |index: usize| self.frames[index].heavy.map(i32::from).iter().sum::<i32>();
        let now = self.frames.len() - 1;
        let gone = count(self.root) - count(now);
        if (now - self.root).is_multiple_of(2) {
            -tension * gone
        } else {
            tension * gone
        }
    }

    /// Lớp ẩn của thế hiện tại. Nhiều nút không cần điểm tĩnh, nên chỉ tính khi được hỏi.
    fn current_sums(&mut self, net: &Net) -> &Sums {
        let now = self.frames.len();
        while self.known < now {
            let frame = &self.frames[self.known];
            let (moved, from, to) = frame.moved;
            let (from, to) = (usize::from(from), usize::from(to));
            if self.sums.len() == self.known {
                self.sums.push(self.sums[self.known - 1].clone());
            }
            let (done, rest) = self.sums.split_at_mut(self.known);
            rest[0].follow(&done[self.known - 1], net, moved, from, to, frame.captured);
            self.known += 1;
        }
        &self.sums[now - 1]
    }

    fn make(&mut self, mv: Move) {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let (moved, captured) = (self.pos.board()[from], self.pos.board()[to]);
        // Các thế trước phải tính xong khi còn biết bàn cờ, rồi thế sau nước này tính từ đầu.
        let regroup = self.net.filter(|_| regroups(moved, from, to));
        if let Some(net) = regroup {
            self.current_sums(net);
        }
        let last = *self.top();
        // Nạp trước hàng của thế sau, để lúc hỏi bảng khỏi phải chờ bộ nhớ.
        let path = if captured == 0 { last.repeated } else { 0 };
        let next = self.pos.key_after(mv);
        self.table.prefetch(next ^ path);
        prefetch(&self.corrections[next as usize % CORRECTIONS]);
        self.pos.make(mv);
        let key = self.pos.key();
        // Cùng lượt thì cách nhau số lượt chẵn, và phải đi ít nhất bốn lượt mới quay lại.
        let now = self.frames.len();
        let oldest = now - self.pos.quiet_plies() as usize;
        let before = (oldest..(now + 1).saturating_sub(4))
            .rev()
            .filter(|i| (now - i).is_multiple_of(2))
            .find(|&i| self.frames[i].key == key);
        let seen = 1 + before.map_or(0, |i| self.frames[i].seen);
        let mut repeated = path;
        if seen > 1 {
            repeated ^= mix(key.wrapping_add(u64::from(seen)));
        }
        let mut heavy = last.heavy;
        heavy[usize::from(captured < 0)] -= u8::from(is_heavy(captured.abs()));
        // Nhóm quân chỉ đổi khi mất quân hoặc Tốt qua sông.
        let crossed = moved.abs() == 7 && (from < 45) != (to < 45);
        let factor = if self.options.tune.shape > 0 && (captured != 0 || crossed) {
            Shapes::bundled().factor(shape(self.pos.board()))
        } else {
            last.factor
        };
        let mut parts = last.parts;
        let mut guards = last.guards;
        for (cell, sq) in [(moved, from), (moved, to), (captured, to)] {
            if cell != 0 {
                let (which, key) = part(cell, sq);
                parts[which] ^= key;
                if matches!(cell, 2 | 3 | -2 | -3) {
                    guards ^= key;
                }
            }
        }
        self.frames.push(Frame {
            parts,
            guards,
            key,
            heavy,
            factor,
            red: last.red + cell_score(moved, to)
                - cell_score(moved, from)
                - cell_score(captured, to),
            attackers: last.attackers - u8::from(can_attack(captured)),
            captured,
            moved: (moved, mv.from(), mv.to()),
            check: None,
            seen,
            before,
            repeated,
            path: mix(last.path ^ key),
        });
        if let Some(net) = regroup
            && let Some(seen) = &mut self.seen
        {
            if self.sums.len() == self.known {
                self.sums.push(self.sums[self.known - 1].clone());
            }
            let (done, rest) = self.sums.split_at_mut(self.known);
            rest[0].follow(&done[self.known - 1], net, moved, from, to, captured);
            rest[0].regroup(net, self.pos.board(), moved < 0, seen);
            self.known += 1;
        }
    }

    /// Nhường lượt. Hoàn tác bằng [`Run::unmake`] như một nước thường.
    fn pass(&mut self) {
        self.pos.pass();
        let (last, key) = (*self.top(), self.pos.key());
        self.table.prefetch(key);
        self.frames.push(Frame {
            key,
            captured: 0,
            moved: (0, 0, 0),
            check: None,
            seen: 1,
            before: None,
            repeated: 0,
            path: mix(last.path ^ key),
            ..last
        });
    }

    fn unmake(&mut self) {
        self.frames.pop();
        self.known = self.known.min(self.frames.len());
        self.pos.unmake();
    }

    /// Đếm nút và kiểm tra mọi giới hạn. `true` khi phải dừng.
    fn stop(&mut self) -> bool {
        if self.stopped {
            return true;
        }
        let late = |limit: Duration| self.started.elapsed() >= limit;
        let look = mem::take(&mut self.clock_due) || self.nodes.is_multiple_of(CLOCK_PERIOD);
        if self.helper.is_some() {
            self.stopped = self.team.done.load(Ordering::Relaxed);
            if !self.stopped && self.nodes > 0 && self.nodes.is_multiple_of(TALLY) {
                self.team.nodes.fetch_add(TALLY, Ordering::Relaxed);
            }
        }
        self.stopped = self.stopped
            || self.total() >= self.limits.nodes
            || self.cancel.is_cancelled()
            || look && self.limits.time.is_some_and(late);
        if !self.stopped {
            self.nodes += 1;
        }
        self.stopped
    }

    fn enter(&mut self, ply: usize) -> Entered {
        self.pv[ply].clear();
        if self.stop() {
            return Entered::Leaf(Value::board(0));
        }
        let check = self.check();
        if ply > 0
            && let Some(value) = self.adjudicate(ply)
        {
            return Entered::Leaf(value);
        }
        if ply >= MAX_PLY {
            return Entered::Leaf(Value::board(self.static_score(None)));
        }
        Entered::Inside { check }
    }

    /// Kết quả ván tại nút này, trừ hết nước đi. Chỉ hỏi luật khi có thể có kết quả,
    /// vì hỏi ở mọi nút thì quá chậm.
    fn adjudicate(&mut self, ply: usize) -> Option<Value> {
        let frame = *self.top();
        let quiet = self.pos.quiet_plies();
        let casual = self.terms.ruleset == Ruleset::CasualV1;
        // Điều chín hiệp tấn công cần 22 lượt. Phân xử nó tốn cỡ một mili giây, nên chỉ
        // xét ở nước sắp đi và nước đáp.
        let long_attack = !casual && quiet >= 22 && ply <= 2;
        if frame.seen >= 3 || quiet >= self.quiet_limit() || long_attack {
            let end = if casual {
                self.pos.outcome_under(self.terms)
            } else {
                self.verdict(frame.path)
            };
            if let Some(end) = end {
                return Some(Value::historic(self.ended(end, ply)));
            }
        }
        if frame.attackers == 0
            && let Some(end) = self.pos.outcome_under(self.terms)
        {
            return Some(Value::board(self.ended(end, ply)));
        }
        let back = frame
            .before
            .filter(|&i| self.options.cycles && i >= self.root)?;
        Some(Value::historic(self.cycle_score(back, ply)))
    }

    /// Bên đuổi dai trong vòng lặp từ `back` đến nút này. Hỏi luật tốn nhiều hơn cả một nút, mà cùng một
    /// vòng thì gặp lại rất nhiều lần, nên nhớ theo các thế trong vòng.
    fn chaser(&mut self, back: usize) -> Option<Color> {
        let keys = self.frames[back + 1..].iter();
        let cycle = keys.fold(0, |all, frame| mix(all ^ frame.key));
        if let Some(&known) = self.chasers.get(&cycle) {
            return known;
        }
        if self.chasers.len() >= MAX_VERDICTS {
            self.chasers.clear();
        }
        let found = self.pos.loop_offender(self.terms.ruleset);
        self.chasers.insert(cycle, found);
        self.clock_due = true;
        found
    }

    fn verdict(&mut self, path: u64) -> Option<Outcome> {
        if let Some(&known) = self.verdicts.get(&path) {
            return known;
        }
        if self.verdicts.len() >= MAX_VERDICTS {
            self.verdicts.clear();
        }
        let end = self.pos.outcome_under(self.terms);
        self.verdicts.insert(path, end);
        self.clock_due = true;
        end
    }

    /// Số lượt không bắt quân sớm nhất mà luật có thể xử hòa.
    fn quiet_limit(&self) -> u32 {
        match self.terms.ruleset {
            Ruleset::CasualV1 => 120,
            Ruleset::Wxf2018 | Ruleset::Cxa2020 => 100,
        }
    }

    fn ended(&self, end: Outcome, ply: usize) -> i32 {
        let us = self.pos.turn();
        if end.winner == Winner::Draw {
            self.drawn(ply)
        } else if end.winner == winner(us) {
            MATE - ply as i32
        } else {
            ply as i32 - MATE
        }
    }

    /// Điểm của ván hòa, nhìn từ bên đang đến lượt ở nút cách gốc `ply` lượt. Bên ở gốc có thể
    /// chê hòa để đi tìm thắng.
    fn drawn(&self, ply: usize) -> i32 {
        let dislike = self.options.tune.dislike_draw;
        if ply.is_multiple_of(2) {
            -dislike
        } else {
            dislike
        }
    }

    /// Điểm khi hai bên cứ đi mãi vòng lặp từ `back` đến nút này.
    fn cycle_score(&mut self, back: usize, ply: usize) -> i32 {
        if self.terms.ruleset == Ruleset::CasualV1 {
            return self.drawn(ply);
        }
        // Thế có cùng lượt với nút này cách nhau số chẵn. `check` ở đó nghĩa là đối
        // phương vừa chiếu.
        let now = self.frames.len() - 1;
        let checked = |last: usize| (back + 1..=last).rev().step_by(2);
        let they = checked(now).all(|i| self.frames[i].check == Some(true));
        let we = checked(now - 1).all(|i| self.frames[i].check == Some(true));
        match (they, we) {
            (true, false) => PERPETUAL,
            (false, true) => -PERPETUAL,
            _ if self.options.tune.chase == 0 => self.drawn(ply),
            _ => match self.chaser(back) {
                Some(color) if color == self.pos.turn() => -PERPETUAL,
                Some(_) => PERPETUAL,
                None => self.drawn(ply),
            },
        }
    }

    fn table_key(&self, depth: i32) -> u64 {
        let frame = self.top();
        let quiet = self.pos.quiet_plies();
        // Gần giới hạn hòa thì số lượt không bắt quân đổi kết quả tìm.
        let near = quiet + depth.max(0) as u32 + 16 >= self.quiet_limit();
        let quiet = if near { mix(u64::from(quiet) + 1) } else { 0 };
        frame.key ^ frame.repeated ^ quiet
    }

    fn node(&mut self, depth: i32, alpha: i32, beta: i32, ply: usize, cut: bool) -> Value {
        let check = match self.enter(ply) {
            Entered::Leaf(value) => return value,
            Entered::Inside { check } => check,
        };
        if let Some(wins) = self.wins
            && ply > 0
            && let Some(&moves) = wins.get(&self.pos.key())
        {
            return Value::board(MATE - (ply + 2 * moves as usize - 1) as i32);
        }
        let until = self.options.tune.check_depth;
        let extend = check && self.options.check_extension && (until == 0 || depth < until);
        let depth = depth + i32::from(extend) + i32::from(extend && self.cornered(ply));
        if depth > 0 {
            return self.inside(depth, alpha, beta, ply, check, cut);
        }
        if self.options.quiescence {
            return self.captures(alpha, beta, ply, 0, check);
        }
        Value::board(if self.pos.has_legal_move() {
            self.static_score(None)
        } else {
            ply as i32 - MATE
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn inside(
        &mut self,
        mut depth: i32,
        mut alpha: i32,
        beta: i32,
        ply: usize,
        check: bool,
        cut: bool,
    ) -> Value {
        let options = self.options;
        let tune = options.tune;
        let first_alpha = alpha;
        let narrow = beta - alpha == 1;
        let without = self.without[ply];
        let whole = without.is_none();
        if tune.known > 0
            && ply > 0
            && whole
            && let Some(moves) = Known::bundled().moves(self.pos.key())
        {
            // Cây lời giải đã xét mọi nước đáp, nên không cần tìm nữa.
            return Value::board(MATE - (ply + 2 * moves as usize - 1) as i32);
        }
        let key = self.table_key(depth);
        let known = options.table.then(|| self.table.get(key)).flatten();
        if let Some(known) = known
            && ply > 0
            && whole
            && (narrow
                || !options.pvs
                || tune.back_cut > 0 && i32::from(known.depth) >= depth + tune.back_cut)
            && (i32::from(known.depth) == depth
                || i32::from(known.depth) > depth && !options.same_depth_only)
            && let Some(score) = usable(&known, alpha, beta, ply)
            && (tune.table_side == 0 || depth > 4 || cut == (score >= beta))
        {
            if tune.praise_known > 0
                && score >= beta
                && let Some(mv) = known.mv()
                && self.pos.board()[usize::from(mv.to())] == 0
                && self.pos.board()[usize::from(mv.from())] * self.pos.turn().sign() > 0
            {
                self.nudge(mv, self.praise(depth) * tune.praise_known / 1024);
            }
            return Value::board(score);
        }
        let main = !narrow || known.is_some_and(|known| known.main);
        self.main[ply] = main;
        self.cuts[ply + 2] = 0;
        self.doubled[ply + 1] = self.doubled[ply];

        let selective = options.null_move || options.deep_reductions || options.skip_quiets;
        // Điểm cao tới mức bị cắt ngay bên dưới, hay thấp hẳn, thì khỏi cần chính xác.
        let window = (narrow && ply > 0).then(|| {
            let high = if depth <= tune.margin_depth {
                beta + tune.margin * depth
            } else {
                INFINITY
            };
            (alpha - tune.razor.max(200), high)
        });
        let plain = (selective && !check).then(|| self.static_score(window));
        let quiet_score = plain.map(|score| self.fix(score));
        self.statics[ply] = quiet_score;
        let unsure = match (quiet_score, plain) {
            (Some(fixed), Some(plain)) if tune.late_unsure > 0 => (fixed - plain).abs(),
            _ => 0,
        };
        // Nước yên tĩnh vừa đi làm thế của đối phương khá lên hay kém đi so với lượt trước.
        if tune.praise_gain > 0
            && ply >= 1
            && whole
            && self.top().captured == 0
            && let (Some(now), Some(before)) = (quiet_score, self.statics[ply - 1])
        {
            self.credit_last((-(now + before) * tune.praise_gain / 16).clamp(-1_500, 1_500));
        }
        let improving = quiet_score.is_some_and(|now| {
            ply >= 2 && self.statics[ply - 2].is_some_and(|before| now > before)
        });
        let guess = quiet_score.map(|score| match known {
            Some(known) if tune.table_score > 0 => closer(&known, score, ply),
            _ => score,
        });

        // Vừa bị tìm nông đi mà nước trước của đối phương lại không làm họ khá lên, hoặc ngược lại.
        let shorter = mem::take(&mut self.reduced[ply]);
        if ply > 0
            && whole
            && let (Some(now), Some(before)) = (quiet_score, self.statics[ply - 1])
        {
            if tune.back_deep > 0 && shorter >= tune.back_deep && now + before <= 0 {
                depth += 1;
            } else if tune.back_less > 0
                && shorter >= 1
                && depth >= 2
                && now + before > tune.back_less
            {
                depth -= 1;
            }
        }
        // Bảng đã có cận dưới vượt xa cửa sổ, chỉ nông hơn vài lượt.
        if tune.near_sure > 0
            && narrow
            && whole
            && ply > 0
            && beta.abs() < MATE_BOUND
            && let Some(known) = known
            && matches!(known.bound, Bound::Lower | Bound::Exact)
            && i32::from(known.depth) >= depth - 4
        {
            let score = from_table(known.score, ply);
            if score >= beta + tune.near_sure && score.abs() < MATE_BOUND {
                return Value::board(beta + tune.near_sure);
            }
        }

        if options.futility
            && narrow
            && whole
            && !check
            && beta.abs() < MATE_BOUND
            && !(tune.near_main_keep > 0 && main)
        {
            let (deepest, step) = if tune.margin > 0 {
                (tune.margin_depth, tune.margin)
            } else if options.skip_quiets {
                (6, 80)
            } else {
                (3, 110)
            };
            let less = if improving { tune.margin_better } else { 0 };
            // Bảng nói nước hay ở đây là nước yên tĩnh thì điểm tĩnh cao chưa chắc đã giữ được.
            let calm = tune.margin_hint == 0
                || depth <= 4
                || known
                    .and_then(|known| known.mv())
                    .is_none_or(|mv| self.pos.board()[usize::from(mv.to())] != 0);
            if depth <= deepest && calm {
                let score = guess.unwrap_or_else(|| self.static_score(None));
                if score - step * depth + less >= beta
                    && score >= beta
                    && self.pos.has_legal_move()
                    && !(self.watching() && self.mated_if_idle(ply, cut))
                {
                    return Value::board(nearer(score, beta, tune.margin_soft));
                }
            }
        }

        if tune.razor > 0
            && narrow
            && whole
            && depth <= 4
            && alpha.abs() < MATE_BOUND
            && guess.is_some_and(|score| score + tune.razor * depth <= alpha)
        {
            let value = self.captures(alpha, beta, ply, 0, false);
            if self.stopped || value.score <= alpha {
                return value;
            }
        }

        // Cờ tàn ít quân hay có thế mà bên phải đi lại thiệt, nên phải còn quân mạnh.
        let us = usize::from(self.pos.turn() == Color::Black);
        if options.null_move
            && narrow
            && whole
            && depth
                >= if tune.pass_depth > 0 {
                    tune.pass_depth
                } else {
                    3
                }
            && ply > 0
            && beta.abs() < MATE_BOUND
            && self.top().moved.0 != 0
            && self.top().heavy[us] >= 2
            && guess.is_some_and(|score| score >= beta)
            && self.pos.has_legal_move()
        {
            let over = guess.map_or(0, |score| score - beta);
            let less = if tune.pass_base > 0 {
                tune.pass_base
                    + depth / tune.pass_slope.max(1)
                    + (over / tune.pass_score.max(1)).min(3)
            } else {
                3 + depth / 4 + (over / 200).min(3)
            };
            self.pass();
            let value = self.child(depth - less, beta - 1, beta, ply, !cut);
            self.unmake();
            if self.stopped {
                return Value::board(0);
            }
            // Thắng thấy được sau khi nhường lượt chưa phải thắng thật.
            if value.score >= beta {
                return Value {
                    score: beta,
                    ..value
                };
            }
        }

        let hint = known.and_then(|e| e.mv());
        if tune.no_hint > 0 && depth >= tune.no_hint && ply > 0 && whole && hint.is_none() {
            depth -= 1;
        }

        if tune.probe > 0
            && narrow
            && whole
            && depth >= 5
            && beta.abs() < MATE_BOUND
            && let Some(guess) = guess
        {
            let high = beta + tune.probe;
            let hopeless = known.is_some_and(|known| {
                i32::from(known.depth) >= depth - 3
                    && known.bound != Bound::Order
                    && from_table(known.score, ply) < high
            });
            if !hopeless && let Some(value) = self.probe(depth, high, guess, hint, ply, cut) {
                return value;
            }
        }

        // Nước trong bảng hơn hẳn mọi nước khác thì đáng xem kỹ hơn.
        let mut extra = 0;
        if tune.single > 0
            && depth >= tune.single
            && ply > 0
            && whole
            && ply < 2 * self.depth as usize
            && hint.is_some()
            && let Some(known) = known
            && matches!(known.bound, Bound::Lower | Bound::Exact)
            && i32::from(known.depth) >= depth - 3
        {
            let score = from_table(known.score, ply);
            if score.abs() < MATE_BOUND {
                let target = score - tune.single_gap * depth / 16;
                self.without[ply] = hint;
                let value = self.inside((depth - 1) / 2, target - 1, target, ply, check, cut);
                self.without[ply] = None;
                self.pv[ply].clear();
                if self.stopped {
                    return Value::board(0);
                }
                if value.score < target {
                    extra = 1;
                    if tune.single_twice > 0
                        && narrow
                        && value.score < target - tune.single_twice
                        && self.doubled[ply] < 8
                    {
                        extra = 2;
                        self.doubled[ply + 1] = self.doubled[ply] + 1;
                        if tune.single_thrice > 0 && value.score < target - tune.single_thrice {
                            extra = 3;
                        }
                    }
                } else if tune.single_cut > 0
                    && narrow
                    && value.score >= beta
                    && value.score.abs() < MATE_BOUND
                {
                    // Bỏ nước hay nhất đi mà vẫn vượt cửa sổ thì nhiều nước cùng vượt.
                    return value;
                } else if narrow && target >= beta {
                    return Value {
                        score: target,
                        ..value
                    };
                } else if score >= beta || tune.single_less_cut > 0 && cut {
                    extra = -tune.single_less;
                }
            }
        }

        // Nước hơn hẳn đã được kéo dài riêng; các nước còn lại cũng được nhìn sâu thêm.
        if extra > 0 {
            depth += tune.single_node;
            extra -= tune.single_node;
        }

        let only = self.only.filter(|_| ply == 0);
        // Nước trong bảng thường gây cắt ngay, nên thử nó trước khi sinh các nước còn lại.
        let first = hint.filter(|&mv| {
            tune.hint_first > 0 && ply > 0 && whole && options.ordering && self.pos.is_legal(mv)
        });
        if let Some(first) = first {
            self.moves[ply].clear();
            self.moves[ply].push((4_000_000, first));
        } else {
            self.pos.legal_moves_given(check, &mut self.scratch);
            if self.scratch.is_empty() {
                return Value::board(ply as i32 - MATE);
            }
            if let Some(only) = only {
                self.scratch.retain(|&mv| mv == only);
            }
            self.moves[ply].clear();
            let later = tune.quiet_late > 0 && options.ordering;
            self.rank_more(ply, hint, !options.ordering, later);
        }
        let mut moves = mem::take(&mut self.moves[ply]);

        let mut best = -INFINITY;
        let mut best_move = None;
        let mut historic = false;
        self.tried[ply].clear();
        let enough = if tune.quiet_count > 0 {
            (3 + tune.quiet_count * depth * depth / 16) as usize / if improving { 1 } else { 2 } + 1
        } else {
            (4 + depth * depth) as usize / if improving { 1 } else { 2 } + 3
        };
        let shallow = if tune.quiet_depth > 0 {
            tune.quiet_depth
        } else {
            6
        };
        let hint_takes = hint.is_some_and(|mv| self.pos.board()[usize::from(mv.to())] != 0);
        let mut next_index = 0;
        let mut sorted = false;
        loop {
            let index = next_index;
            next_index += 1;
            if index == 1 && first.is_some() {
                self.pos.legal_moves_given(check, &mut self.scratch);
                self.scratch.retain(|&mv| Some(mv) != first);
                self.moves[ply] = moves;
                self.rank_more(ply, None, false, tune.quiet_late > 0);
                moves = mem::take(&mut self.moves[ply]);
            }
            if index >= moves.len() {
                break;
            }
            // Hai nước đầu thường đã đủ để cắt. Qua đó thì gần như phải thử hết, nên sắp một lần cho xong.
            if options.ordering && !sorted {
                if index > 2 && moves[index].0 != LATER {
                    moves[index..].sort_by_key(|&(rank, _)| Reverse(rank));
                    sorted = true;
                } else {
                    pull_best(&mut moves[index..]);
                }
            }
            if moves[index].0 == LATER {
                // Điểm tĩnh kém cửa sổ quá xa thì ở độ sâu này nước yên tĩnh nào không chiếu cũng sẽ bị bỏ,
                // nên khỏi xếp hạng chúng.
                if options.skip_quiets
                    && tune.killer > 0
                    && tune.quiet_slope > 0
                    && tune.prune_reduced + tune.press_keep == 0
                    && narrow
                    && !check
                    && index > 0
                    && best > -MATE_BOUND
                    && depth <= shallow
                    && guess.is_some_and(|score| {
                        score + tune.quiet_base + tune.quiet_slope * depth <= alpha
                    })
                {
                    let mut at = 0;
                    moves.retain(|&(rank, mv)| {
                        at += 1;
                        at <= index || rank != LATER || self.pos.might_check(mv)
                    });
                    if tune.honest > 0
                        && let Some(score) = guess
                    {
                        let most = score + tune.quiet_base + tune.quiet_slope * depth;
                        best = best.max(most.min(alpha));
                    }
                    if index >= moves.len() {
                        break;
                    }
                }
                self.rank_quiets(ply, &mut moves[index..]);
                pull_best(&mut moves[index..]);
                sorted = false;
            }
            let (rank, mv) = moves[index];
            if Some(mv) == without {
                continue;
            }
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            let quiet = self.pos.board()[to] == 0;
            let may_skip = (narrow || tune.prune_main > 0 && ply > 0)
                && !check
                && index > 0
                && best > -MATE_BOUND;
            // Độ sâu mà nước này sẽ thật sự được tìm, khi cắt theo độ sâu đã giảm.
            let left = if tune.prune_reduced > 0 && quiet && may_skip {
                let logs = log2(depth as usize) * log2(index + 1) / 1024;
                let less = tune.late_base
                    + logs * tune.late_slope / 1024
                    + if improving { 0 } else { tune.late_worse }
                    - if main { tune.near_main } else { 0 }
                    - rank.clamp(-50_000, 50_000) * 1024 / tune.prune_history.max(1_000);
                (depth - 1 - less / 1024).clamp(0, depth)
            } else {
                depth
            };
            let presses = (tune.press_deep > 0 || tune.press_keep > 0)
                && quiet
                && index > 0
                && threat(self.pos.board(), from, to) >= PRESSES;
            // Nước bị bỏ hay lắm cũng chỉ tới đây, nên không được nói thế này kém hơn chừng ấy.
            let mut most = -INFINITY;
            let hopeless = options.skip_quiets
                && quiet
                && !(tune.press_keep > 0 && presses)
                && may_skip
                && left <= shallow
                && rank < 1_000_000
                && {
                    let gap = if tune.quiet_slope > 0 {
                        tune.quiet_base + tune.quiet_slope * left
                    } else {
                        120 + 100 * depth
                    };
                    let far = guess.is_some_and(|score| score + gap <= alpha);
                    let bad = tune.quiet_bad > 0 && rank < -tune.quiet_bad * depth;
                    let late = index >= enough && !(tune.prune_reduced > 0 && depth > shallow);
                    if let Some(score) = guess {
                        if far {
                            most = score + gap;
                        } else if (bad || late) && tune.honest > 1 {
                            most = score;
                        }
                    }
                    far || bad || late
                };
            // Bắt quân này xong vẫn kém xa cửa sổ.
            let hopeless = hopeless
                || tune.take_gap > 0
                    && !quiet
                    && may_skip
                    && depth <= 7
                    && rank < 3_000_000
                    && guess.is_some_and(|score| {
                        let target = self.pos.board()[to];
                        score + cell_score(target, to).abs() + tune.take_gap * (depth + 1) <= alpha
                    });
            // Nước mất quân thì ở độ sâu thấp không đáng thử.
            let loses = !hopeless
                && may_skip
                && depth <= 8
                && if quiet {
                    tune.swap_quiet > 0
                        && !wins(self.pos.board(), from, to, -tune.swap_quiet * left * left)
                } else {
                    tune.swap_take > 0
                        && rank < 0
                        && !wins(self.pos.board(), from, to, -tune.swap_take * depth)
                };
            // Nước có chiếu thì không bỏ. Đã bỏ nước thì điểm thấp nhất có thể nói là cửa sổ.
            if (loses || hopeless) && !self.pos.might_check(mv) {
                if tune.honest > 0 {
                    best = best.max(most.min(alpha));
                }
                continue;
            }
            self.make(mv);
            if (loses || hopeless) && !self.check() {
                self.unmake();
                if tune.honest > 0 {
                    best = best.max(most.min(alpha));
                }
                continue;
            }
            let next = depth - 1 + if Some(mv) == hint { extra } else { 0 };
            let next = next.max(0);
            let mut value;
            if index == 0 || !options.pvs || best == -INFINITY {
                // Chưa có gì cho thấy nước đầu tiên ở nút chờ bị cắt là hay thì cũng chỉ nhìn nông hơn.
                let doubtful = tune.first_less > 0
                    && narrow
                    && cut
                    && !check
                    && Some(mv) != hint
                    && depth >= tune.first_less;
                let next = (next - i32::from(doubtful)).max(0);
                value = self.child(next, alpha, beta, ply, narrow && !cut);
            } else {
                let less = if tune.late_slope > 0 {
                    // Lùi một bước thường bị xếp cuối, nhưng ở trung cuộc hay là nước đúng.
                    let (from, to) = (mv.from() / 9, mv.to() / 9);
                    let red = self.pos.turn() == Color::Black;
                    let back = tune.retreat > 0 && quiet && (to > from) == red && to != from;
                    let calm = if back { tune.retreat } else { 0 }
                        + if presses { tune.press_deep } else { 0 };
                    // Điểm tĩnh ở đây hay sai thì đừng vội tin mà tìm nông.
                    let calm = calm + unsure * tune.late_unsure / 64
                        - guess.map_or(0, |score| (alpha - score).clamp(-100, 100) * tune.late_far);
                    // Kéo dài mãi thì nhánh không bao giờ hết.
                    let more = if ply < 2 * self.depth as usize {
                        tune.late_more
                    } else {
                        0
                    };
                    self.lateness(
                        ply, depth, index, rank, quiet, improving, narrow, cut, hint_takes, calm,
                    )
                    .clamp(-more, (next - 1).max(0))
                } else {
                    let late = options.reductions
                        && quiet
                        && !check
                        && depth >= 3
                        && index >= 4
                        && self.killers[ply].iter().all(|&k| k != Some(mv))
                        && !self.check();
                    if late && options.deep_reductions {
                        let less = reduction(depth, index) + i32::from(!improving)
                            - i32::from(!narrow)
                            - (rank / 14_000).clamp(-1, 2);
                        less.clamp(0, next - 1)
                    } else if late {
                        1 + i32::from(index >= 14 && depth >= 5)
                    } else {
                        0
                    }
                };
                self.reduced[ply + 1] = less;
                value = self.child(next - less, alpha, alpha + 1, ply, less > 0 || !cut);
                self.reduced[ply + 1] = 0;
                if less > 0 && value.score > alpha {
                    let deeper = tune.deeper > 0 && value.score > best + tune.deeper;
                    let less = !deeper && value.score < best + tune.shallower;
                    let next = next + i32::from(deeper) - i32::from(less && next > 1);
                    value = self.child(next, alpha, alpha + 1, ply, !cut);
                    if tune.praise_late > 0 && quiet && !self.stopped {
                        let bonus = self.praise(depth) * tune.praise_late / 1024;
                        self.credit_last(if value.score > alpha { bonus } else { -bonus });
                    }
                }
                if value.score > alpha && value.score < beta {
                    value = self.child(next, alpha, beta, ply, false);
                }
            }
            self.unmake();
            if self.stopped {
                break;
            }
            historic |= value.historic;
            if value.score > best {
                best = value.score;
                best_move = Some(mv);
                if best > alpha {
                    alpha = best;
                    self.extend_pv(ply, mv);
                    if ply == 0 {
                        self.partial = Some((best, self.pv[0].clone()));
                    }
                    // Đã có nước hay thì các nước sau chỉ cần xem nông hơn.
                    if best < beta && (3..14).contains(&depth) && best.abs() < MATE_BOUND {
                        depth -= tune.raise_less.min(depth - 1);
                    }
                }
                if best >= beta {
                    // Cận dưới chỉ dựa vào nước này.
                    historic = value.historic;
                    self.cuts[ply] += 1;
                    if quiet {
                        self.remember_quiet(mv, depth, ply);
                    }
                    if !self.taken.is_empty() {
                        self.remember_takes(mv, depth, &moves[..index]);
                    }
                    break;
                }
            }
            if quiet {
                self.tried[ply].push(mv);
            }
        }
        self.moves[ply] = moves;
        if self.stopped {
            return Value::board(0);
        }
        if tune.soften > 0 && narrow && best > beta && best < MATE_BOUND && beta > -MATE_BOUND {
            best = (best * depth + beta) / (depth + 1);
        }
        if !whole {
            return Value {
                score: best,
                historic,
            };
        }
        // Không nước nào gỡ được, nên nước yên tĩnh đối phương vừa đi là nước hay.
        if tune.blame > 0 && best <= first_alpha && best_move.is_some() && self.top().captured == 0
        {
            self.credit_last(self.praise(depth) * tune.blame / 1024);
        }
        if let Some(score) = quiet_score
            && !self.fixes.is_empty()
            && !historic
            && best.abs() < MATE_BOUND
            && (tune.fix_low > 0 && best <= first_alpha
                || best_move.is_none_or(|mv| self.pos.board()[usize::from(mv.to())] == 0))
            && !(best >= beta && best <= score)
            && !(best <= first_alpha && best >= score)
        {
            self.learn_fix((best - score) * depth * tune.fix_rate);
        }
        // Điểm của riêng một nước không phải điểm của thế gốc.
        if options.table && only.is_none() {
            let bound = if historic && !self.trusts(best) {
                Bound::Order
            } else if best >= beta {
                Bound::Lower
            } else if best > first_alpha {
                Bound::Exact
            } else {
                Bound::Upper
            };
            let depth = depth.min(255) as u8;
            // Khi mọi nước đều kém cửa sổ thì điểm chỉ là cận trên, nên "nước tốt nhất" là ngẫu nhiên.
            let known_best = best_move.filter(|_| tune.hint_low == 0 || best > first_alpha);
            // Đối phương vừa rời nhánh chính mà không nước nào ở đây gỡ được thì chỗ này cũng đáng nhớ.
            let main = main || best <= first_alpha && depth > 3 && ply > 0 && self.main[ply - 1];
            let main = main && tune.near_main + tune.near_main_keep > 0;
            self.table
                .put_near(key, depth, bound, to_table(best, ply), known_best, main);
        }
        Value {
            score: best,
            historic,
        }
    }

    /// Số lượt tìm nông đi cho một nước xếp sau. Nước đã được đi, để biết nó có chiếu không.
    #[allow(clippy::too_many_arguments)]
    fn lateness(
        &mut self,
        ply: usize,
        depth: i32,
        index: usize,
        rank: i32,
        quiet: bool,
        improving: bool,
        narrow: bool,
        cut: bool,
        hint_takes: bool,
        calm: i32,
    ) -> i32 {
        let tune = self.options.tune;
        let early = if tune.late_first > 0 { (2, 1) } else { (3, 2) };
        if depth < early.0 || index < early.1 || !quiet && tune.late_captures == 0 {
            return 0;
        }
        let logs = log2(depth as usize) * log2(index) / 1024;
        let mut less = tune.late_base + logs * tune.late_slope / 1024 - calm;
        if !improving {
            less += tune.late_worse;
        }
        if !narrow {
            less -= tune.late_main;
        }
        if cut {
            less += tune.late_cut;
        }
        if hint_takes {
            less += tune.late_take;
        }
        // Đối phương gỡ được hầu hết các nước ở đây, nên nước sau cũng khó khá hơn.
        if self.cuts[ply + 1] > 2 {
            less += tune.late_hopeless;
        }
        if self.main[ply] {
            less -= tune.near_main;
        }
        if !quiet {
            less = less * tune.late_captures / 1024;
        } else if rank >= 900_000 {
            less -= 1024;
        } else {
            less -= rank.clamp(-50_000, 50_000) * 1024 / tune.late_history.max(1_000);
        }
        if self.check() {
            less -= 1024;
        }
        if narrow && !cut && less > 0 {
            less += less * tune.late_all / (1024 * (depth + 1));
        }
        less / 1024
    }

    /// Nước bắt quân nào đó vượt xa cửa sổ ngay cả khi tìm nông thì nút này gần như chắc bị cắt.
    fn probe(
        &mut self,
        depth: i32,
        high: i32,
        guess: i32,
        hint: Option<Move>,
        ply: usize,
        cut: bool,
    ) -> Option<Value> {
        self.pos.captures_given(false, &mut self.scratch);
        self.rank(ply, hint, false);
        let mut moves = mem::take(&mut self.moves[ply]);
        let mut found = None;
        for index in 0..moves.len() {
            pull_best(&mut moves[index..]);
            let (rank, mv) = moves[index];
            if rank < 0 {
                break;
            }
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            if !wins(self.pos.board(), from, to, high - guess) {
                continue;
            }
            self.make(mv);
            let value = match self.enter(ply + 1) {
                Entered::Leaf(value) => value,
                Entered::Inside { check } => self.captures(-high, 1 - high, ply + 1, 0, check),
            };
            let mut value = Value {
                score: -value.score,
                ..value
            };
            if value.score >= high && !self.stopped {
                value = self.child(depth - 4, high - 1, high, ply, !cut);
            }
            self.unmake();
            if self.stopped {
                found = Some(Value::board(0));
                break;
            }
            if value.score >= high {
                found = Some(value);
                break;
            }
        }
        self.moves[ply] = moves;
        found
    }

    /// Điểm tĩnh `score` của thế hiện tại sau khi bù phần thường sai ở các thế tương tự.
    fn fix(&self, score: i32) -> i32 {
        if self.fixes.is_empty() {
            return score;
        }
        let tune = self.options.tune;
        let [soldiers, red, black, follow, guards, pair, far] =
            self.fix_slots().map(|slot| i32::from(self.fixes[slot]));
        let fix = soldiers * tune.fix_soldiers
            + (red + black) * tune.fix_sides
            + follow * tune.fix_follow
            + guards * tune.fix_guards
            + pair * tune.fix_pair
            + far * tune.fix_pair_far;
        (score + fix / (1 << 17)).clamp(1 - MATE_BOUND, MATE_BOUND - 1)
    }

    fn fix_slots(&self) -> [usize; 7] {
        let turn = usize::from(self.pos.turn() == Color::Black);
        let frame = self.top();
        let key = |part: u64| part as usize % FIXES;
        let last = |back: usize| {
            let at = self.frames.len().checked_sub(back + 1);
            let (moved, _, to) = at.map_or((0, 0, 0), |at| self.frames[at].moved);
            slot(moved, usize::from(to))
        };
        let pair = |back: usize| key(mix((last(0) * SLOTS + last(back) + 1) as u64));
        let [soldiers, red, black] = frame.parts.map(key);
        let parts = [
            soldiers,
            red,
            black,
            last(0),
            key(frame.guards),
            pair(1),
            pair(3),
        ];
        std::array::from_fn(|i| (i * 2 + turn) * FIXES + parts[i])
    }

    fn learn_fix(&mut self, bonus: i32) {
        let bonus = bonus.clamp(-FIX_MOST / 4, FIX_MOST / 4);
        for slot in self.fix_slots() {
            pull(&mut self.fixes[slot], bonus, FIX_MOST);
        }
    }

    /// Thưởng nước vừa đi trong các bảng lịch sử, như khi nó gây cắt ở nút trước.
    fn credit_last(&mut self, bonus: i32) {
        let frame = self.frames.len() - 1;
        let (moved, _, to) = self.frames[frame].moved;
        if moved == 0 {
            return;
        }
        let to = usize::from(to);
        let score = &mut self.history[(moved + 7) as usize][to];
        *score += bonus - *score * bonus.abs() / 16_384;
        if !self.origin.is_empty() {
            let from = usize::from(self.frames[frame].moved.1);
            pull(&mut self.origin[path(moved, from, to)], bonus, 16_384);
        }
        if !self.soil.is_empty() {
            let at = soil(&self.frames[frame - 1]) + slot(moved, to);
            pull(&mut self.soil[at], bonus, 16_384);
        }
        for (back, share) in BACKS.into_iter().zip(self.options.tune.follow()) {
            let Some(before) = frame.checked_sub(back).filter(|_| share > 0) else {
                continue;
            };
            let (piece, _, at) = self.frames[before].moved;
            if piece != 0 {
                let at = slot(piece, usize::from(at)) * SLOTS + slot(moved, to);
                pull(&mut self.follow[at], bonus, 16_384);
            }
        }
    }

    fn praise(&self, depth: i32) -> i32 {
        let tune = self.options.tune;
        if tune.praise > 0 {
            (tune.praise * depth - tune.praise_less).clamp(0, tune.praise_most)
        } else {
            (depth * depth * 16).min(1_600)
        }
    }

    /// `best` vừa gây cắt. Thưởng nó nếu là nước bắt quân, phạt các nước bắt quân đã thử trước.
    fn remember_takes(&mut self, best: Move, depth: i32, tried: &[(i32, Move)]) {
        let bonus = self.praise(depth);
        let tried = tried.iter().map(|&(_, mv)| (mv, -bonus));
        for (mv, bonus) in tried.chain([(best, bonus)]) {
            let board = self.pos.board();
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            if board[to] != 0 {
                let at = slot(board[from], to) * 8 + usize::from(board[to].unsigned_abs());
                pull(&mut self.taken[at], bonus, 16_384);
            }
        }
    }

    fn child(&mut self, depth: i32, alpha: i32, beta: i32, ply: usize, cut: bool) -> Value {
        let value = self.node(depth, -beta, -alpha, ply + 1, cut);
        Value {
            score: -value.score,
            ..value
        }
    }

    /// Quiescence: đi tiếp các nước bắt quân, còn khi bị chiếu thì thử mọi nước đỡ.
    fn captures(
        &mut self,
        mut alpha: i32,
        beta: i32,
        ply: usize,
        run: usize,
        check: bool,
    ) -> Value {
        let tune = self.options.tune;
        let first_alpha = alpha;
        let key = (tune.table_deep > 0).then(|| self.table_key(0));
        let known = key.and_then(|key| self.table.get(key));
        if let Some(known) = known
            && beta - alpha == 1
            && let Some(score) = usable(&known, alpha, beta, ply)
        {
            return Value::board(score);
        }
        let mut best = -INFINITY;
        if check {
            self.pos.legal_moves_given(true, &mut self.scratch);
            if self.scratch.is_empty() {
                return Value::board(ply as i32 - MATE);
            }
        } else {
            if !self.pos.has_legal_move() {
                return Value::board(ply as i32 - MATE);
            }
            let score = self.static_score(Some((alpha, beta)));
            best = self.fix(score);
            if let Some(known) = known
                && tune.table_score > 0
            {
                best = closer(&known, best, ply);
            }
            if best >= beta || run >= MAX_CAPTURES {
                return Value::board(nearer(best, beta, tune.stand_soft));
            }
            alpha = alpha.max(best);
            self.pos.captures_given(false, &mut self.scratch);
        }
        let stand = best;
        let skip_losing = self.options.losing_captures && !check;
        let hint = known.and_then(|e| e.mv());
        self.rank(ply, hint, !self.options.ordering);
        let mut moves = mem::take(&mut self.moves[ply]);
        if tune.checks > 0 && run == 0 && !check {
            self.add_checks(&mut moves);
        }
        let mut historic = false;
        let mut best_move = None;
        let margin = if tune.take_margin > 0 {
            tune.take_margin
        } else {
            150
        };
        for index in 0..moves.len() {
            if self.options.ordering {
                pull_best(&mut moves[index..]);
            }
            let (rank, mv) = moves[index];
            if skip_losing && rank < 0 {
                break;
            }
            // Đang bị chiếu mà đã có nước đỡ thì thêm vài nước yên tĩnh là đủ.
            if check
                && tune.evade > 0
                && index >= tune.evade as usize
                && best > -MATE_BOUND
                && rank < 2_000_000
            {
                break;
            }
            if self.options.futility
                && !check
                && alpha.abs() < MATE_BOUND
                && self.pos.board()[usize::from(mv.to())] != 0
            {
                let to = usize::from(mv.to());
                let gain = cell_score(self.pos.board()[to], to).abs();
                if stand + gain + margin <= alpha {
                    best = best.max(stand + gain + margin);
                    continue;
                }
            }
            self.make(mv);
            let value = match self.enter(ply + 1) {
                Entered::Leaf(value) => value,
                Entered::Inside { check } => self.captures(-beta, -alpha, ply + 1, run + 1, check),
            };
            self.unmake();
            if self.stopped {
                break;
            }
            let score = -value.score;
            historic |= value.historic;
            if score > best {
                best = score;
                if best > alpha {
                    alpha = best;
                    best_move = Some(mv);
                    self.extend_pv(ply, mv);
                }
                if best >= beta {
                    historic = value.historic;
                    break;
                }
            }
        }
        self.moves[ply] = moves;
        if let Some(key) = key
            && !self.stopped
        {
            let bound = if historic && !self.trusts(best) {
                Bound::Order
            } else if best >= beta {
                Bound::Lower
            } else if best > first_alpha {
                Bound::Exact
            } else {
                Bound::Upper
            };
            self.table
                .put(key, 0, bound, to_table(best, ply), best_move);
        }
        Value {
            score: best,
            historic,
        }
    }

    /// Điểm có dính thế lặp mà vẫn đáng ghi vào bảng.
    fn trusts(&self, score: i32) -> bool {
        self.options.tune.trust > 0 && score != 0 && score.abs() < PERPETUAL - MAX_PLY as i32
    }

    /// Thêm vào sau các nước bắt quân những nước yên tĩnh có chiếu và không mất quân.
    fn add_checks(&mut self, moves: &mut Vec<(i32, Move)>) {
        self.pos.legal_moves_given(false, &mut self.scratch);
        for i in 0..self.scratch.len() {
            let mv = self.scratch[i];
            let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
            if self.pos.board()[to] != 0 {
                continue;
            }
            self.pos.make(mv);
            let check = self.pos.checked_by_last();
            self.pos.unmake();
            if check && wins(self.pos.board(), from, to, 0) {
                moves.push((500_000 + i as i32, mv));
            }
        }
    }

    /// Biến chính của `ply` là `mv` nối với biến chính của lượt sau.
    fn extend_pv(&mut self, ply: usize, mv: Move) {
        let (head, tail) = self.pv.split_at_mut(ply + 1);
        let line = &mut head[ply];
        line.clear();
        line.push(mv);
        line.extend_from_slice(&tail[0]);
    }

    fn remember_quiet(&mut self, mv: Move, depth: i32, ply: usize) {
        let killers = &mut self.killers[ply];
        if killers[0] != Some(mv) {
            *killers = [Some(mv), killers[0]];
        }
        if self.options.better_history {
            let (moved, _, to) = self.top().moved;
            if moved != 0 {
                self.answers[(moved + 7) as usize][usize::from(to)] = Some(mv);
            }
            let bonus = self.praise(depth);
            self.nudge(mv, bonus);
            let tried = mem::take(&mut self.tried[ply]);
            tried.iter().for_each(|&other| self.nudge(other, -bonus));
            self.tried[ply] = tried;
            return;
        }
        let cell = self.pos.board()[usize::from(mv.from())];
        let score = &mut self.history[(cell + 7) as usize][usize::from(mv.to())];
        *score += depth * depth;
        if *score > 500_000 {
            for score in self.history.iter_mut().flatten() {
                *score /= 2;
            }
        }
    }

    /// Các nước vừa đi theo [`BACKS`], dạng chỗ trong `follow`. Không có khi là nhường lượt hoặc thế gốc.
    fn befores(&self) -> [Option<usize>; BACKS.len()] {
        let shares = self.options.tune.follow();
        std::array::from_fn(|i| {
            let back = BACKS[i];
            if shares[i] == 0 {
                return None;
            }
            let (moved, _, to) = self.frames.get(self.frames.len().checked_sub(back)?)?.moved;
            (moved != 0).then(|| slot(moved, usize::from(to)))
        })
    }

    /// Kéo điểm của nước về phía `bonus`, luôn nằm trong ±16.384.
    fn nudge(&mut self, mv: Move, bonus: i32) {
        let cell = self.pos.board()[usize::from(mv.from())];
        let score = &mut self.history[(cell + 7) as usize][usize::from(mv.to())];
        *score += bonus - *score * bonus.abs() / 16_384;
        let now = slot(cell, usize::from(mv.to()));
        if !self.origin.is_empty() {
            let at = path(cell, usize::from(mv.from()), usize::from(mv.to()));
            pull(&mut self.origin[at], bonus, 16_384);
        }
        if !self.danger.is_empty() {
            let held = self.held();
            let at = risky(held, cell, usize::from(mv.from()), usize::from(mv.to()));
            pull(&mut self.danger[at], bonus, 16_384);
        }
        if !self.soil.is_empty() {
            let at = soil(self.top()) + now;
            pull(&mut self.soil[at], bonus, 16_384);
        }
        for before in self.befores().into_iter().flatten() {
            let score = &mut self.follow[before * SLOTS + now];
            let old = i32::from(*score);
            *score = (old + bonus - old * bonus.abs() / 16_384) as i16;
        }
    }

    /// Chuyển các nước trong `scratch` vào bộ đệm của `ply`, kèm điểm để sắp thứ tự.
    fn rank(&mut self, ply: usize, first: Option<Move>, plain: bool) {
        self.moves[ply].clear();
        self.rank_more(ply, first, plain, false);
    }

    /// Như [`Run::rank`], thêm vào sau các nước đang có. `later` là để nước yên tĩnh lại cho
    /// [`Run::rank_quiets`].
    fn rank_more(&mut self, ply: usize, first: Option<Move>, plain: bool, later: bool) {
        let mut ranked = mem::take(&mut self.moves[ply]);
        let board = self.pos.board();
        let quiet = |mv: &Move| board[usize::from(mv.to())] == 0;
        // Tìm bắt quân thì không có nước yên tĩnh nào để xếp.
        if !plain && !later && self.scratch.iter().any(quiet) {
            self.find_hanging();
        }
        let board = self.pos.board();
        let killers = self.killers[ply];
        let (moved, _, to) = self.frames[self.frames.len() - 1].moved;
        let answer = self.answers[(moved + 7) as usize][usize::from(to)];
        let losing = self.options.losing_captures;
        let follow = if self.options.better_history {
            self.befores()
        } else {
            [None; BACKS.len()]
        };
        let tune = self.options.tune;
        let taken = (!self.taken.is_empty()).then_some(&self.taken);
        // Bảng `follow` lớn, mỗi nước đọc vài chỗ rải rác, nên nạp trước cả loạt.
        if !plain && !later {
            for before in follow.iter().flatten() {
                for mv in &self.scratch {
                    let piece = board[usize::from(mv.from())];
                    if board[usize::from(mv.to())] == 0 {
                        prefetch(&self.follow[before * SLOTS + slot(piece, mv.to().into())]);
                    }
                }
            }
        }
        ranked.extend(self.scratch.iter().map(|&mv| {
            let piece = board[usize::from(mv.from())];
            let target = board[usize::from(mv.to())];
            let rank = if plain {
                0
            } else if Some(mv) == first {
                4_000_000
            } else if target != 0 {
                // Quân bị bắt càng quý, quân bắt càng rẻ thì càng thử trước.
                let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
                let rank = value(target) * 16 - value(piece);
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                let lost = || value(piece) - value(target);
                let rank = rank
                    + taken.map_or(0, |table| {
                        i32::from(table[slot(piece, to) * 8 + usize::from(target.unsigned_abs())])
                            * tune.taken
                            / 1024
                    });
                let bad = || {
                    if tune.swaps > 0 {
                        !wins(board, from, to, -50)
                    } else {
                        defended(board, from, to)
                    }
                };
                if losing && lost() > 50 && bad() {
                    rank - 1_000_000
                } else {
                    2_000_000 + rank
                }
            } else if later {
                LATER
            } else {
                self.quiet_rank(mv, piece, killers, answer, &follow)
            };
            (rank, mv)
        }));
        self.moves[ply] = ranked;
    }

    /// Xếp hạng các nước yên tĩnh đã để lại ở [`Run::rank_more`].
    fn rank_quiets(&mut self, ply: usize, moves: &mut [(i32, Move)]) {
        self.find_hanging();
        let killers = self.killers[ply];
        let (moved, _, to) = self.top().moved;
        let answer = self.answers[(moved + 7) as usize][usize::from(to)];
        let follow = if self.options.better_history {
            self.befores()
        } else {
            [None; BACKS.len()]
        };
        for (rank, mv) in moves.iter_mut().filter(|(rank, _)| *rank == LATER) {
            let piece = self.pos.board()[usize::from(mv.from())];
            *rank = self.quiet_rank(*mv, piece, killers, answer, &follow);
        }
    }

    /// Mọi ô đối phương đang bắt được ở thế này.
    fn held(&mut self) -> u128 {
        let by = self.watch(self.pos.turn().opposite());
        by.iter().fold(0, |all, one| all | one)
    }

    /// Mọi ô bên `color` đang bắt được ở thế này, nhớ lại nếu vừa tính.
    fn watch(&mut self, color: Color) -> Reach {
        let key = self.pos.key();
        let slot = &mut self.watched[color as usize];
        if slot.0 != key {
            let own = self.pos.cells_of(color);
            let all = own | self.pos.cells_of(color.opposite());
            *slot = (
                key,
                reach::<false>(self.pos.board(), own, all, color.sign()),
            );
        }
        slot.1
    }

    /// Tìm quân mạnh của bên đến lượt đang bị dọa ăn có lời.
    fn find_hanging(&mut self) {
        self.hanging.clear();
        let tune = self.options.tune;
        if tune.flee + tune.enter + tune.press + tune.danger == 0 {
            return;
        }
        let by = self.watch(self.pos.turn().opposite());
        let (board, us) = (self.pos.board(), self.pos.turn().sign());
        let theirs = self.pos.cells_of(self.pos.turn().opposite());
        let all = theirs | self.pos.cells_of(self.pos.turn());
        self.reach = by.iter().fold(0, |all, one| all | one);
        // Ô mà quân rẻ hơn hẳn của họ đang ngó tới, theo loại quân của mình.
        let (soldier, guard) = (by[0], by[0] | by[1]);
        let most = guard | by[2];
        self.cheaper = [0, 0, soldier, soldier, guard, most, guard, 0];
        if tune.press > 0 {
            self.aims = aims(board, theirs, all, self.reach, us);
        }
        if tune.flee == 0 || tune.glance > 0 {
            return;
        }
        for (sq, &cell) in board.iter().enumerate() {
            if cell * us > 0
                && is_heavy(cell.abs())
                && self.reach >> sq & 1 == 1
                && let Some(from) = cheapest(board, sq, -us)
                && wins(board, from, sq, 50)
            {
                let value = |cell: i8| VALUE[usize::from(cell.unsigned_abs())];
                let back = if defended(board, from, sq) {
                    value(board[from])
                } else {
                    0
                };
                self.hanging.push((sq as u8, (value(cell) - back).max(0)));
            }
        }
    }

    fn quiet_rank(
        &self,
        mv: Move,
        piece: i8,
        killers: [Option<Move>; 2],
        answer: Option<Move>,
        follow: &[Option<usize>; BACKS.len()],
    ) -> i32 {
        let mut near = 0;
        if self.options.tune.killer > 0 {
            let known = [killers[0], killers[1], answer];
            let most = self.options.tune.killer;
            near = known.iter().filter(|&&k| k == Some(mv)).count() as i32 * most;
        } else if killers[0] == Some(mv) {
            return 1_000_001;
        } else if killers[1] == Some(mv) {
            return 1_000_000;
        } else if answer == Some(mv) {
            return 999_999;
        }
        let to = usize::from(mv.to());
        let mut score = near + self.history[(piece + 7) as usize][to];
        let tune = self.options.tune;
        if tune.danger > 0 {
            let at = risky(self.reach, piece, usize::from(mv.from()), to);
            score += i32::from(self.danger[at]) * tune.danger / 1024;
        }
        if tune.origin > 0 {
            let part = i32::from(self.origin[path(piece, usize::from(mv.from()), to)]);
            score += part * tune.origin / 1024;
        }
        if tune.soil > 0 {
            let part = i32::from(self.soil[soil(self.top()) + slot(piece, to)]);
            score += part * tune.soil / 1024;
        }
        if tune.glance > 0 {
            let kind = usize::from(piece.unsigned_abs());
            let cheaper = self.cheaper[kind];
            if cheaper >> mv.from() & 1 == 1 {
                score += tune.flee * VALUE[kind] / 2;
            }
            if cheaper >> to & 1 == 1 {
                score -= tune.enter;
            }
        } else if let Some((_, loss)) = self.hanging.iter().find(|(sq, _)| *sq == mv.from()) {
            score += loss * tune.flee;
        }
        if tune.press > 0 {
            let [much, little] = self.aims[usize::from(piece.unsigned_abs())];
            if much >> to & 1 == 1 {
                score += 400 * tune.press;
            } else if little >> to & 1 == 1 {
                score += 100 * tune.press;
            }
        }
        if tune.enter > 0
            && tune.glance == 0
            && piece.abs() != 1
            && self.reach >> to & 1 == 1
            && !wins(self.pos.board(), usize::from(mv.from()), to, -50)
        {
            score -= tune.enter;
        } else if tune.give > 0 && self.pos.might_check(mv) {
            score += tune.give;
        }
        for (before, share) in follow.iter().zip(tune.follow()) {
            if let &Some(before) = before {
                let part = i32::from(self.follow[before * SLOTS + slot(piece, to)]);
                score += part * share / 1024;
            }
        }
        score
    }
}

/// Nước yên tĩnh được nhớ theo từng nước đi trước nó chừng này lượt. Xem [`Tune::follow`].
const BACKS: [usize; 5] = [1, 2, 3, 4, 6];

/// Hạng tạm của nước yên tĩnh chưa xếp hạng: sau các nước bắt quân có lời, trước mọi nước khác.
/// Nhiều nút bị cắt trước khi tới chúng, nên chỉ xếp khi thật sự cần.
const LATER: i32 = 1_500_000;
/// Dọa được chừng này trở lên mới coi là nước dọa bắt.
const PRESSES: i32 = 150;
/// Số chỗ của mỗi phần trong `fixes`.
const FIXES: usize = 1 << 14;
/// Số nhóm chỗ đứng Tốt trong `soil`.
const SOILS: usize = 1 << 10;
/// Chỗ trong `origin` của nước đi từ `from` tới `to` bằng quân `piece`.
fn path(piece: i8, from: usize, to: usize) -> usize {
    (usize::from(piece < 0) * 90 + from) * 90 + to
}

/// Chỗ trong `danger`, khi đối phương đang ngó tới các ô `held`.
fn risky(held: u128, piece: i8, from: usize, to: usize) -> usize {
    let part = (held >> from & 1) * 2 + (held >> to & 1);
    part as usize * (2 * 90 * 90) + path(piece, from, to)
}

/// Kéo `score` đã vượt `beta` về gần `beta`, giữ lại `share` phần 1024 của khoảng vượt. 0 là giữ cả.
fn nearer(score: i32, beta: i32, share: i32) -> i32 {
    if share == 0 || score <= beta || score >= MATE_BOUND || beta <= -MATE_BOUND {
        return score;
    }
    beta + (score - beta) * share / 1024
}

/// Đầu phần của `soil` ứng với chỗ đứng Tốt ở thế này.
fn soil(frame: &Frame) -> usize {
    frame.parts[0] as usize % SOILS * SLOTS
}
/// Giá trị lớn nhất trong `fixes`.
const FIX_MOST: i32 = 16_384;
/// Số cặp mã quân và ô.
const SLOTS: usize = 15 * 90;
fn slot(cell: i8, to: usize) -> usize {
    (cell + 7) as usize * 90 + to
}

fn is_heavy(cell: i8) -> bool {
    use dt_rules::Piece::{Cannon, Chariot, Horse};
    [Horse, Chariot, Cannon]
        .iter()
        .any(|&piece| piece as i8 == cell)
}

/// Số lượt tìm nông đi cho nước thứ `index`.
fn reduction(depth: i32, index: usize) -> i32 {
    static TABLE: LazyLock<Vec<[u8; 64]>> = LazyLock::new(|| {
        let row = |d: usize| std::array::from_fn(|i| cell(d, i));
        fn cell(depth: usize, index: usize) -> u8 {
            // Chỉ cộng nhân số nguyên trên log2 nhân 16, để mọi máy ra cùng số.
            let log = |x: usize| (x.max(1).pow(4) as u64).pow(2).ilog2() as usize * 2;
            ((log(depth) * log(index) / 90 + 8) / 16) as u8
        }
        (0..64).map(row).collect()
    });
    i32::from(TABLE[depth.clamp(0, 63) as usize][index.min(63)])
}

/// Log cơ số 2, phần 1024. Chỉ dùng số nguyên để mọi máy ra cùng số.
fn log2(x: usize) -> i32 {
    static TABLE: LazyLock<[i32; 128]> = LazyLock::new(|| {
        std::array::from_fn(|x| {
            let mut value = (x.max(1) as u64) << 32;
            let whole = value.ilog2() - 32;
            value >>= whole;
            let mut log = whole as i32;
            for _ in 0..10 {
                value = ((u128::from(value) * u128::from(value)) >> 32) as u64;
                log *= 2;
                if value >= 2 << 32 {
                    value >>= 1;
                    log += 1;
                }
            }
            log
        })
    });
    TABLE[x.min(127)]
}

/// Báo CPU nạp sẵn chỗ nhớ sắp đọc. Chỉ là gợi ý, không đổi kết quả.
#[allow(unsafe_code)]
fn prefetch<T>(spot: &T) {
    #[cfg(target_arch = "x86_64")]
    {
        use std::arch::x86_64::{_MM_HINT_T0, _mm_prefetch};
        // SAFETY: lệnh này không đọc ghi gì, và `spot` là một tham chiếu còn sống.
        unsafe { _mm_prefetch::<_MM_HINT_T0>((&raw const *spot).cast()) };
    }
    #[cfg(not(target_arch = "x86_64"))]
    let _ = spot;
}

/// Đưa nước có điểm cao nhất lên đầu, giữ thứ tự ổn định khi bằng điểm.
fn pull_best(moves: &mut [(i32, Move)]) {
    let mut best = 0;
    for i in 1..moves.len() {
        if moves[i].0 > moves[best].0 {
            best = i;
        }
    }
    moves[..=best].rotate_right(1);
}

fn winner(color: Color) -> Winner {
    match color {
        Color::Red => Winner::Red,
        Color::Black => Winner::Black,
    }
}

/// Điểm trong bảng khi nó đủ để kết luận ngay với cửa sổ này.
fn usable(known: &Entry, alpha: i32, beta: i32, ply: usize) -> Option<i32> {
    let score = from_table(known.score, ply);
    let usable = match known.bound {
        Bound::Order => false,
        Bound::Exact => true,
        Bound::Lower => score >= beta,
        Bound::Upper => score <= alpha,
    };
    usable.then_some(score)
}

/// Điểm trong bảng thay cho điểm tĩnh `score`, khi nó cho biết thêm điều gì.
fn closer(known: &Entry, score: i32, ply: usize) -> i32 {
    let found = from_table(known.score, ply);
    let better = match known.bound {
        Bound::Order => false,
        Bound::Exact => true,
        Bound::Lower => found > score,
        Bound::Upper => found < score,
    };
    if better && found.abs() < MATE_BOUND {
        found
    } else {
        score
    }
}

/// Kéo `value` về phía `bonus`, luôn nằm trong `most`.
fn pull(value: &mut i16, bonus: i32, most: i32) {
    let old = i32::from(*value);
    *value = (old + bonus - old * bonus.abs() / most) as i16;
}

/// Trong bảng, khoảng cách tới hết ván tính từ chính nút đó thay vì từ gốc.
fn to_table(score: i32, ply: usize) -> i16 {
    let ply = ply as i32;
    let score = match score {
        s if s >= MATE_BOUND => s + ply,
        s if s <= -MATE_BOUND => s - ply,
        s => s,
    };
    score as i16
}

fn from_table(score: i16, ply: usize) -> i32 {
    let ply = ply as i32;
    match i32::from(score) {
        s if s >= MATE_BOUND => s - ply,
        s if s <= -MATE_BOUND => s + ply,
        s => s,
    }
}
