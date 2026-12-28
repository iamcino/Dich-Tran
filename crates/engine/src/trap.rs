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

use crate::search::{
    CancelToken, Finish, Limits, MATE_BOUND, Options, Report, Run, Searcher, continues,
};

/// Những độ sâu mà người nghĩ nông có thể nhìn tới.
const GLANCES: usize = 6;
/// Bẫy ăn được nhiều hơn chừng này cũng chỉ tính bằng chừng này.
const PRIZE: i32 = 500;
/// Vòng chính phải sâu hơn mức này thì mới biết chắc nước nào thua.
const LEAST: i32 = 8;
/// Dưới điểm này thì coi như đang thua.
const LOSING: i32 = -120;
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
}

impl Foe {
    fn new() -> Self {
        Self {
            naive: Searcher::new(1 << 18),
            last: None,
            moves: 0,
            alike: [0; GLANCES],
            lost: 0,
        }
    }

    /// Xem nước đối phương vừa đi. `value` là điểm của mình ở `pos`.
    fn watch(&mut self, pos: &Position, terms: dt_rules::Terms, value: i32) {
        let last = self.last.replace((pos.clone(), value));
        let Some((_, before)) = last.filter(|(last, _)| continues(pos, last)) else {
            (self.moves, self.alike, self.lost) = (0, [0; GLANCES], 0);
            return;
        };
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
    fn glances(&mut self, pos: &Position, terms: dt_rules::Terms) -> [Option<Move>; GLANCES] {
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

    /// Phần 1024 số nước mà đối phương sẽ đi như người nhìn `index + 1` lượt.
    fn share(&self, index: usize) -> i32 {
        (self.alike[index] + 3) * 1024 / (self.moves + 18)
    }

    /// Đối phương càng hay mất điểm thì càng liều, từ 0 tới `most`.
    fn boldness(&self, most: i32) -> i32 {
        most * (self.lost / (self.moves + 6)).min(CARELESS) / CARELESS
    }
}

impl Run<'_> {
    /// Đổi nước trong `report` sang một nước gài, nếu có.
    pub(crate) fn set_trap(&mut self, foe: &mut Option<Box<Foe>>, report: &mut Report) {
        let tune = self.options().tune;
        let (best, value, depth) = (report.pv[0], report.value, report.depth as i32);
        let foe = foe.get_or_insert_with(|| Box::new(Foe::new()));
        foe.watch(self.position(), self.terms(), value);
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
            let worth = hope / total.max(1024) - if mv == best { 0 } else { margin };
            if worth > chosen.0 && (mv == best || self.reaches(&[mv], depth - 1, floor)) {
                chosen = (worth, fooled, mv);
            }
            if self.out_of_time() {
                break;
            }
        }
        report.trap = chosen.1;
        if chosen.2 != best {
            report.pv = vec![chosen.2];
            report.value = floor;
        }
    }

    /// Đối phương đáp như trong `line` thì mình hơn thêm bao nhiêu so với `value`. Dưới `least` thì
    /// tính là 0, và nhiều nhất [`PRIZE`].
    fn gain(&mut self, line: &[Move], depth: i32, value: i32, least: i32) -> i32 {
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

    /// Sau khi đi `line`, bên đang đến lượt ở gốc có được ít nhất `least` điểm khi tìm sâu `depth`
    /// lượt không. Hết giờ giữa chừng thì coi như không.
    fn reaches(&mut self, line: &[Move], depth: i32, least: i32) -> bool {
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
