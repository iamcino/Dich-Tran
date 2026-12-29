//! Gài bẫy: khi có vài nước gần ngang nhau, chọn nước mà câu trả lời trông tự nhiên lại thua.
//!
//! Một nước gài phải qua hai điều kiện, đều kiểm bằng chính cách tìm của engine:
//!
//! 1. **Không thiệt.** Đối phương trả lời đúng nhất thì mình vẫn không kém nước hay nhất quá
//!    `trap_margin`.
//! 2. **Bẫy thật.** Một người nghĩ nông sẽ trả lời bằng nước làm mình hơn thêm ít nhất `trap_gain`.
//!
//! Trong một ván, engine còn để ý đối phương hay đi giống người nhìn mấy lượt và mỗi nước mất chừng
//! bao nhiêu điểm. Gặp người hay mất điểm thì chịu gài liều hơn; gặp người đi chắc thì không. Những
//! điều này chỉ giữ trong bộ nhớ và hết ván là quên.
//!
//! "Người nghĩ nông" là engine gốc nhìn một tới sáu lượt. Càng nhiều độ sâu cùng mắc thì bẫy càng
//! đáng, vì cả người mới lẫn người khá đều dễ mắc.

use dt_rules::{Move, Position};

use crate::attack::wins;
use crate::search::{
    CancelToken, Finish, Limits, MATE_BOUND, Options, Report, Run, Searcher, continues,
};
use crate::weave::Mood;

/// Những độ sâu mà người nghĩ nông có thể nhìn tới.
pub(crate) const GLANCES: usize = 6;
/// Bẫy ăn được nhiều hơn chừng này cũng chỉ tính bằng chừng này.
const PRIZE: i32 = 500;
/// Vòng chính phải sâu hơn mức này thì mới biết chắc nước nào thua.
const LEAST: i32 = 8;
/// Dưới điểm này thì coi như đang thua.
pub(crate) const LOSING: i32 = -120;
/// Một nước của đối phương chỉ tính mất nhiều nhất chừng này.
const SLIP: i32 = 200;
/// Đối phương mất trung bình chừng này mỗi nước thì liều hết mức `trap_bold`.
const CARELESS: i32 = 40;

/// Những gì đã thấy về đối phương trong ván này.
pub(crate) struct Foe {
    naive: Searcher,
    /// Thế và điểm ở nước trước của mình.
    last: Option<(Position, i32)>,
    moves: i32,
    /// Số nước trùng với người nhìn từng độ sâu.
    alike: [i32; GLANCES],
    lost: i32,
    /// Nước vừa rồi của mình có phải là bẫy không, và trong ván đã gài mấy lần, dính mấy lần.
    baited: bool,
    baits: i32,
    bitten: i32,
    /// Phần mà các kỹ năng cùng đọc và ghi.
    pub(crate) mood: Mood,
}

impl Foe {
    pub(crate) fn new() -> Self {
        Self {
            naive: Searcher::new(1 << 18),
            last: None,
            moves: 0,
            alike: [0; GLANCES],
            lost: 0,
            baited: false,
            baits: 0,
            bitten: 0,
            mood: Mood::default(),
        }
    }

    /// Xem nước đối phương vừa đi. `value` là điểm của mình ở `pos`.
    /// Mắc bẫy là làm mình hơn thêm ít nhất `least`.
    pub(crate) fn watch(&mut self, pos: &Position, terms: dt_rules::Terms, value: i32, least: i32) {
        let baited = std::mem::take(&mut self.baited);
        let last = self.last.replace((pos.clone(), value));
        let Some((_, before)) = last.filter(|(last, _)| continues(pos, last)) else {
            (self.moves, self.alike, self.lost) = (0, [0; GLANCES], 0);
            (self.baits, self.bitten) = (0, 0);
            self.mood = Mood::default();
            return;
        };
        self.mood.watch(before, value, least);
        self.baits += i32::from(baited);
        self.bitten += i32::from(baited && value - before >= least);
        let mut back = pos.clone();
        let Some(played) = back.unmake() else { return };
        if value.abs() >= MATE_BOUND || before.abs() >= MATE_BOUND {
            return;
        }
        let glances = self.glances(&back, terms);
        for (alike, mv) in self.alike.iter_mut().zip(glances) {
            *alike += i32::from(mv == Some(played));
        }
        self.moves += 1;
        self.lost += (value - before).clamp(0, SLIP);
    }

    /// Nước mà người nhìn từng độ sâu sẽ đi ở `pos`.
    pub(crate) fn glances(
        &mut self,
        pos: &Position,
        terms: dt_rules::Terms,
    ) -> [Option<Move>; GLANCES] {
        std::array::from_fn(|index| {
            let limits = Limits {
                depth: index as u32 + 1,
                nodes: 20_000,
                ..Limits::default()
            };
            let cancel = CancelToken::default();
            match self
                .naive
                .search(pos, terms, limits, Options::FIRST, &cancel, |_| {})
            {
                Finish::Best { mv, .. } => Some(mv),
                _ => None,
            }
        })
    }

    /// Điểm của `pos` cho bên đến lượt, theo engine gốc: nhìn nông và chấm bằng tay, không dùng
    /// mạng. Vì khác hẳn cách tìm chính nên dùng để kiểm chéo nó.
    pub(crate) fn second_look(&mut self, pos: &Position, terms: dt_rules::Terms) -> Option<i32> {
        let limits = Limits {
            depth: 5,
            nodes: 10_000,
            ..Limits::default()
        };
        let cancel = CancelToken::default();
        match self
            .naive
            .search(pos, terms, limits, Options::FIRST, &cancel, |_| {})
        {
            Finish::Best { report, .. } => Some(report.value),
            _ => None,
        }
    }

    /// Phần 1024 số nước mà đối phương sẽ đi như người nhìn `index + 1` lượt.
    pub(crate) fn share(&self, index: usize) -> i32 {
        (self.alike[index] + 3) * 1024 / (self.moves + 18)
    }

    /// Phần 1024 số lần đối phương mắc khi mình gài. Chưa biết gì thì đoán là một phần ba.
    fn bite(&self) -> i32 {
        (self.bitten + 1) * 1024 / (self.baits + 3)
    }

    /// Đối phương càng hay mất điểm thì càng liều, từ 0 tới `most`.
    fn boldness(&self, most: i32) -> i32 {
        most * (self.lost / (self.moves + 6)).min(CARELESS) / CARELESS
    }
}

/// Trộn hai số thành một số trông như ngẫu nhiên.
pub(crate) fn scatter(a: u64, b: u64) -> u64 {
    let mut mixed = (a ^ b.rotate_left(32)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    mixed = (mixed ^ mixed >> 29).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    mixed ^ mixed >> 32
}

/// Bên đến lượt có ít nhất hai quân mạnh đã qua sông, hoặc Tướng bên kia đã mất Sĩ hay Tượng.
pub(crate) fn ripe(pos: &Position) -> bool {
    let (board, sign) = (pos.board(), pos.turn().sign());
    let (mut over, mut guards, mut strong) = (0, 0, 0);
    for (sq, &cell) in board.iter().enumerate() {
        match cell * sign {
            4..=6 => {
                strong += 1;
                over += usize::from((sq < 45) == (sign > 0));
            }
            -3..=-2 => guards += 1,
            _ => {}
        }
    }
    over >= 2 || strong >= 2 && guards < 4
}

impl Run<'_> {
    /// Thế đã chín thì tìm đòn kết liễu theo lối của bộ giải cờ thế, xét cả những nước thí mà cách tìm
    /// thường bỏ qua. Thấy chiếu hết thì đổi `report` sang nước đó. Trả về điều thấy được.
    pub(crate) fn strike(
        &mut self,
        striker: &mut Searcher,
        share: u32,
        report: &mut Report,
    ) -> Option<Report> {
        if share == 0 || report.value.abs() >= MATE_BOUND || !ripe(self.position()) {
            return None;
        }
        let (limits, cancel) = self.budget();
        let limits = Limits {
            nodes: limits.nodes / 100 * u64::from(share),
            time: limits.time.map(|time| time * share / 100),
            threads: 1,
            ..limits
        };
        let (pos, terms) = (self.position(), self.terms());
        match striker.search(pos, terms, limits, Options::daring(), cancel, |_| {}) {
            Finish::Best { report: found, .. } if found.value >= MATE_BOUND => {
                *report = found.clone();
                Some(found)
            }
            Finish::Best { report, .. } => Some(report),
            _ => None,
        }
    }

    /// Đổi nước trong `report` sang một nước gài, nếu có.
    pub(crate) fn set_trap(&mut self, foe: &mut Option<Box<Foe>>, report: &mut Report) {
        let tune = self.options().tune;
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        let foe = foe.get_or_insert_with(|| Box::new(Foe::new()));
        foe.watch(self.position(), self.terms(), value, tune.trap_gain);
        if value.abs() >= MATE_BOUND || depth < LEAST {
            return;
        }
        let mut margin = tune.trap_margin + foe.boldness(tune.trap_bold);
        if value < LOSING {
            // Đằng nào cũng đang thua thì càng thua càng liều.
            margin += (LOSING - value).min(tune.trap_desperate);
        } else {
            // Chưa thua thì liều gì cũng không được rơi xuống thế thua.
            margin = margin.min(value - LOSING);
        }
        let floor = value - margin;
        let mut chosen = (0, 0u32, best);
        let mut moves = self.position().legal_moves();
        moves.retain(|&mv| mv != best);
        moves.insert(0, best);
        for mv in moves {
            if self.out_of_time() {
                break;
            }
            // Loại nhanh các nước kém hẳn, rồi mới tốn công tìm bẫy.
            if mv != best && !self.reaches(&[mv], depth - 5, floor) {
                continue;
            }
            let mut next = self.position().clone();
            next.make(mv);
            if next.outcome_under(self.terms()).is_some() {
                continue;
            }
            let (mut hope, mut fooled) = (0, 0u32);
            let mut known: Vec<(Move, i32)> = Vec::new();
            for (index, reply) in foe.glances(&next, self.terms()).into_iter().enumerate() {
                let Some(reply) = reply else { continue };
                let gain = match known.iter().find(|(mv, _)| *mv == reply) {
                    Some(&(_, gain)) => gain,
                    None => {
                        let gain = self.gain(&[mv, reply], depth - 3, value, tune.trap_gain);
                        known.push((reply, gain));
                        gain
                    }
                };
                hope += gain * foe.share(index);
                fooled += u32::from(gain > 0);
            }
            // Lợi trung bình khi gặp người nghĩ nông phải hơn cái giá khi gặp người trả lời đúng.
            let total: i32 = (0..GLANCES).map(|index| foe.share(index)).sum();
            let mut worth = hope / total.max(1024);
            if tune.trap_price > 0 {
                worth = worth * foe.bite() / 1024;
                if worth <= chosen.0 {
                    continue;
                }
                let price = match mv == best {
                    true => Some(0),
                    false => self.price(mv, depth - 1, value, floor),
                };
                if let Some(price) = price.filter(|price| worth - price > chosen.0) {
                    chosen = (worth - price, fooled, mv);
                }
            } else {
                worth -= if mv == best { 0 } else { margin };
                if worth > chosen.0 && (mv == best || self.reaches(&[mv], depth - 1, floor)) {
                    chosen = (worth, fooled, mv);
                }
            }
        }
        report.trap = chosen.1;
        foe.baited = chosen.1 > 0;
        if chosen.2 != best {
            report.pv = vec![chosen.2];
            report.value = floor;
        } else if chosen.1 == 0 && tune.vary > 0 {
            self.change_pace(report);
        }
    }

    /// Không có bẫy thì đổi nhịp: có đoạn dồn dập, chọn nước chiếu, bắt hay dọa; có đoạn khoan thai,
    /// chọn nước yên tĩnh. Chỉ giữa các nước gần ngang nhau, và không theo quy luật nào nhìn ra được.
    fn change_pace(&mut self, report: &mut Report) {
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        let margin = self.options().tune.vary.min((value - LOSING).max(0));
        let luck = u64::from(self.options().tune.luck as u32);
        let mut moves = self.position().legal_moves();
        let pressing = {
            // Mỗi đoạn dài năm nước của mình. Đối phương đang có quân bị bỏ rơi thì luôn dồn.
            let stretch = self.position().ply() as u64 / 10;
            let board = *self.position().board();
            let loose = moves.iter().any(|mv| {
                let (from, to) = (usize::from(mv.from()), usize::from(mv.to()));
                board[to] != 0 && wins(&board, from, to, 200)
            });
            loose || scatter(luck, stretch).is_multiple_of(2)
        };
        if self.forcing(best) == pressing {
            return;
        }
        let ply = self.position().ply() as u64;
        moves.retain(|&mv| mv != best && self.forcing(mv) == pressing);
        moves.sort_by_key(|mv| scatter(luck ^ ply, u64::from(mv.from()) << 8 | u64::from(mv.to())));
        let floor = value - margin;
        let good = moves
            .into_iter()
            .filter(|&mv| self.reaches(&[mv], depth - 5, floor + 1));
        let good: Vec<Move> = good.take(3).collect();
        let found = good
            .into_iter()
            .find(|&mv| self.reaches(&[mv], depth - 1, floor));
        if let Some(mv) = found {
            report.pv = vec![mv];
            report.value = floor;
        }
    }

    /// Nước chiếu, nước bắt, hoặc nước dọa bắt lời ít nhất chừng một quân.
    pub(crate) fn forcing(&self, mv: Move) -> bool {
        let pos = self.position();
        if pos.board()[usize::from(mv.to())] != 0 {
            return true;
        }
        let mut next = pos.clone();
        next.make(mv);
        if next.in_check() {
            return true;
        }
        next.pass();
        let board = *next.board();
        next.legal_moves().iter().any(|threat| {
            let (from, to) = (usize::from(threat.from()), usize::from(threat.to()));
            threat.from() == mv.to() && board[to] != 0 && wins(&board, from, to, 200)
        })
    }

    /// Đối phương đáp như trong `line` thì mình hơn thêm bao nhiêu so với `value`. Dưới `least` thì
    /// tính là 0, và nhiều nhất [`PRIZE`].
    pub(crate) fn gain(&mut self, line: &[Move], depth: i32, value: i32, least: i32) -> i32 {
        for &mv in line {
            self.play(mv);
        }
        let depth = (depth - line.len() as i32).max(1);
        let score = self.worth(depth, value + least - 1, value + PRIZE, line.len());
        for _ in line {
            self.undo();
        }
        let gain = (score - value).min(PRIZE);
        if gain >= least && !self.out_of_time() {
            gain
        } else {
            0
        }
    }

    /// Đi `mv` mà đối phương đáp đúng thì kém `value` bao nhiêu. Trống nếu rơi xuống dưới `floor`
    /// hoặc hết giờ giữa chừng.
    pub(crate) fn price(&mut self, mv: Move, depth: i32, value: i32, floor: i32) -> Option<i32> {
        self.play(mv);
        let score = -self.worth((depth - 1).max(1), -value, 1 - floor, 1);
        self.undo();
        (score >= floor && !self.out_of_time()).then_some((value - score).max(0))
    }

    /// Sau khi đi `line`, bên đang đến lượt ở gốc có được ít nhất `least` điểm khi tìm sâu `depth`
    /// lượt không. Hết giờ giữa chừng thì coi như không.
    pub(crate) fn reaches(&mut self, line: &[Move], depth: i32, least: i32) -> bool {
        for &mv in line {
            self.play(mv);
        }
        let depth = (depth - line.len() as i32).max(1);
        // Chỉ dùng cho một nước, nên sau đó tới lượt đối phương.
        let reached = -self.worth(depth, -least, 1 - least, line.len()) >= least;
        for _ in line {
            self.undo();
        }
        reached && !self.out_of_time()
    }
}
