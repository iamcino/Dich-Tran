//! Negamax alpha-beta tìm sâu dần. Mọi điểm bên trong nhìn từ bên đến lượt.

use std::{
    collections::HashMap,
    mem,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use dt_protocol::Score;
use dt_rules::{Color, Move, Outcome, Position, Ruleset, Terms, Winner};

use crate::{
    eval::{VALUE, can_attack, cell_score},
    net::{Net, Sums},
    table::{Bound, Table},
};

/// Điểm khi ván đã thắng ngay tại nút. Thắng sau `n` lượt có điểm `MATE - n`.
pub const MATE: i32 = 30_000;
/// Số lượt xa nhất tính từ gốc.
pub const MAX_PLY: usize = 96;
const MATE_BOUND: i32 = MATE - 1_000;
const INFINITY: i32 = MATE + 1;
/// Điểm của bên không phải đổi nước khi đối phương chiếu dai trong luật thi đấu.
/// Dưới ngưỡng chiếu hết, vì bên kia còn được đổi nước.
const PERPETUAL: i32 = 15_000;
/// Số lượt bắt quân liên tiếp tối đa sau độ sâu chính. Nước đỡ chiếu không bị giới hạn này.
const MAX_CAPTURES: usize = 12;
/// Xem đồng hồ sau mỗi chừng này nút.
const CLOCK_PERIOD: u64 = 64;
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
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            depth: MAX_PLY as u32 / 2,
            nodes: u64::MAX,
            time: None,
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
        }
    }
}

impl Options {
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
    captured: i8,
    /// Nước dẫn tới thế này: mã quân đi, ô đi, ô đến.
    moved: (i8, u8, u8),
    /// Bên đến lượt đang bị chiếu. Chỉ có nghĩa từ gốc tìm trở đi.
    check: bool,
    /// Số lần thế này đã xuất hiện, kể cả lần này.
    seen: u32,
    /// Chỗ thế này xuất hiện gần nhất trước đó.
    before: Option<usize>,
    /// Tóm tắt các thế đã lặp từ lần bắt quân gần nhất.
    repeated: u64,
    /// Tóm tắt cả đường đi.
    path: u64,
}

enum Entered {
    Leaf(Value),
    Inside { check: bool },
}

pub struct Searcher {
    table: Table,
    net: Option<Arc<Net>>,
}

impl Searcher {
    /// `table_bytes` là trần RAM của bảng chuyển vị.
    pub fn new(table_bytes: usize) -> Self {
        Self {
            table: Table::new(table_bytes),
            net: None,
        }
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
    pub fn search_move(
        &mut self,
        pos: &Position,
        terms: Terms,
        only: Move,
        limits: Limits,
        cancel: &CancelToken,
        on_depth: impl FnMut(&Report),
    ) -> Finish {
        debug_assert!(pos.is_legal(only));
        let options = Options::default();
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
        self.table.start_search();
        let mut run = Run::new(
            &mut self.table,
            self.net.as_deref(),
            pos,
            terms,
            limits,
            options,
            cancel,
            started,
        );
        run.only = only;
        let report = run.deepen(&mut on_depth);
        if cancel.is_cancelled() {
            return Finish::Cancelled;
        }
        match report {
            Some(report) => Finish::Best {
                mv: report.pv[0],
                report,
            },
            None => match (run.fallback(), only) {
                (Finish::Best { report, .. }, Some(mv)) => Finish::Best { mv, report },
                (finish, _) => finish,
            },
        }
    }
}

struct Run<'a> {
    table: &'a mut Table,
    net: Option<&'a Net>,
    /// Lớp ẩn của các thế đầu trong `frames`, tính tới đâu dùng tới đó. Chỗ sau `known` là cũ.
    sums: Vec<Sums>,
    known: usize,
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
    /// Kết luận của luật thi đấu theo đường đi, vì phân xử vòng lặp rất chậm.
    verdicts: HashMap<u64, Option<Outcome>>,
}

fn mix(x: u64) -> u64 {
    let x = (x ^ (x >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
    let x = (x ^ (x >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
    x ^ (x >> 32)
}

impl<'a> Run<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        table: &'a mut Table,
        net: Option<&'a Net>,
        pos: &Position,
        terms: Terms,
        limits: Limits,
        options: Options,
        cancel: &'a CancelToken,
        started: Instant,
    ) -> Self {
        let played: Vec<Move> = pos.moves().collect();
        let mut start = pos.clone();
        while start.unmake().is_some() {}
        let cells = || start.board().iter().enumerate();
        let first = Frame {
            key: start.key(),
            red: cells().map(|(sq, &cell)| cell_score(cell, sq)).sum(),
            attackers: cells().filter(|&(_, &cell)| can_attack(cell)).count() as u8,
            captured: 0,
            moved: (0, 0, 0),
            check: false,
            seen: 1,
            before: None,
            repeated: 0,
            path: mix(start.key()),
        };
        let sums: Vec<_> = net
            .map(|net| Sums::new(net, start.board()))
            .into_iter()
            .collect();
        let mut run = Self {
            table,
            net,
            known: sums.len(),
            sums,
            pos: start,
            terms,
            limits,
            options,
            only: None,
            cancel,
            started,
            nodes: 0,
            stopped: false,
            clock_due: false,
            frames: vec![first],
            root: played.len(),
            pv: vec![Vec::new(); MAX_PLY + 2],
            moves: vec![Vec::new(); MAX_PLY + 2],
            scratch: Vec::new(),
            killers: vec![[None; 2]; MAX_PLY + 2],
            history: vec![[0; 90]; 15],
            verdicts: HashMap::new(),
        };
        for mv in played {
            run.make(mv);
        }
        run
    }

    fn deepen(&mut self, on_depth: &mut impl FnMut(&Report)) -> Option<Report> {
        let only_move = self.pos.legal_moves().len() == 1;
        let mut done: Option<Report> = None;
        for depth in 1..=self.limits.depth.min(MAX_PLY as u32) {
            let value = self.node(depth as i32, -INFINITY, INFINITY, 0);
            if self.stopped {
                break;
            }
            let report = Report {
                value: value.score,
                pv: self.pv[0].clone(),
                depth,
                nodes: self.nodes,
                elapsed: self.started.elapsed(),
            };
            on_depth(&report);
            done = Some(report);
            if only_move || mate_distance(value.score).is_some_and(|plies| plies <= depth) {
                break;
            }
            // Vòng sau thường tốn hơn tổng các vòng trước, bắt đầu cũng không kịp xong.
            let late = |limit: Duration| self.started.elapsed() > limit / 2;
            if self.nodes > self.limits.nodes / 2 || self.limits.time.is_some_and(late) {
                break;
            }
        }
        // Số nút và thời gian gồm cả vòng bỏ dở.
        if let Some(report) = &mut done {
            report.nodes = self.nodes;
            report.elapsed = self.started.elapsed();
        }
        done
    }

    /// Nước hợp lệ khi chưa xong vòng đầu: nước tốt nhất trong số đã thử, còn nếu chưa
    /// thử xong nước nào thì bắt quân có lời trước và tránh nước thua ngay.
    fn fallback(&mut self) -> Finish {
        let value = self.static_score();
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
                nodes: self.nodes,
                elapsed: self.started.elapsed(),
            },
        }
    }

    fn top(&self) -> &Frame {
        self.frames.last().expect("luôn có thế gốc của ván")
    }

    fn static_score(&mut self) -> i32 {
        let turn = self.pos.turn();
        let plain = self.top().red * i32::from(turn.sign());
        match self.net {
            Some(net) => {
                let score = plain + net.correction(self.current_sums(net), turn);
                debug_assert_eq!(score, net.evaluate(&self.pos));
                score
            }
            None => plain,
        }
    }

    /// Lớp ẩn của thế hiện tại. Nhiều nút không cần điểm tĩnh, nên chỉ tính khi được hỏi.
    fn current_sums(&mut self, net: &Net) -> &Sums {
        let now = self.frames.len();
        while self.known < now {
            let frame = &self.frames[self.known];
            let (moved, from, to) = frame.moved;
            if self.sums.len() == self.known {
                let last = self.sums[self.known - 1].clone();
                self.sums.push(last);
            } else {
                let (done, rest) = self.sums.split_at_mut(self.known);
                rest[0].clone_from(&done[self.known - 1]);
            }
            let sums = &mut self.sums[self.known];
            let (from, to) = (usize::from(from), usize::from(to));
            sums.play(net, moved, from, to, frame.captured);
            self.known += 1;
        }
        &self.sums[now - 1]
    }

    fn make(&mut self, mv: Move) {
        let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
        let (moved, captured) = (self.pos.board()[from], self.pos.board()[to]);
        self.pos.make(mv);
        let last = *self.top();
        let key = self.pos.key();
        // Cùng lượt thì cách nhau số lượt chẵn, và phải đi ít nhất bốn lượt mới quay lại.
        let now = self.frames.len();
        let oldest = now - self.pos.quiet_plies() as usize;
        let before = (oldest..(now + 1).saturating_sub(4))
            .rev()
            .filter(|i| (now - i).is_multiple_of(2))
            .find(|&i| self.frames[i].key == key);
        let seen = 1 + before.map_or(0, |i| self.frames[i].seen);
        let mut repeated = if captured == 0 { last.repeated } else { 0 };
        if seen > 1 {
            repeated ^= mix(key.wrapping_add(u64::from(seen)));
        }
        self.frames.push(Frame {
            key,
            red: last.red + cell_score(moved, to)
                - cell_score(moved, from)
                - cell_score(captured, to),
            attackers: last.attackers - u8::from(can_attack(captured)),
            captured,
            moved: (moved, mv.from(), mv.to()),
            check: false,
            seen,
            before,
            repeated,
            path: mix(last.path ^ key),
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
        self.stopped = self.nodes >= self.limits.nodes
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
        let check = self.pos.in_check();
        self.frames.last_mut().expect("có thế gốc").check = check;
        if ply > 0
            && let Some(value) = self.adjudicate(ply)
        {
            return Entered::Leaf(value);
        }
        if ply >= MAX_PLY {
            return Entered::Leaf(Value::board(self.static_score()));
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
        Some(Value::historic(self.cycle_score(back)))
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
            0
        } else if end.winner == winner(us) {
            MATE - ply as i32
        } else {
            ply as i32 - MATE
        }
    }

    /// Điểm khi hai bên cứ đi mãi vòng lặp từ `back` đến nút này.
    fn cycle_score(&self, back: usize) -> i32 {
        if self.terms.ruleset == Ruleset::CasualV1 {
            return 0;
        }
        // Thế có cùng lượt với nút này cách nhau số chẵn. `check` ở đó nghĩa là đối
        // phương vừa chiếu.
        let now = self.frames.len() - 1;
        let checked = |last: usize| (back + 1..=last).rev().step_by(2);
        let they = checked(now).all(|i| self.frames[i].check);
        let we = checked(now - 1).all(|i| self.frames[i].check);
        match (they, we) {
            (true, false) => PERPETUAL,
            (false, true) => -PERPETUAL,
            _ => 0,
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

    fn node(&mut self, depth: i32, alpha: i32, beta: i32, ply: usize) -> Value {
        let check = match self.enter(ply) {
            Entered::Leaf(value) => return value,
            Entered::Inside { check } => check,
        };
        let extend = check && self.options.check_extension;
        let depth = depth + i32::from(extend);
        if depth > 0 {
            return self.inside(depth, alpha, beta, ply, check);
        }
        if self.options.quiescence {
            return self.captures(alpha, beta, ply, 0, check);
        }
        Value::board(if self.pos.has_legal_move() {
            self.static_score()
        } else {
            ply as i32 - MATE
        })
    }

    fn inside(&mut self, depth: i32, mut alpha: i32, beta: i32, ply: usize, check: bool) -> Value {
        let options = self.options;
        let first_alpha = alpha;
        let narrow = beta - alpha == 1;
        let key = self.table_key(depth);
        let known = options.table.then(|| self.table.get(key)).flatten();
        if let Some(known) = known
            && ply > 0
            && (narrow || !options.pvs)
            && (i32::from(known.depth) == depth
                || i32::from(known.depth) > depth && !options.same_depth_only)
        {
            let score = from_table(known.score, ply);
            let usable = match known.bound {
                Bound::Order => false,
                Bound::Exact => true,
                Bound::Lower => score >= beta,
                Bound::Upper => score <= alpha,
            };
            if usable {
                return Value::board(score);
            }
        }

        if options.futility && narrow && !check && depth <= 3 && beta.abs() < MATE_BOUND {
            let score = self.static_score();
            if score - 110 * depth >= beta && self.pos.has_legal_move() {
                return Value::board(score);
            }
        }

        self.pos.legal_moves_into(&mut self.scratch);
        if self.scratch.is_empty() {
            return Value::board(ply as i32 - MATE);
        }
        let only = self.only.filter(|_| ply == 0);
        if let Some(only) = only {
            self.scratch.retain(|&mv| mv == only);
        }
        self.rank(ply, known.and_then(|e| e.mv()), !options.ordering);
        let mut moves = mem::take(&mut self.moves[ply]);

        let mut best = -INFINITY;
        let mut best_move = None;
        let mut historic = false;
        for index in 0..moves.len() {
            if options.ordering {
                pull_best(&mut moves[index..]);
            }
            let mv = moves[index].1;
            self.make(mv);
            let quiet = self.top().captured == 0;
            let next = depth - 1;
            let mut value;
            if index == 0 || !options.pvs {
                value = self.child(next, alpha, beta, ply);
            } else {
                let late = options.reductions
                    && quiet
                    && !check
                    && depth >= 3
                    && index >= 4
                    && self.killers[ply].iter().all(|&k| k != Some(mv))
                    && !self.pos.in_check();
                let less = if late {
                    1 + i32::from(index >= 14 && depth >= 5)
                } else {
                    0
                };
                value = self.child(next - less, alpha, alpha + 1, ply);
                if less > 0 && value.score > alpha {
                    value = self.child(next, alpha, alpha + 1, ply);
                }
                if value.score > alpha && value.score < beta {
                    value = self.child(next, alpha, beta, ply);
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
                }
                if best >= beta {
                    // Cận dưới chỉ dựa vào nước này.
                    historic = value.historic;
                    if quiet {
                        self.remember_quiet(mv, depth, ply);
                    }
                    break;
                }
            }
        }
        self.moves[ply] = moves;
        if self.stopped {
            return Value::board(0);
        }
        // Điểm của riêng một nước không phải điểm của thế gốc.
        if options.table && only.is_none() {
            let bound = if historic {
                Bound::Order
            } else if best >= beta {
                Bound::Lower
            } else if best > first_alpha {
                Bound::Exact
            } else {
                Bound::Upper
            };
            let depth = depth.min(255) as u8;
            self.table
                .put(key, depth, bound, to_table(best, ply), best_move);
        }
        Value {
            score: best,
            historic,
        }
    }

    fn child(&mut self, depth: i32, alpha: i32, beta: i32, ply: usize) -> Value {
        let value = self.node(depth, -beta, -alpha, ply + 1);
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
        let mut best = -INFINITY;
        if check {
            self.pos.legal_moves_into(&mut self.scratch);
            if self.scratch.is_empty() {
                return Value::board(ply as i32 - MATE);
            }
        } else {
            if !self.pos.has_legal_move() {
                return Value::board(ply as i32 - MATE);
            }
            best = self.static_score();
            if best >= beta || run >= MAX_CAPTURES {
                return Value::board(best);
            }
            alpha = alpha.max(best);
            self.pos.captures_into(&mut self.scratch);
        }
        let stand = best;
        self.rank(ply, None, !self.options.ordering);
        let mut moves = mem::take(&mut self.moves[ply]);
        let mut historic = false;
        for index in 0..moves.len() {
            if self.options.ordering {
                pull_best(&mut moves[index..]);
            }
            let mv = moves[index].1;
            if self.options.futility && !check && alpha.abs() < MATE_BOUND {
                let to = usize::from(mv.to());
                let gain = cell_score(self.pos.board()[to], to).abs();
                if stand + gain + 150 <= alpha {
                    best = best.max(stand + gain + 150);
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
                    self.extend_pv(ply, mv);
                }
                if best >= beta {
                    historic = value.historic;
                    break;
                }
            }
        }
        self.moves[ply] = moves;
        Value {
            score: best,
            historic,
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
        let cell = self.pos.board()[usize::from(mv.from())];
        let score = &mut self.history[(cell + 7) as usize][usize::from(mv.to())];
        *score += depth * depth;
        if *score > 500_000 {
            for score in self.history.iter_mut().flatten() {
                *score /= 2;
            }
        }
    }

    /// Chuyển các nước trong `scratch` vào bộ đệm của `ply`, kèm điểm để sắp thứ tự.
    fn rank(&mut self, ply: usize, first: Option<Move>, plain: bool) {
        let mut ranked = mem::take(&mut self.moves[ply]);
        ranked.clear();
        let board = self.pos.board();
        let killers = self.killers[ply];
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
                2_000_000 + value(target) * 16 - value(piece)
            } else if killers[0] == Some(mv) {
                1_000_001
            } else if killers[1] == Some(mv) {
                1_000_000
            } else {
                self.history[(piece + 7) as usize][usize::from(mv.to())]
            };
            (rank, mv)
        }));
        self.moves[ply] = ranked;
    }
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
