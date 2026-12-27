//! Tìm thắng bắt buộc bằng cách vét cạn: bên công thử mọi nước, bên thủ thử mọi nước đáp.
//!
//! Không dùng hàm đánh giá, không cắt tỉa theo điểm, không đọc lời giải. Hết ngân sách thì
//! trả [`Force::Unknown`], không bao giờ coi là "không có lời giải".

use std::collections::HashMap;

use dt_rules::{Color, Move, Position};

use super::{Work, proof::WinNode};

/// Kết luận về một thế, đếm bằng số nước của bên công.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Force {
    /// Thắng chậm nhất sau chừng này nước, và không thể nhanh hơn trước mọi cách đỡ.
    Win(u32),
    /// Đã vét hết: không có đường thắng bắt buộc trong chừng này nước. Có thể có đường dài hơn.
    NoneWithin(u32),
    /// Hết ngân sách hoặc bị hủy khi mới loại trừ xong chừng này nước.
    Unknown { none_within: u32 },
}

#[derive(Clone, Copy, Default)]
struct Known {
    /// Thắng được trong chừng này nước, 0 khi chưa biết.
    win: u32,
    /// Đã loại trừ thắng trong chừng này nước.
    none: u32,
}

/// Bộ vét cạn cho một bên công. Giữ bảng nhớ giữa các lần hỏi về cùng một ván.
///
/// "Thắng" là đối phương hết nước đi. Kết luận chỉ xét bàn cờ, không xét lịch sử ván;
/// muốn chắc theo đúng luật của ván thì đưa [`Self::tree`] qua [`super::verify_win`].
/// Bảng nhớ tra theo khóa 64 bit, nên `NoneWithin` có xác suất sai cỡ một phần tỷ.
/// `Win` không chịu điều này khi cây đã được kiểm lại.
pub struct Forcer<'a> {
    side: Color,
    /// Bên công chỉ được đi nước chiếu.
    checks_only: bool,
    work: &'a mut Work,
    known: HashMap<u64, Known>,
    /// Nước đỡ từng bác được đòn ở thế này, thử trước cho nhanh.
    refutations: HashMap<u64, Move>,
}

impl<'a> Forcer<'a> {
    pub fn new(side: Color, work: &'a mut Work) -> Self {
        Self {
            side,
            checks_only: false,
            work,
            known: HashMap::new(),
            refutations: HashMap::new(),
        }
    }

    /// Chỉ tìm đường thắng mà nước nào của bên công cũng chiếu. Đi sâu hơn hẳn [`Self::new`],
    /// nhưng số nước tìm được chỉ ít nhất trong các đường chiếu liên tục, và không thấy đường
    /// không có nghĩa là không thắng được bằng nước lặng.
    pub fn checking(side: Color, work: &'a mut Work) -> Self {
        Self {
            checks_only: true,
            ..Self::new(side, work)
        }
    }

    /// Đường thắng ngắn nhất từ `pos`, tìm tới `limit` nước. Nhận cả thế bên thủ đang đến lượt.
    pub fn solve(&mut self, pos: &Position, limit: u32) -> Force {
        let mut pos = pos.clone();
        let attacking = pos.turn() == self.side;
        for n in u32::from(attacking)..=limit {
            let won = if attacking {
                self.attack(&mut pos, n)
            } else {
                self.defend(&mut pos, n)
            };
            if self.work.stopped() {
                return Force::Unknown {
                    none_within: n.saturating_sub(1),
                };
            }
            if won {
                return Force::Win(n);
            }
        }
        Force::NoneWithin(limit)
    }

    /// Kết luận cho từng nước đi đầu, gồm cả nước đó trong số nước đếm được.
    pub fn moves(&mut self, pos: &Position, limit: u32) -> Vec<(Move, Force)> {
        assert_eq!(pos.turn(), self.side, "phải là lượt bên công");
        let mut pos = pos.clone();
        let moves = if self.checks_only {
            checks(&mut pos)
        } else {
            pos.legal_moves()
        };
        moves
            .into_iter()
            .map(|mv| {
                pos.make(mv);
                let after = self.solve(&pos, limit.saturating_sub(1));
                pos.unmake();
                let force = match after {
                    Force::Win(n) => Force::Win(n + 1),
                    Force::NoneWithin(n) => Force::NoneWithin(n + 1),
                    Force::Unknown { none_within } => Force::Unknown {
                        none_within: none_within + 1,
                    },
                };
                (mv, force)
            })
            .collect()
    }

    /// Cây thắng bắt đầu bằng `mv`, đủ mọi nước đáp. `None` khi `mv` không thắng trong
    /// `limit` nước hoặc hết ngân sách.
    pub fn tree(&mut self, pos: &Position, mv: Move, limit: u32) -> Option<WinNode> {
        let mut pos = pos.clone();
        pos.try_make(mv).ok()?;
        let Force::Win(n) = self.solve(&pos, limit.checked_sub(1)?) else {
            return None;
        };
        self.replies(&mut pos, mv, n)
    }

    /// Như [`Self::tree`], tự chọn nước đầu thắng nhanh nhất.
    pub(super) fn shortest_tree(&mut self, pos: &Position, limit: u32) -> Option<WinNode> {
        let mut pos = pos.clone();
        let (mv, left) = self.best(&mut pos, limit)?;
        pos.make(mv);
        self.replies(&mut pos, mv, left)
    }

    fn replies(&mut self, pos: &mut Position, mv: Move, n: u32) -> Option<WinNode> {
        let mut node = WinNode::new(mv);
        for reply in pos.legal_moves() {
            pos.make(reply);
            let answer = self.best(pos, n);
            let next = answer.and_then(|(mv, left)| {
                pos.make(mv);
                let next = self.replies(pos, mv, left);
                pos.unmake();
                next
            });
            pos.unmake();
            node.replies.insert(reply.to_string(), next?);
        }
        Some(node)
    }

    /// Nước thắng nhanh nhất và số nước còn cần sau nó.
    fn best(&mut self, pos: &mut Position, limit: u32) -> Option<(Move, u32)> {
        let Force::Win(n) = self.solve(pos, limit) else {
            return None;
        };
        let moves = if self.checks_only {
            checks(pos)
        } else {
            ordered(pos)
        };
        for mv in moves {
            pos.make(mv);
            let won = self.defend(pos, n - 1);
            pos.unmake();
            if won {
                return Some((mv, n - 1));
            }
        }
        None
    }

    /// Bên công đến lượt: có nước nào thắng trong `n` nước không.
    fn attack(&mut self, pos: &mut Position, n: u32) -> bool {
        if n == 0 || !self.work.step() {
            return false;
        }
        let key = pos.key();
        let known = self.known.get(&key).copied().unwrap_or_default();
        if known.win != 0 && known.win <= n {
            return true;
        }
        if known.none >= n {
            return false;
        }
        let mut won = false;
        // Còn một nước thì chỉ cần hỏi "hết nước chưa", sắp nước tốn hơn là thử hết.
        let moves = if self.checks_only {
            checks(pos)
        } else if n == 1 {
            pos.legal_moves()
        } else {
            ordered(pos)
        };
        for mv in moves {
            pos.make(mv);
            won = self.defend(pos, n - 1);
            pos.unmake();
            if won || self.work.stopped() {
                break;
            }
        }
        // Khi bị dừng giữa chừng thì chưa loại trừ được gì.
        if won {
            self.known.entry(key).or_default().win = n;
        } else if !self.work.stopped() {
            self.known.entry(key).or_default().none = n;
        }
        won
    }

    /// Bên thủ đến lượt: có thua trong `n` nước nữa của bên công dù đỡ cách nào không.
    fn defend(&mut self, pos: &mut Position, n: u32) -> bool {
        if n == 0 {
            return !pos.has_legal_move();
        }
        let key = pos.key();
        let first = self.refutations.get(&key).copied();
        if let Some(mv) = first.filter(|&mv| pos.is_legal(mv)) {
            pos.make(mv);
            let lost = self.attack(pos, n);
            pos.unmake();
            if !lost {
                return false;
            }
        }
        for mv in pos.legal_moves() {
            if Some(mv) == first {
                continue;
            }
            pos.make(mv);
            let lost = self.attack(pos, n);
            pos.unmake();
            if !lost {
                if !self.work.stopped() {
                    self.refutations.insert(key, mv);
                }
                return false;
            }
        }
        true
    }
}

/// Chỉ các nước chiếu.
fn checks(pos: &mut Position) -> Vec<Move> {
    let mut moves = pos.legal_moves();
    moves.retain(|&mv| {
        pos.make(mv);
        let checks = pos.in_check();
        pos.unmake();
        checks
    });
    moves
}

/// Nước chiếu trước, rồi nước bắt quân, rồi các nước khác.
fn ordered(pos: &mut Position) -> Vec<Move> {
    let mut moves: Vec<(u8, Move)> = pos
        .legal_moves()
        .into_iter()
        .map(|mv| {
            let captures = pos.board()[usize::from(mv.to())] != 0;
            pos.make(mv);
            let checks = pos.in_check();
            pos.unmake();
            (2 * u8::from(!checks) + u8::from(!captures), mv)
        })
        .collect();
    moves.sort_by_key(|&(rank, _)| rank);
    moves.into_iter().map(|(_, mv)| mv).collect()
}
