//! Chứng minh thắng theo engine: engine chọn nước cho bên công, còn mọi nước đáp đều phải thử.
//!
//! Dùng cho thế dài có nhiều nước lặng, nơi vét cạn không xuể. Cây trả về là cây thắng thật, vì
//! engine chọn sai thì nhánh đó không tới được chiếu hết và cả lần chứng minh bị bỏ. Số nước thì
//! không chắc là ít nhất.
//!
//! Giải xuôi không được thì giải ngược, xem [`Guide::prove_backward`]: đi thử tới chỗ đã thấy thắng,
//! rồi lùi dần về thế gốc, mỗi thế chứng minh xong thành một chỗ đích cho các thế đứng trước.

use std::{
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use dt_rules::{Move, Position, Ruleset, Terms};

use super::{AGAIN, WinNode};
use crate::{
    CancelToken, Finish, Limits, Options, Searcher, mate_distance,
    search::{MAX_PLY, PERPETUAL},
};

/// Đường engine đếm ở thế gốc có thể hơi lạc quan, nên các nhánh được dài thêm chừng này nước.
const SLACK: u32 = 3;
/// Số lối tìm, xem [`Guide::ask`].
const WAYS: usize = 3;
/// Khi engine chưa thấy đường thắng đủ ngắn thì hỏi lại với từng này lần số nút.
const RETRIES: [u64; 3] = [1, 5, 25];

/// Một nước của bên công, dùng chung giữa các nhánh gặp lại cùng thế.
struct Step {
    mv: Move,
    /// Số nước của bên công tới lúc thắng, tính cả nước này.
    moves: u32,
    /// Số nước của bên công trong cả cây.
    size: usize,
    replies: Vec<(Move, Rc<Step>)>,
    /// Có nhánh quay lại một thế đứng trước nút này, tính theo chỗ của thế đó trên đường đang xét. Nước này
    /// vì vậy chỉ đúng trên đường đó, không được nhớ để dùng chỗ khác.
    back: Option<usize>,
}

/// Một thế bên công đến lượt trên đường đang chứng minh.
struct Stop {
    key: u64,
    /// Nước đáp dẫn tới đây là nước chiếu.
    checked: bool,
    /// Nước công đi từ đây là nước chiếu.
    checks: bool,
}

/// Số nước ghi cho nhánh thắng vì bên thủ phải chiếu mãi: đủ để thế lặp ba lần.
const ENDLESS: u32 = 12;
/// Điểm từ đây trở lên mà chưa phải chiếu hết là thắng vì bên kia phạm luật.
const FOUL: i32 = PERPETUAL - MAX_PLY as i32;

pub struct Guide<'a> {
    pub searcher: &'a mut Searcher,
    pub terms: Terms,
    /// Số nút cho mỗi lần hỏi engine sau thế gốc.
    pub nodes: u64,
    /// Bỏ cuộc khi cây có nhiều nước hơn chừng này.
    pub max_size: usize,
    pub cancel: CancelToken,
    /// Nhận cả vòng mà bên thủ phải đuổi dai. Hai vòng đuổi hai quân khác nhau nối vào nhau thì có thể hết
    /// phạm luật, nên cây như vậy chỉ là thật khi [`super::verify_by_playing`] đánh hết mọi đường đỡ.
    pub chases: bool,
    /// In ra từng lượt giải ngược, cho người phát triển xem.
    pub watch: bool,
    /// Đang hỏi theo lối nào, xem [`Self::ask`].
    way: usize,
    known: HashMap<u64, Rc<Step>>,
    /// Luật cấm chiếu mãi thì phải nhớ đường đi để biết thế nào đã lặp.
    trail: Vec<Stop>,
    /// Khi giải ngược: các thế vừa thử mà chưa xong trong lượt này, để không thử lại, và lúc phải
    /// dừng.
    stuck: Option<HashMap<u64, u32>>,
    until: Option<Instant>,
    /// Thế bên công đến lượt mà engine chưa thấy thắng, chỗ vướng gần nhất của lần chứng minh.
    gap: Option<Position>,
    /// Đứng ở ghế bên bị phá mà nhìn: các ô mà nước đỡ của họ hay đi qua và đi tới. Đó là những
    /// quân và đường họ đang dựa vào.
    leans: [i32; 90],
}

/// Đi thử dài nhất chừng này nước của bên công, và lùi về thì cho mỗi thế nhiều nhất chừng ấy.
const WALK: usize = 60;
/// Bên công kém tới mức này mà chưa ra gì thì thôi đường đi thử đó.
const LOST: i32 = -900;

impl<'a> Guide<'a> {
    pub fn new(searcher: &'a mut Searcher, terms: Terms, nodes: u64, max_size: usize) -> Self {
        Self {
            searcher,
            terms,
            nodes,
            max_size,
            cancel: CancelToken::default(),
            watch: false,
            chases: false,
            way: 0,
            known: HashMap::new(),
            trail: Vec::new(),
            stuck: None,
            until: None,
            gap: None,
            leans: [0; 90],
        }
    }

    /// Giải ngược, trong nhiều nhất `time`. Mỗi lượt đi thử một đường từ thế gốc, bên nào cũng đi
    /// nước hay nhất của mình, tới chỗ bên công thấy thắng. Từ đó lùi về: thế nào chứng minh được
    /// thì ghi lại, và từ đó về sau cách tìm coi nó như chiếu hết. Bên thủ vì thế tự tránh các đường
    /// đã thua, nên lượt sau thử đúng nước đỡ còn lại.
    pub fn prove_backward(&mut self, pos: &Position, time: Duration) -> Option<(u32, WinNode)> {
        let until = Instant::now() + time;
        self.until = Some(until);
        self.searcher.forget_wins();
        self.leans = [0; 90];
        let first = self.nodes;
        // Đường nào của bên công thử rồi mà không tới đâu thì lần sau ưu tiên nước khác.
        let mut walked: HashMap<(u64, Move), i32> = HashMap::new();
        // Thế đang gỡ nằm trên cùng, mỗi thế kèm số lượt đi thử không tới đâu.
        let mut knots = vec![(pos.clone(), 0)];
        let mut found = None;
        for round in 0u32.. {
            let Some((knot, failed)) = knots.last().cloned() else {
                break;
            };
            if !self.on_time() {
                break;
            }
            self.way = 1 + round as usize % 2;
            // Càng kẹt lâu càng nghĩ lâu. Bên thủ lúc đầu chỉ liếc, để đường đi thử tới được chỗ
            // thắng đã, rồi đỡ chắc dần.
            let effort = failed.min(5) + (round / 24).min(4);
            self.nodes = first << effort;
            self.stuck = Some(HashMap::new());
            self.gap = None;
            let path = self.walk(&knot, &mut walked, self.nodes >> (6 - failed.min(6)));
            let mut done = false;
            for (place, at) in path.iter().rev().enumerate() {
                self.trail.clear();
                let Some(step) = self.step(&mut at.clone(), WALK as u32) else {
                    break;
                };
                done = place + 1 == path.len();
                if done && knots.len() == 1 {
                    found = Some((step.moves, tree(&step)));
                }
            }
            if self.watch {
                eprintln!(
                    "lượt {round}: tầng {}, hỏng {failed}, đường {} nước, đã biết {} thế, {done}",
                    knots.len(),
                    path.len(),
                    self.known.len()
                );
            }
            if done || failed > 6 && knots.len() > 1 {
                knots.pop();
                continue;
            }
            if let Some(last) = knots.last_mut() {
                last.1 += 1;
            }
            // Lùi tới đây thì vướng một nước đỡ chưa gỡ được: gỡ riêng nó trước.
            if let Some(gap) = self.gap.take()
                && knots.len() < 24
                && knots.iter().all(|(knot, _)| knot.key() != gap.key())
            {
                knots.push((gap, 0));
            }
        }
        (self.nodes, self.stuck, self.until) = (first, None, None);
        self.searcher.forget_wins();
        found
    }

    /// Các thế bên công đến lượt trên một đường đi thử tới chỗ thấy thắng. Trống khi không tới.
    fn walk(
        &mut self,
        pos: &Position,
        walked: &mut HashMap<(u64, Move), i32>,
        defence: u64,
    ) -> Vec<Position> {
        let (mut at, mut path, mut taken) = (pos.clone(), Vec::new(), Vec::new());
        while path.len() < WALK && self.on_time() {
            path.push(at.clone());
            if self.ask(&at, self.nodes).is_some() {
                return path;
            }
            let Some(mv) = self.pick(&at, walked) else {
                break;
            };
            taken.push((at.key(), mv));
            at.make(mv);
            if at.outcome_under(self.terms).is_some() {
                break;
            }
            let Some((reply, _)) = self.best(&at, None, defence.max(200)) else {
                break;
            };
            for sq in [reply.from(), reply.to()] {
                self.leans[usize::from(sq)] += 1;
            }
            at.make(reply);
            if at.outcome_under(self.terms).is_some() {
                break;
            }
        }
        for key in taken {
            *walked.entry(key).or_default() += 1;
        }
        Vec::new()
    }

    /// Nước hay nhất của bên công, bớt điểm các nước đã đi thử mà không tới đâu.
    fn pick(&mut self, pos: &Position, walked: &HashMap<(u64, Move), i32>) -> Option<Move> {
        /// Mỗi lần đi thử hỏng thì nước đó bị coi là kém đi chừng này.
        const TIRED: i32 = 60;
        /// Đánh vào chỗ bên thủ dựa nhiều nhất thì được cộng chừng này.
        const LEAN: i32 = 80;
        let (best, value) = self.best(pos, None, self.nodes)?;
        if value < LOST {
            return None;
        }
        // Nước đánh vào chỗ bên kia đang dựa thì đáng thử trước: bắt, chặn hay nhử đi.
        let most = self.leans.iter().max().copied().unwrap_or(0).max(1);
        let leans = self.leans;
        let tired = |mv: Move| {
            let times = walked.get(&(pos.key(), mv)).map_or(0, |&n| n * TIRED);
            times - LEAN * leans[usize::from(mv.to())] / most
        };
        if tired(best) <= 0 {
            return Some(best);
        }
        let mut chosen = (value - tired(best), best);
        for mv in pos.legal_moves() {
            if mv == best || !self.on_time() {
                continue;
            }
            if let Some((_, value)) = self.best(pos, Some(mv), self.nodes / 20) {
                chosen = chosen.max((value - tired(mv), mv));
            }
        }
        (chosen.0 >= LOST).then_some(chosen.1)
    }

    fn best(&mut self, pos: &Position, only: Option<Move>, nodes: u64) -> Option<(Move, i32)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let options = Options::daring();
        let found = match only {
            None => (self.searcher).search(pos, self.terms, limits, options, &self.cancel, |_| {}),
            Some(mv) => self.searcher.search_move(
                pos,
                self.terms,
                mv,
                limits,
                options,
                &self.cancel,
                |_| {},
            ),
        };
        match found {
            Finish::Best { mv, report } => Some((mv, report.value)),
            _ => None,
        }
    }

    fn on_time(&self) -> bool {
        !self.cancel.is_cancelled() && self.until.is_none_or(|until| Instant::now() < until)
    }

    /// Số nước và cây thắng của bên đến lượt. `first` là số nút cho lần nhìn đầu tiên ở `pos`.
    pub fn prove(&mut self, pos: &Position, first: u64) -> Option<(u32, WinNode)> {
        (0..WAYS).find_map(|way| {
            self.way = way;
            self.trail.clear();
            let (_, moves) = self.ask(pos, first)?;
            let step = self.step(&mut pos.clone(), moves + SLACK)?;
            Some((step.moves, tree(&step)))
        })
    }

    /// Thắng trong `limit` nước.
    fn step(&mut self, pos: &mut Position, limit: u32) -> Option<Rc<Step>> {
        let key = pos.key();
        if self.terms.ruleset != Ruleset::CasualV1
            && let Some(at) = self.trail.iter().rposition(|stop| stop.key == key)
        {
            return self.endless(at, pos);
        }
        if let Some(step) = self.known.get(&key)
            && step.moves <= limit
        {
            return Some(step.clone());
        }
        let tried = self.stuck.as_ref().and_then(|stuck| stuck.get(&key));
        if limit == 0 || !self.on_time() || tried.is_some_and(|&most| most >= limit) {
            return None;
        }
        let step = self.try_step(pos, limit);
        match &step {
            Some(step) if self.stuck.is_some() && step.back.is_none() => {
                self.searcher.learn_win(key, step.moves)
            }
            None => {
                if let Some(stuck) = &mut self.stuck {
                    stuck.insert(key, limit);
                }
            }
            _ => {}
        }
        step
    }

    fn try_step(&mut self, pos: &mut Position, limit: u32) -> Option<Rc<Step>> {
        let key = pos.key();
        // Giải ngược thì còn nhiều lượt nữa, nên đừng dốc hết giờ vào một thế.
        let retries = if self.stuck.is_some() {
            2
        } else {
            RETRIES.len()
        };
        let mv = match pos.legal_moves()[..] {
            // Nước duy nhất thì engine trả lời ngay mà chưa nhìn ra chiếu hết.
            [only] => only,
            _ => {
                let seen = RETRIES[..retries].iter().find_map(|times| {
                    let (mv, moves) = self.ask(pos, times * self.nodes)?;
                    (moves <= limit).then_some(mv)
                });
                if seen.is_none() {
                    self.gap = Some(pos.clone());
                }
                seen?
            }
        };
        let own = self.trail.len();
        let checked = pos.in_check();
        pos.make(mv);
        self.trail.push(Stop {
            key,
            checked,
            checks: pos.in_check(),
        });
        let replies = self.replies(pos, limit - 1);
        self.trail.truncate(own);
        pos.unmake();
        let replies = replies?;
        let back = replies.iter().filter_map(|(_, step)| step.back).min();
        let back = back.filter(|&at| at < own);
        let size = 1 + replies.iter().map(|(_, step)| step.size).sum::<usize>();
        if size > self.max_size {
            return None;
        }
        let longest = replies.iter().map(|(_, step)| step.moves).max();
        let step = Rc::new(Step {
            mv,
            moves: 1 + longest.unwrap_or(0),
            size,
            replies,
            back,
        });
        if back.is_none() {
            self.known.insert(key, step.clone());
        }
        Some(step)
    }

    /// Thế vừa gặp lại thế ở chỗ `at` trên đường. Thắng khi suốt vòng đó bên thủ nước nào cũng phải chiếu mà
    /// bên công thì không: bên công cứ đi lại như cũ, bên thủ bị xử thua. Mặc định chỉ nhận chiếu mãi, vì các vòng
    /// chiếu mãi nối nhau kiểu gì vẫn là chiếu mãi, còn đuổi dai thì không chắc.
    fn endless(&self, at: usize, pos: &Position) -> Option<Rc<Step>> {
        let checked = self.trail[at + 1..].iter().all(|stop| stop.checked) && pos.in_check();
        let checks = self.trail[at..].iter().all(|stop| stop.checks);
        let defender = pos.turn().opposite();
        let checking = checked && !checks;
        ((checking || self.chases) && pos.loop_offender(self.terms.ruleset) == Some(defender)).then(
            || {
                Rc::new(Step {
                    mv: pos.legal_moves()[0],
                    moves: ENDLESS,
                    size: 1,
                    replies: Vec::new(),
                    back: Some(at),
                })
            },
        )
    }

    fn replies(&mut self, pos: &mut Position, limit: u32) -> Option<Vec<(Move, Rc<Step>)>> {
        let mut replies = Vec::new();
        for mv in pos.legal_moves() {
            pos.make(mv);
            let step = self.step(pos, limit);
            pos.unmake();
            replies.push((mv, step?));
        }
        Some(replies)
    }

    /// Nước engine cho là thắng chắc, và số nước nó đếm được. Mỗi lối thấy những thế mà
    /// lối kia không thấy, nên thử lần lượt:
    ///
    /// - Lối thường bỏ qua sớm các nước mất quân, nên nhìn sâu hơn.
    /// - Lối binh pháp xét đủ nước thí, xét cả nước chiếu ở cuối đường tính, để ý bên thủ đang bị
    ///   dọa chiếu bí, và nhìn thêm một lượt khi bên thủ chỉ còn một nước đáp.
    /// - Lối thứ ba như lối binh pháp, và nhìn sâu thêm những nước hơn hẳn mọi nước khác.
    fn ask(&mut self, pos: &Position, nodes: u64) -> Option<(Move, u32)> {
        let limits = Limits {
            nodes,
            ..Limits::default()
        };
        let mut options = match self.way {
            0 => Options::default(),
            _ => Options::daring(),
        };
        if self.way == 2 {
            options.tune.single = 6;
        }
        let found = self
            .searcher
            .search(pos, self.terms, limits, options, &self.cancel, |_| {});
        let Finish::Best { mv, report } = found else {
            return None;
        };
        if report.value >= FOUL && mate_distance(report.value).is_none() {
            // Bên thủ chỉ còn cách chiếu mãi, và theo luật thi đấu thì thua.
            return Some((mv, 2 * ENDLESS));
        }
        let plies = mate_distance(report.value).filter(|_| report.value > 0)?;
        Some((mv, plies.div_ceil(2)))
    }
}

fn tree(step: &Step) -> WinNode {
    if step.back.is_some() && step.replies.is_empty() {
        return WinNode {
            mv: AGAIN.to_owned(),
            replies: Default::default(),
        };
    }
    let mut node = WinNode::new(step.mv);
    for (reply, next) in &step.replies {
        node.replies.insert(reply.to_string(), tree(next));
    }
    node
}
