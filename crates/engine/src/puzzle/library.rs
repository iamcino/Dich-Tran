//! Kho thế đi kèm ứng dụng: phần công khai và lời giải, đã khớp với nhau.

use std::collections::HashMap;

use dt_protocol::{
    Id, Move, V1, Winner,
    puzzle::{PuzzleGoal, PuzzleKey, PuzzlePublic, Sha256, SolutionLine, StudyView},
};
use dt_rules::{Color, Position, Terms};
use serde::Serialize;

use super::{
    Catalog, CatalogError, HoldTable, Proof, PuzzleSolution, Solutions, WinNode,
    catalog::{SOLUTIONS_FORMAT, name, rules_move},
    digest,
    proof::board_text,
    verify,
};

/// Số biến tối đa đưa ra để học, phòng thế có cây thắng rất rộng.
const MAX_LINES: usize = 200;

/// Kho đã kiểm. Host giữ kho này và quyết định ai được đọc phần nào.
pub struct Library {
    version: Id,
    puzzles: Vec<PuzzlePublic>,
    answers: HashMap<Id, Answer>,
}

struct Answer {
    solution: PuzzleSolution,
    sha256: Sha256,
    lines: Vec<SolutionLine>,
    book_lines: usize,
}

/// Nội dung của chế độ Học lời giải.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Study {
    pub view: StudyView,
    /// Chừng này dòng đầu của `view.lines` là biến in trong sách, còn lại là phương án đã chứng
    /// minh. Giao ước chưa có chỗ ghi nguồn của từng dòng. Một biến có thể nằm ở cả hai phần.
    pub book_lines: usize,
}

impl Library {
    /// Kho nằm trong chính chương trình.
    pub fn bundled() -> Result<Self, CatalogError> {
        let read = |e: serde_json::Error| CatalogError::Format(e.to_string());
        Self::new(
            serde_json::from_str(include_str!("../../puzzles/catalog.json")).map_err(read)?,
            serde_json::from_str(include_str!("../../puzzles/solutions.json")).map_err(read)?,
        )
    }

    /// Kiểm nguồn, thế cờ và bằng chứng của mọi thế. Không vét lại số nước ít nhất, việc đó
    /// chạy lâu hơn và do `cino-puzzle check` làm khi soạn kho.
    pub fn new(catalog: Catalog, solutions: Solutions) -> Result<Self, CatalogError> {
        catalog.validate()?;
        if solutions.format != SOLUTIONS_FORMAT {
            return Err(CatalogError::Format(solutions.format));
        }
        if solutions.catalog_version != catalog.catalog_version {
            return Err(CatalogError::Version {
                catalog: name(&catalog.catalog_version),
                solutions: name(&solutions.catalog_version),
            });
        }
        let mut found = HashMap::new();
        for solution in solutions.solutions {
            let id = solution.puzzle_id.clone();
            if found.insert(id.clone(), solution).is_some() {
                return Err(CatalogError::Duplicate(name(&id)));
            }
        }
        let mut puzzles = Vec::new();
        let mut answers = HashMap::new();
        for entry in &catalog.puzzles {
            let id = &entry.puzzle_id;
            let solution = found.remove(id).ok_or_else(|| CatalogError::Puzzle {
                id: name(id),
                why: "thiếu lời giải".into(),
            })?;
            verify(entry, &solution)?;
            let (start, terms) = (entry.position()?, entry.terms()?);
            let mut lines = Vec::from_iter(book_line(&start, terms, entry.goal, &solution));
            let book_lines = lines.len();
            lines.extend(proven_lines(&start, terms, &solution));
            let answer = Answer {
                sha256: digest(&solution),
                lines,
                book_lines,
                solution,
            };
            puzzles.push(catalog.public(entry)?);
            answers.insert(id.clone(), answer);
        }
        if let Some(id) = found.keys().next() {
            return Err(CatalogError::Puzzle {
                id: name(id),
                why: "có lời giải nhưng không có trong kho".into(),
            });
        }
        Ok(Self {
            version: catalog.catalog_version,
            puzzles,
            answers,
        })
    }

    pub fn version(&self) -> &Id {
        &self.version
    }

    /// Phần công khai, không có gì của lời giải.
    pub fn puzzles(&self) -> &[PuzzlePublic] {
        &self.puzzles
    }

    pub fn puzzle(&self, key: &PuzzleKey) -> Option<&PuzzlePublic> {
        self.puzzles.iter().find(|puzzle| puzzle.key == *key)
    }

    fn answer(&self, key: &PuzzleKey) -> Option<&Answer> {
        self.answers
            .get(&key.puzzle_id)
            .filter(|_| key.catalog_version == self.version)
    }

    /// Lời giải, chỉ để đối chiếu sau khi bộ giải đã tự tìm.
    pub fn solution(&self, key: &PuzzleKey) -> Option<&PuzzleSolution> {
        self.answer(key).map(|answer| &answer.solution)
    }

    /// Lời giải để học. Nơi gọi phải kiểm quyền xem trước.
    pub fn study(&self, key: &PuzzleKey, attempt_id: &Id, attempt_rev: u64) -> Option<Study> {
        let answer = self.answer(key)?;
        let view = StudyView {
            v: V1,
            puzzle: key.clone(),
            attempt_id: attempt_id.clone(),
            attempt_rev,
            solution_version: answer.solution.solution_version.clone(),
            solution_sha256: answer.sha256.clone(),
            lines: answer.lines.clone(),
        };
        Some(Study {
            view,
            book_lines: answer.book_lines,
        })
    }
}

/// Biến in trong sách, nếu có. Sách có thể chỉ in vài nước đầu, khi đó ghi rõ là chưa hết.
fn book_line(
    start: &Position,
    terms: Terms,
    goal: PuzzleGoal,
    solution: &PuzzleSolution,
) -> Option<SolutionLine> {
    let moves = solution.book_line.clone();
    if moves.is_empty() {
        return None;
    }
    let (winner, explanation) = match winner_after(start, terms, &moves) {
        Some(winner) => (winner, "Biến in trong sách.".to_owned()),
        // Kết quả của cả thế, do phần chứng minh bên dưới cho biết.
        None => (
            match goal {
                PuzzleGoal::RedWin => Winner::Red,
                PuzzleGoal::Draw => Winner::Draw,
            },
            format!(
                "Sách chỉ in {} nước đầu, chưa phải cả lời giải.",
                moves.len()
            ),
        ),
    };
    Some(SolutionLine {
        moves,
        winner,
        explanation,
    })
}

/// Phương án đã chứng minh, đều đi thử bằng luật tới hết ván.
///
/// Thế thắng: mọi nhánh của cây thắng, tới [`MAX_LINES`]. Thế hòa: một biến mà cả hai bên cùng
/// theo bảng giữ của mình.
fn proven_lines(start: &Position, terms: Terms, solution: &PuzzleSolution) -> Vec<SolutionLine> {
    let line = |moves: Vec<Move>, explanation: String| {
        winner_after(start, terms, &moves).map(|winner| SolutionLine {
            moves,
            winner,
            explanation,
        })
    };
    match &solution.proof {
        Proof::Win { lines: trees, .. } => {
            let mut all = Vec::new();
            for tree in trees {
                branches(tree, &mut Vec::new(), &mut all);
            }
            let explain = |moves: &Vec<&str>| {
                let count = moves.len().div_ceil(2);
                line(
                    wire(moves),
                    format!("Đã chứng minh: Đỏ thắng sau {count} nước."),
                )
            };
            all.iter().take(MAX_LINES).filter_map(explain).collect()
        }
        Proof::Draw { red, black } => Vec::from_iter(line(
            both_hold(start, terms, red, black),
            "Đã chứng minh: hai bên đều đi những nước không thua, nên ván hòa.".to_owned(),
        )),
    }
}

/// Mọi đường từ gốc tới lúc Đen hết nước.
fn branches<'a>(node: &'a WinNode, path: &mut Vec<&'a str>, out: &mut Vec<Vec<&'a str>>) {
    path.push(&node.mv);
    if node.replies.is_empty() {
        out.push(path.clone());
    }
    for (reply, next) in &node.replies {
        path.push(reply);
        branches(next, path, out);
        path.pop();
    }
    path.pop();
}

fn both_hold(start: &Position, terms: Terms, red: &HoldTable, black: &HoldTable) -> Vec<Move> {
    let mut pos = start.clone();
    let mut moves = Vec::new();
    while pos.outcome_under(terms).is_none() {
        let table = if pos.turn() == Color::Red { red } else { black };
        let Some(mv) = table.get(&board_text(pos.board())) else {
            break;
        };
        if pos.try_make(rules_move(wire(&[mv])[0])).is_err() {
            break;
        }
        moves.push(mv.as_str());
    }
    wire(&moves)
}

/// `verify` đã nhận các nước này nên chữ luôn đúng dạng.
fn wire(moves: &[&str]) -> Vec<Move> {
    let parse = |mv: &&str| mv.parse().expect("nước trong bằng chứng đã kiểm");
    moves.iter().map(parse).collect()
}

/// Kết quả theo luật khi đi hết `moves`. `None` khi ván chưa hết ở đó.
fn winner_after(start: &Position, terms: Terms, moves: &[Move]) -> Option<Winner> {
    let mut pos = start.clone();
    for &mv in moves {
        pos.try_make(rules_move(mv)).ok()?;
    }
    Some(match pos.outcome_under(terms)?.winner {
        dt_rules::Winner::Red => Winner::Red,
        dt_rules::Winner::Black => Winner::Black,
        dt_rules::Winner::Draw => Winner::Draw,
    })
}
