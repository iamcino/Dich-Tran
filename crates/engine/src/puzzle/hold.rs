//! Giải đúng một thế ít quân: dựng mọi thế có thể tới, rồi tính ngược từ các thế hết nước đi.

use std::collections::{HashMap, HashSet, VecDeque};

use dt_rules::{Board, Color, Move, Position};

use super::{
    Work,
    proof::{HoldTable, board_text},
};

/// Giá trị của một thế khi hai bên đều đi tốt nhất, chỉ xét bàn cờ.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Worth {
    /// Bên này thắng sau chừng này lượt.
    Won(Color, u32),
    /// Cả hai bên đều tránh thua mãi được. Theo `casual-v1` ván như vậy chắc chắn hòa,
    /// vì lặp ba lần hoặc 120 lượt không bắt quân đều là hòa.
    Drawn,
}

/// Mọi thế tới được từ một thế gốc, kèm giá trị đúng của từng thế.
pub struct Graph {
    boards: Vec<Board>,
    turns: Vec<Color>,
    index: HashMap<u64, u32>,
    first_edge: Vec<usize>,
    edges: Vec<(u32, Move)>,
    worth: Vec<Worth>,
}

impl Graph {
    /// `None` khi hết ngân sách, bị hủy, hoặc có hơn `max_positions` thế.
    pub fn build(root: &Position, max_positions: usize, work: &mut Work) -> Option<Self> {
        let start = Position::from_board(*root.board(), root.turn()).ok()?;
        let mut graph = Self {
            boards: vec![*start.board()],
            turns: vec![start.turn()],
            index: HashMap::from([(start.key(), 0)]),
            first_edge: vec![0],
            edges: Vec::new(),
            worth: Vec::new(),
        };
        let mut next = 0;
        while next < graph.boards.len() {
            if !work.step() {
                return None;
            }
            let mut pos = Position::from_board(graph.boards[next], graph.turns[next]).ok()?;
            for mv in pos.legal_moves() {
                pos.make(mv);
                let id = match graph.index.get(&pos.key()) {
                    // Hai thế khác nhau trùng khóa thì kết quả không còn đáng tin.
                    Some(&id) if graph.boards[id as usize] != *pos.board() => return None,
                    Some(&id) => id,
                    None => {
                        let id = graph.boards.len();
                        if id >= max_positions {
                            return None;
                        }
                        graph.index.insert(pos.key(), id as u32);
                        graph.boards.push(*pos.board());
                        graph.turns.push(pos.turn());
                        id as u32
                    }
                };
                graph.edges.push((id, mv));
                pos.unmake();
            }
            graph.first_edge.push(graph.edges.len());
            next += 1;
        }
        graph.retrograde();
        Some(graph)
    }

    pub fn len(&self) -> usize {
        self.boards.len()
    }

    pub fn is_empty(&self) -> bool {
        self.boards.is_empty()
    }

    /// Giá trị của một thế trong đồ thị.
    pub fn worth(&self, pos: &Position) -> Option<Worth> {
        let id = *self.index.get(&pos.key())? as usize;
        (self.boards[id] == *pos.board()).then(|| self.worth[id])
    }

    /// Bảng nước giữ cho `side` không thua từ thế gốc, đủ mọi nước đáp của đối phương.
    /// `None` khi `side` thua ở thế gốc.
    pub fn hold(&self, side: Color) -> Option<HoldTable> {
        let safe = |id: u32| !matches!(self.worth[id as usize], Worth::Won(c, _) if c != side);
        if !safe(0) {
            return None;
        }
        let mut table = HoldTable::new();
        let mut queue: VecDeque<u32> = if self.turns[0] == side {
            VecDeque::from([0])
        } else {
            self.out(0).iter().map(|&(reply, _)| reply).collect()
        };
        let mut seen: HashSet<u32> = queue.iter().copied().collect();
        while let Some(id) = queue.pop_front() {
            // Chọn nước mở ra ít thế mới nhất, để bảng gọn.
            let (_, child, mv) = self
                .out(id)
                .iter()
                .filter(|(child, _)| safe(*child))
                .map(|&(child, mv)| {
                    let replies = self.out(child).iter();
                    let new = replies.filter(|(next, _)| !seen.contains(next)).count();
                    (new, child, mv)
                })
                .min()
                .expect("thế không thua luôn có nước giữ");
            table.insert(board_text(&self.boards[id as usize]), mv.to_string());
            for &(next, _) in self.out(child) {
                if seen.insert(next) {
                    queue.push_back(next);
                }
            }
        }
        Some(table)
    }

    fn out(&self, id: u32) -> &[(u32, Move)] {
        let id = id as usize;
        &self.edges[self.first_edge[id]..self.first_edge[id + 1]]
    }

    /// Tính ngược: hết nước là thua; có nước tới thế đối phương thua là thắng; mọi nước
    /// đều tới thế đối phương thắng là thua; còn lại hòa.
    fn retrograde(&mut self) {
        let count = self.boards.len();
        let mut start = vec![0usize; count + 1];
        for &(to, _) in &self.edges {
            start[to as usize + 1] += 1;
        }
        for i in 0..count {
            start[i + 1] += start[i];
        }
        let mut fill = start.clone();
        let mut parents = vec![0u32; self.edges.len()];
        for from in 0..count {
            for &(to, _) in &self.edges[self.first_edge[from]..self.first_edge[from + 1]] {
                parents[fill[to as usize]] = from as u32;
                fill[to as usize] += 1;
            }
        }
        let mut left: Vec<u32> = (0..count)
            .map(|id| self.out(id as u32).len() as u32)
            .collect();
        self.worth = vec![Worth::Drawn; count];
        let mut queue = VecDeque::new();
        for (id, &moves) in left.iter().enumerate() {
            if moves == 0 {
                self.worth[id] = Worth::Won(self.turns[id].opposite(), 0);
                queue.push_back(id as u32);
            }
        }
        while let Some(id) = queue.pop_front() {
            let Worth::Won(winner, plies) = self.worth[id as usize] else {
                unreachable!("chỉ thế đã ngã ngũ mới vào hàng đợi");
            };
            for &parent in &parents[start[id as usize]..start[id as usize + 1]] {
                let p = parent as usize;
                if self.worth[p] != Worth::Drawn {
                    continue;
                }
                left[p] -= 1;
                if self.turns[p] == winner || left[p] == 0 {
                    self.worth[p] = Worth::Won(winner, plies + 1);
                    queue.push_back(parent);
                }
            }
        }
    }
}
