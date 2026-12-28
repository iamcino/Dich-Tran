//! Chứng minh thắng theo engine: engine chọn nước cho bên công, còn mọi nước đáp đều phải thử.
//!
//! Dùng cho thế dài có nhiều nước lặng, nơi vét cạn không xuể. Cây trả về là cây thắng thật, vì
//! engine chọn sai thì nhánh đó không tới được chiếu hết và cả lần chứng minh bị bỏ. Số nước thì
//! không chắc là ít nhất.

use std::{collections::HashMap, rc::Rc};

use dt_rules::{Move, Position, Terms};

use super::WinNode;
use crate::{CancelToken, Finish, Limits, Options, Searcher, mate_distance};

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
}

pub struct Guide<'a> {
    pub searcher: &'a mut Searcher,
    pub terms: Terms,
    /// Số nút cho mỗi lần hỏi engine sau thế gốc.
    pub nodes: u64,
    /// Bỏ cuộc khi cây có nhiều nước hơn chừng này.
    pub max_size: usize,
    pub cancel: CancelToken,
    /// Đang hỏi theo lối nào, xem [`Self::ask`].
    way: usize,
    known: HashMap<u64, Rc<Step>>,
}

impl<'a> Guide<'a> {
    pub fn new(searcher: &'a mut Searcher, terms: Terms, nodes: u64, max_size: usize) -> Self {
        Self {
            searcher,
            terms,
            nodes,
            max_size,
            cancel: CancelToken::default(),
            way: 0,
            known: HashMap::new(),
        }
    }

    /// Số nước và cây thắng của bên đến lượt. `first` là số nút cho lần nhìn đầu tiên ở `pos`.
    pub fn prove(&mut self, pos: &Position, first: u64) -> Option<(u32, WinNode)> {
        (0..WAYS).find_map(|way| {
            self.way = way;
            let (_, moves) = self.ask(pos, first)?;
            let step = self.step(&mut pos.clone(), moves + SLACK)?;
            Some((step.moves, tree(&step)))
        })
    }

    /// Thắng trong `limit` nước.
    fn step(&mut self, pos: &mut Position, limit: u32) -> Option<Rc<Step>> {
        let key = pos.key();
        if let Some(step) = self.known.get(&key)
            && step.moves <= limit
        {
            return Some(step.clone());
        }
        if limit == 0 {
            return None;
        }
        let mv = match pos.legal_moves()[..] {
            // Nước duy nhất thì engine trả lời ngay mà chưa nhìn ra chiếu hết.
            [only] => only,
            _ => RETRIES.into_iter().find_map(|times| {
                let (mv, moves) = self.ask(pos, times * self.nodes)?;
                (moves <= limit).then_some(mv)
            })?,
        };
        pos.make(mv);
        let replies = self.replies(pos, limit - 1);
        pos.unmake();
        let replies = replies?;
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
        });
        self.known.insert(key, step.clone());
        Some(step)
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
        let mut options = Options::default();
        if self.way > 0 {
            options.losing_captures = false;
            options.carry_over = false;
            options.tune.swap_take = 0;
            options.tune.swap_quiet = 0;
            options.tune.checks = 1;
            options.tune.mate_look = 1;
            options.tune.few_replies = 1;
            options.tune.single = if self.way == 2 { 6 } else { 0 };
        }
        let found = self
            .searcher
            .search(pos, self.terms, limits, options, &self.cancel, |_| {});
        let Finish::Best { mv, report } = found else {
            return None;
        };
        let plies = mate_distance(report.value).filter(|_| report.value > 0)?;
        Some((mv, plies.div_ceil(2)))
    }
}

fn tree(step: &Step) -> WinNode {
    let mut node = WinNode::new(step.mv);
    for (reply, next) in &step.replies {
        node.replies.insert(reply.to_string(), tree(next));
    }
    node
}
