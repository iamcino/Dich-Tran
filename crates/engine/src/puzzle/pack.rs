//! Dạng gọn cho nhiều thế: mỗi dòng một thế cùng bằng chứng của nó.
//!
//! ```text
//! <số nước> <bàn cờ theo FEN> <cây thắng>[|<cây thắng>...]
//! ```
//!
//! Cây viết liền: nước của Đỏ, rồi trong ngoặc là mọi nước đáp của Đen, mỗi nước kèm cây tiếp
//! theo. Ví dụ `f6d7(a5d5f8f9,a5f5d7e9)`. Đỏ luôn đi trước, và thế nào cũng là Đỏ thắng.

use dt_protocol::{
    Id, Ruleset,
    puzzle::{CatalogVerification, Difficulty, PuzzleCategory, PuzzleGoal},
};

use super::{Entry, Proof, PuzzleSolution, WinNode};

/// Một thế trong tệp gọn. Bằng chứng chưa đọc, để mở kho cho nhanh.
pub struct Packed<'a> {
    pub shortest: u32,
    pub board: &'a str,
    trees: &'a str,
}

impl<'a> Packed<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let mut parts = line.split(' ');
        let packed = Self {
            shortest: parts.next()?.parse().ok()?,
            board: parts.next()?,
            trees: parts.next()?,
        };
        parts.next().is_none().then_some(packed)
    }

    pub fn line(shortest: u32, board: &str, trees: &[WinNode]) -> String {
        let mut text = format!("{shortest} {board} ");
        for (i, tree) in trees.iter().enumerate() {
            if i > 0 {
                text.push('|');
            }
            write_tree(tree, &mut text);
        }
        text
    }

    /// Mã theo bàn cờ, nên thêm hay bớt thế khác không làm đổi mã, và điểm của người chơi vẫn
    /// đúng thế.
    pub fn id(&self) -> Id {
        let hash = super::sha256_hex(self.board.as_bytes());
        Id::try_from(format!("tu-dau-{}", &hash[..12])).expect("mã sinh ra luôn hợp lệ")
    }

    /// `number` đếm từ 1, chỉ để đặt tên.
    pub fn entry(&self, number: usize, source_id: &Id, like: &Entry) -> Entry {
        Entry {
            puzzle_id: self.id(),
            title: format!("Thế tự đấu {number}"),
            original_title: String::new(),
            source_id: source_id.clone(),
            place: format!("thế {number}"),
            category: PuzzleCategory::Tactic,
            difficulty: match self.shortest {
                0..=2 => Difficulty::Easy,
                3 => Difficulty::Medium,
                _ => Difficulty::Hard,
            },
            fen: format!("{} w - - 0 1", self.board),
            goal: PuzzleGoal::RedWin,
            terms: like.terms,
            verification: CatalogVerification::Verified,
            requires_history: false,
        }
    }

    /// `None` khi cây viết sai dạng. Đúng hay không thì phải qua [`super::verify`].
    pub fn solution(&self, version: &Id) -> Option<PuzzleSolution> {
        let lines = self.trees.split('|').map(read_tree);
        Some(PuzzleSolution {
            puzzle_id: self.id(),
            solution_version: version.clone(),
            proof: Proof::Win {
                shortest: self.shortest,
                lines: lines.collect::<Option<_>>()?,
                rulesets: Ruleset::ALL.to_vec(),
            },
            book_line: Vec::new(),
        })
    }
}

fn write_tree(node: &WinNode, text: &mut String) {
    text.push_str(&node.mv);
    if node.replies.is_empty() {
        return;
    }
    for (i, (reply, next)) in node.replies.iter().enumerate() {
        text.push(if i == 0 { '(' } else { ',' });
        text.push_str(reply);
        write_tree(next, text);
    }
    text.push(')');
}

fn read_tree(text: &str) -> Option<WinNode> {
    let mut rest = text;
    let node = read_node(&mut rest)?;
    rest.is_empty().then_some(node)
}

fn read_node(rest: &mut &str) -> Option<WinNode> {
    let mut node = WinNode {
        mv: read_move(rest)?,
        replies: Default::default(),
    };
    if let Some(after) = rest.strip_prefix('(') {
        *rest = after;
        loop {
            let reply = read_move(rest)?;
            node.replies.insert(reply, read_node(rest)?);
            let end = rest.chars().next()?;
            *rest = &rest[end.len_utf8()..];
            match end {
                ',' => {}
                ')' => break,
                _ => return None,
            }
        }
    }
    Some(node)
}

fn read_move(rest: &mut &str) -> Option<String> {
    let (mv, after) = rest.split_at_checked(4)?;
    *rest = after;
    Some(mv.to_owned())
}
