//! Kho thế đi kèm ứng dụng: phần công khai và lời giải, đã khớp với nhau.

use std::{
    collections::{HashMap, HashSet},
    sync::OnceLock,
};

use dt_protocol::{
    Id, Move, V1, Winner,
    puzzle::{PuzzleGoal, PuzzleKey, PuzzlePublic, Sha256, SolutionLine, StudyView},
};
use dt_rules::{Color, Position, Terms};
use serde::Serialize;

use super::{
    BookPuzzle, Catalog, CatalogError, Entry, HoldTable, Packed, Proof, PuzzleSolution, Solutions,
    WinNode,
    catalog::{SOLUTIONS_FORMAT, name, rules_move, unmirrored},
    digest,
    proof::board_text,
    verify,
};

/// Số biến tối đa đưa ra để học, phòng thế có cây thắng rất rộng.
const MAX_LINES: usize = 200;
/// Mã nguồn trong `catalog.json` của các thế engine tự đấu ra.
const SELF_PLAY: &str = "tu-dau";
/// Mã nguồn của các thế trong sách.
const BOOK: &str = "thich-tinh-nha-thu";

/// Kho đã kiểm. Host giữ kho này và quyết định ai được đọc phần nào.
pub struct Library {
    version: Id,
    puzzles: Vec<PuzzlePublic>,
    places: HashMap<Id, usize>,
    /// Cùng thứ tự với `puzzles`.
    shelves: Vec<Shelf>,
}

/// Một thế và lời giải của nó. Thế trong tệp gọn chỉ được đọc và kiểm bằng chứng khi có người
/// cần tới, vì kiểm cả nghìn thế thì mở ứng dụng chậm.
struct Shelf {
    entry: Entry,
    packed: Option<(Packed<'static>, Id)>,
    /// `None` khi bằng chứng hỏng.
    answer: OnceLock<Option<Answer>>,
}

impl Shelf {
    fn answer(&self) -> Option<&Answer> {
        let read = || {
            let (packed, version) = self.packed.as_ref()?;
            let solution = packed.solution(&self.entry.puzzle_id, version)?;
            Answer::new(&self.entry, solution).ok()
        };
        self.answer.get_or_init(read).as_ref()
    }
}

struct Answer {
    solution: PuzzleSolution,
    sha256: Sha256,
    lines: Vec<SolutionLine>,
    book_lines: usize,
}

impl Answer {
    /// Kiểm bằng chứng rồi dựng các biến để học.
    fn new(entry: &Entry, solution: PuzzleSolution) -> Result<Self, CatalogError> {
        verify(entry, &solution)?;
        let (start, terms) = (entry.position()?, entry.terms()?);
        let mut lines = Vec::from_iter(book_line(&start, terms, entry.goal, &solution));
        let book_lines = lines.len();
        lines.extend(proven_lines(&start, terms, &solution));
        Ok(Self {
            sha256: digest(&solution),
            lines,
            book_lines,
            solution,
        })
    }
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
    /// Kho nằm trong chính chương trình: các thế soạn tay, các thế trong sách, rồi các thế engine tự
    /// đấu ra.
    pub fn bundled() -> Result<Self, CatalogError> {
        let read = |e: serde_json::Error| CatalogError::Format(e.to_string());
        let catalog: Catalog =
            serde_json::from_str(include_str!("../../puzzles/catalog.json")).map_err(read)?;
        let mut library = Self::new(
            catalog.clone(),
            serde_json::from_str(include_str!("../../puzzles/solutions.json")).map_err(read)?,
        )?;
        let like = catalog.puzzles.first();
        let like = like.ok_or_else(|| CatalogError::Format("kho trống".into()))?;
        let id = |text: &str| Id::try_from(text.to_owned()).expect("mã cố định hợp lệ");
        let (book, own) = (id(BOOK), id(SELF_PLAY));
        library.add_packed(
            &catalog,
            "sách",
            include_str!("../../puzzles/book-solved.txt"),
            |_, line| {
                let puzzle = BookPuzzle::parse(line)?;
                Some((puzzle.entry(&book, like), puzzle.packed))
            },
        )?;
        library.add_packed(
            &catalog,
            "tự đấu",
            include_str!("../../puzzles/self-play.txt"),
            |i, line| {
                let packed = Packed::parse(line)?;
                Some((packed.entry(i + 1, &own, like), packed))
            },
        )?;
        // Chỉ đổi nhãn hiển thị, không đổi Entry, khóa ván hay bằng chứng.
        let titles = super::titles::Titles::load()?;
        for (public, shelf) in library.puzzles.iter_mut().zip(&library.shelves) {
            public.title = titles.display(&shelf.entry);
            public
                .validate()
                .map_err(|why| CatalogError::Format(why.into()))?;
        }
        Ok(library)
    }

    /// Xếp thêm các thế của tệp gọn. Chỉ kiểm mã, bàn cờ và phần công khai, xem [`Shelf`].
    fn add_packed(
        &mut self,
        catalog: &Catalog,
        file: &str,
        text: &'static str,
        read: impl Fn(usize, &'static str) -> Option<(Entry, Packed<'static>)>,
    ) -> Result<(), CatalogError> {
        let version = Id::try_from("solution-1".to_owned()).expect("mã cố định hợp lệ");
        let mut boards: HashSet<_> = self
            .shelves
            .iter()
            .map(|shelf| Ok(unmirrored(shelf.entry.position()?.board())))
            .collect::<Result<_, CatalogError>>()?;
        for (i, line) in text.lines().enumerate() {
            let bad = |why: &str| CatalogError::Format(format!("thế {file} dòng {}: {why}", i + 1));
            let (entry, packed) = read(i, line).ok_or_else(|| bad("sai dạng"))?;
            if !boards.insert(unmirrored(entry.position()?.board())) {
                return Err(bad("trùng bàn cờ với thế khác"));
            }
            let place = self.puzzles.len();
            if self.places.insert(entry.puzzle_id.clone(), place).is_some() {
                return Err(CatalogError::Duplicate(name(&entry.puzzle_id)));
            }
            self.puzzles.push(catalog.public(&entry)?);
            self.shelves.push(Shelf {
                entry,
                packed: Some((packed, version.clone())),
                answer: OnceLock::new(),
            });
        }
        Ok(())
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
        let mut places = HashMap::new();
        let mut shelves = Vec::new();
        for entry in &catalog.puzzles {
            let id = &entry.puzzle_id;
            let solution = found.remove(id).ok_or_else(|| CatalogError::Puzzle {
                id: name(id),
                why: "thiếu lời giải".into(),
            })?;
            let answer = Answer::new(entry, solution)?;
            places.insert(id.clone(), puzzles.len());
            puzzles.push(catalog.public(entry)?);
            shelves.push(Shelf {
                entry: entry.clone(),
                packed: None,
                answer: Some(answer).into(),
            });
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
            places,
            shelves,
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
        let puzzle = &self.puzzles[*self.places.get(&key.puzzle_id)?];
        (puzzle.key == *key).then_some(puzzle)
    }

    fn answer(&self, key: &PuzzleKey) -> Option<&Answer> {
        self.puzzle(key)?;
        self.shelves[*self.places.get(&key.puzzle_id)?].answer()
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

#[cfg(test)]
mod title_tests {
    use super::*;

    #[test]
    fn bundled_vietnamese_titles_preserve_every_puzzle() {
        let catalog: Catalog =
            serde_json::from_str(include_str!("../../puzzles/catalog.json")).unwrap();
        let library = Library::bundled().unwrap();
        let titles = super::super::titles::Titles::load().unwrap();
        let mut known = 0;
        for (actual, shelf) in library.puzzles.iter().zip(&library.shelves) {
            let mut unchanged = catalog.public(&shelf.entry).unwrap();
            if shelf.entry.source_id.as_str() == BOOK && titles.matches_book(&shelf.entry) {
                known += 1;
            }
            if shelf.entry.source_id.as_str() == SELF_PLAY {
                assert!(actual.title.starts_with("Thế luyện tập "));
            }
            assert!(!actual.title.contains('\u{2014}'));
            actual.validate().unwrap();
            unchanged.title = actual.title.clone();
            assert_eq!(&unchanged, actual, "{}", shelf.entry.puzzle_id.as_str());
        }
        assert!(known >= 268, "phải giữ các tên sách đã rà: {known}");
        let title = |id: &str| {
            library
                .puzzles
                .iter()
                .find(|p| p.key.puzzle_id.as_str() == id)
                .unwrap()
                .title
                .as_str()
        };
        assert_eq!(
            title("thich-tinh-31"),
            "Binh quý chuyết tốc (Quý tốc chiến hơn cầu toàn)"
        );
        assert_eq!(
            title("hong-mon-toai-dau"),
            "Hồng Môn toái đẩu (Đập đấu ở Hồng Môn)"
        );
        assert_eq!(title("thich-tinh-28"), "Kế La tịnh chiếu");
        assert_eq!(
            title("thich-tinh-253"),
            "Tệ mã phó đồ (Ngựa gục giữa đường)"
        );
    }
}
