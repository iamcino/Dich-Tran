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
//! Nhiều lối đi về cùng một thế, nên một nhánh đã viết rồi thì lần sau chỉ ghi `=<số>`. Số đếm từ
//! 0, theo thứ tự các nhánh có ngoặc viết xong trong dòng. Cây đọc ra vẫn đủ như viết liền.
//!
//! Thế trong sách có thêm ba cột ở trước, xem [`BookPuzzle`].

use std::collections::HashMap;

use dt_protocol::{
    Id, Ruleset,
    puzzle::{CatalogVerification, Difficulty, PuzzleCategory, PuzzleGoal},
};

use super::{AGAIN, Claim, Entry, Proof, PuzzleSolution, WinNode};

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
        let mut seen = HashMap::new();
        for (i, tree) in trees.iter().enumerate() {
            if i > 0 {
                text.push('|');
            }
            write_tree(tree, &mut text, &mut seen);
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

    /// Các cây thắng, mỗi nước đầu một cây.
    pub fn win_trees(&self) -> Option<Vec<WinNode>> {
        let mut seen = Vec::new();
        let trees = self.trees.split('|');
        trees.map(|tree| read_tree(tree, &mut seen)).collect()
    }

    /// `None` khi cây viết sai dạng. Đúng hay không thì phải qua [`super::verify`].
    pub fn solution(&self, puzzle_id: &Id, version: &Id) -> Option<PuzzleSolution> {
        Some(PuzzleSolution {
            puzzle_id: puzzle_id.clone(),
            solution_version: version.clone(),
            proof: Proof::Win {
                shortest: self.shortest,
                claim: self.claim,
                lines: self.win_trees()?,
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

/// Trả về nhánh viết liền, để nhận ra lần gặp sau.
fn write_tree(node: &WinNode, text: &mut String, seen: &mut HashMap<String, usize>) -> String {
    let start = text.len();
    text.push_str(&node.mv);
    let mut whole = node.mv.clone();
    if node.replies.is_empty() {
        return whole;
    }
    let before = seen.len();
    for (i, (reply, next)) in node.replies.iter().enumerate() {
        let open = if i == 0 { '(' } else { ',' };
        text.push(open);
        text.push_str(reply);
        whole.push(open);
        whole.push_str(reply);
        whole += &write_tree(next, text, seen);
    }
    text.push(')');
    whole.push(')');
    match seen.get(&whole) {
        // Cả nhánh đã có thì mọi nhánh con cũng đã có, nên không có số nào bị bỏ phí.
        Some(index) => {
            debug_assert_eq!(seen.len(), before);
            text.truncate(start);
            text.push('=');
            text.push_str(&index.to_string());
        }
        None => {
            seen.insert(whole.clone(), seen.len());
        }
    }
    whole
}

fn read_tree(text: &str, seen: &mut Vec<WinNode>) -> Option<WinNode> {
    let mut rest = text;
    let node = read_node(&mut rest, seen)?;
    rest.is_empty().then_some(node)
}

fn read_node(rest: &mut &str, seen: &mut Vec<WinNode>) -> Option<WinNode> {
    if let Some(after) = rest.strip_prefix(AGAIN) {
        let end = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        let (index, after) = after.split_at(end);
        *rest = after;
        if index.is_empty() {
            // Trở lại thế đã qua, chỉ có trong `book-rules.txt`.
            return Some(WinNode {
                mv: AGAIN.to_owned(),
                replies: Default::default(),
            });
        }
        return seen.get(index.parse::<usize>().ok()?).cloned();
    }
    let mut node = WinNode {
        mv: read_move(rest)?,
        replies: Default::default(),
    };
    if let Some(after) = rest.strip_prefix('(') {
        *rest = after;
        loop {
            let reply = read_move(rest)?;
            node.replies.insert(reply, read_node(rest, seen)?);
            let end = rest.chars().next()?;
            *rest = &rest[end.len_utf8()..];
            match end {
                ',' => {}
                ')' => break,
                _ => return None,
            }
        }
        seen.push(node.clone());
    }
    Some(node)
}

fn read_move(rest: &mut &str) -> Option<String> {
    let (mv, after) = rest.split_at_checked(4)?;
    *rest = after;
    Some(mv.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_branch_is_written_once_and_read_back_whole() {
        let whole = "a0a1(b0b1c0c1(d0d1e0e1),b0b2c0c1(d0d1e0e1),b0b3c0c2(d0d1e0e1,d0d2e0e2))";
        let mut seen = Vec::new();
        let tree = read_tree(whole, &mut seen).unwrap();
        let mut short = String::new();
        assert_eq!(write_tree(&tree, &mut short, &mut HashMap::new()), whole);
        assert_eq!(
            short,
            "a0a1(b0b1c0c1(d0d1e0e1),b0b2=0,b0b3c0c2(d0d1e0e1,d0d2e0e2))"
        );
        assert_eq!(read_tree(&short, &mut Vec::new()), Some(tree));
        assert_eq!(read_tree("a0a1(b0b1=0)", &mut Vec::new()), None);
    }

    #[test]
    fn a_return_to_an_earlier_position_is_not_taken_for_a_repeated_branch() {
        let whole = "a0a1(b0b1a1a0(b1b0=,b1b2c0c1),b0b2a1a0(b1b0=,b1b2c0c1))";
        let tree = read_tree(whole, &mut Vec::new()).unwrap();
        assert!(super::super::needs_ruling(&tree));
        let mut short = String::new();
        write_tree(&tree, &mut short, &mut HashMap::new());
        assert_eq!(short, "a0a1(b0b1a1a0(b1b0=,b1b2c0c1),b0b2=0)");
        assert_eq!(read_tree(&short, &mut Vec::new()), Some(tree));
    }
}
