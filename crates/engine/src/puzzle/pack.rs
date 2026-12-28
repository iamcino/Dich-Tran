//! Dạng gọn cho nhiều thế: mỗi dòng một thế cùng bằng chứng của nó.
//!
//! ```text
//! <số nước> <độ khó> <bàn cờ theo FEN> <cây thắng>[|<cây thắng>...]
//! ```
//!
//! Số nước viết trơn là ít nhất, có `+` ở cuối là ít nhất khi chỉ chiếu, có `*` là chưa biết có
//! ít nhất không, xem [`Claim`]. Độ khó là `e`, `m` hoặc `h`, do [`super::rate`] tính khi soạn kho.
//!
//! Cây viết liền: nước của Đỏ, rồi trong ngoặc là mọi nước đáp của Đen, mỗi nước kèm cây tiếp
//! theo. Ví dụ `f6d7(a5d5f8f9,a5f5d7e9)`. Đỏ luôn đi trước, và thế nào cũng là Đỏ thắng.
//!
//! Thế trong sách có thêm ba cột ở trước, xem [`BookPuzzle`].

use dt_protocol::{
    Id, Ruleset,
    puzzle::{CatalogVerification, Difficulty, PuzzleCategory, PuzzleGoal},
};

use super::{Claim, Entry, Proof, PuzzleSolution, WinNode};

/// Một thế trong tệp gọn. Bằng chứng chưa đọc, để mở kho cho nhanh.
#[derive(Clone, Copy)]
pub struct Packed<'a> {
    pub shortest: u32,
    pub claim: Claim,
    pub difficulty: Difficulty,
    pub board: &'a str,
    trees: &'a str,
}

impl<'a> Packed<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let mut parts = line.split(' ');
        let moves = parts.next()?;
        let claim = match moves.chars().last()? {
            '+' => Claim::ShortestChecks,
            '*' => Claim::Wins,
            _ => Claim::Shortest,
        };
        let packed = Self {
            shortest: moves.trim_end_matches(['+', '*']).parse().ok()?,
            claim,
            difficulty: match parts.next()? {
                "e" => Difficulty::Easy,
                "m" => Difficulty::Medium,
                "h" => Difficulty::Hard,
                _ => return None,
            },
            board: parts.next()?,
            trees: parts.next()?,
        };
        parts.next().is_none().then_some(packed)
    }

    pub fn line(
        shortest: u32,
        claim: Claim,
        difficulty: Difficulty,
        board: &str,
        trees: &[WinNode],
    ) -> String {
        let mut text = String::new();
        for (i, tree) in trees.iter().enumerate() {
            if i > 0 {
                text.push('|');
            }
            write_tree(tree, &mut text);
        }
        head(shortest, claim, difficulty, board) + &text
    }

    /// Dòng này với độ khó khác.
    pub fn rated(&self, difficulty: Difficulty) -> String {
        head(self.shortest, self.claim, difficulty, self.board) + self.trees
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
            difficulty: self.difficulty,
            fen: format!("{} w - - 0 1", self.board),
            goal: PuzzleGoal::RedWin,
            terms: like.terms,
            verification: CatalogVerification::Verified,
            requires_history: false,
        }
    }

    /// `None` khi cây viết sai dạng. Đúng hay không thì phải qua [`super::verify`].
    pub fn solution(&self, puzzle_id: &Id, version: &Id) -> Option<PuzzleSolution> {
        let lines = self.trees.split('|').map(read_tree);
        Some(PuzzleSolution {
            puzzle_id: puzzle_id.clone(),
            solution_version: version.clone(),
            proof: Proof::Win {
                shortest: self.shortest,
                claim: self.claim,
                lines: lines.collect::<Option<_>>()?,
                rulesets: Ruleset::ALL.to_vec(),
            },
            book_line: Vec::new(),
        })
    }
}

/// Một thế trong sách: `<số ván>`, tên tiếng Việt, tên gốc rồi dòng của [`Packed`], cách nhau
/// bằng dấu tab.
pub struct BookPuzzle<'a> {
    number: u32,
    title: &'a str,
    original_title: &'a str,
    pub packed: Packed<'a>,
}

impl<'a> BookPuzzle<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let mut parts = line.split('\t');
        let puzzle = Self {
            number: parts.next()?.parse().ok()?,
            title: parts.next()?,
            original_title: parts.next()?,
            packed: Packed::parse(parts.next()?)?,
        };
        parts.next().is_none().then_some(puzzle)
    }

    /// Mã theo số ván của sách.
    pub fn entry(&self, source_id: &Id, like: &Entry) -> Entry {
        let number = self.number;
        Entry {
            puzzle_id: Id::try_from(format!("thich-tinh-{number}"))
                .expect("mã sinh ra luôn hợp lệ"),
            title: self.title.to_owned(),
            original_title: self.original_title.to_owned(),
            place: format!("ván {number}"),
            ..self.packed.entry(0, source_id, like)
        }
    }
}

fn head(shortest: u32, claim: Claim, difficulty: Difficulty, board: &str) -> String {
    let claim = match claim {
        Claim::Shortest => "",
        Claim::ShortestChecks => "+",
        Claim::Wins => "*",
    };
    let difficulty = match difficulty {
        Difficulty::Easy => 'e',
        Difficulty::Medium => 'm',
        Difficulty::Hard => 'h',
    };
    format!("{shortest}{claim} {difficulty} {board} ")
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
