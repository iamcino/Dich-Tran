//! Kho thế: phần công khai, phần lời giải để riêng, và việc kiểm cả hai.

use std::{
    collections::{BTreeSet, HashSet},
    fmt,
};

use dt_protocol::{
    Id, Move, Ruleset, Side, V1,
    puzzle::{
        CatalogVerification, Difficulty, Pace, Provenance, PuzzleCategory, PuzzleGoal, PuzzleKey,
        PuzzlePublic, PuzzleStart, Rights, RuleTerms,
    },
};
use dt_rules::{Board, Color, Position, Terms, Winner};
use serde::{Deserialize, Serialize};

use super::{
    Force, Forcer, Work,
    proof::{HoldTable, ProofError, WinNode, verify_hold, verify_win},
};

/// Dạng tệp kho của đội B. Ra ngoài thì chỉ có [`PuzzlePublic`] của giao ước.
pub const FORMAT: &str = "dt-catalog-1";
/// Dạng tệp lời giải.
pub const SOLUTIONS_FORMAT: &str = "dt-solutions-1";

/// Kho thế như đội B soạn. Lời giải nằm ở tệp khác.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub format: String,
    pub catalog_version: Id,
    pub sources: Vec<Source>,
    pub puzzles: Vec<Entry>,
}

/// Nơi lấy thế và căn cứ để được dùng.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub source_id: Id,
    pub title: String,
    pub original_title: String,
    pub authors: String,
    pub year: i32,
    pub rights: Rights,
    pub rights_basis: String,
    /// Các bản chép đã đối chiếu để lấy vị trí quân.
    pub transcriptions: Vec<String>,
    /// Đã so với ảnh chụp sách gốc chưa.
    pub original_scan_checked: bool,
}

/// Một thế. Bên giải luôn là Đỏ và Đỏ đi trước, theo bản đầu của giao ước.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub puzzle_id: Id,
    pub title: String,
    pub original_title: String,
    pub source_id: Id,
    /// Chỗ trong sách, ví dụ "quyển 2, ván 103".
    pub place: String,
    pub category: PuzzleCategory,
    pub difficulty: Difficulty,
    pub fen: String,
    pub goal: PuzzleGoal,
    pub terms: RuleTerms,
    pub verification: CatalogVerification,
    /// Thế chỉ đúng khi biết các nước trước đó. Hiện chưa nhận loại này.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub requires_history: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solutions {
    pub format: String,
    pub catalog_version: Id,
    pub solutions: Vec<PuzzleSolution>,
}

/// Lời giải của một thế. Chỉ phần kiểm, phần đối chiếu và chế độ Học lời giải được đọc.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PuzzleSolution {
    pub puzzle_id: Id,
    pub solution_version: Id,
    pub proof: Proof,
    /// Biến ghi trong sách, chỉ để đọc. Không phải bằng chứng.
    pub book_line: Vec<Move>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind", deny_unknown_fields)]
pub enum Proof {
    Win {
        /// Số nước của Đỏ khi hai bên đều đi tốt nhất. Xem thêm `claim`.
        shortest: u32,
        /// `shortest` và `lines` đã được chứng minh tới đâu.
        #[serde(default, skip_serializing_if = "Claim::is_shortest")]
        claim: Claim,
        /// Mọi nước đầu đạt `shortest`, mỗi nước một cây đủ nước đáp.
        lines: Vec<WinNode>,
        /// Các bộ luật mà cây thắng đã được kiểm.
        rulesets: Vec<Ruleset>,
    },
    Draw {
        /// Đỏ không thua.
        red: HoldTable,
        /// Đen không thua, nên hòa là kết quả tốt nhất của Đỏ.
        black: HoldTable,
    },
}

/// Điều đã chứng minh về số nước của một thế thắng. Cây thắng thì luôn đủ mọi nước đáp.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Claim {
    /// Đã vét cạn: không có cách nào nhanh hơn, và `lines` kể đủ mọi nước đầu nhanh nhất.
    #[default]
    Shortest,
    /// Như trên, nhưng chỉ xét các đường mà nước nào của Đỏ cũng chiếu.
    ShortestChecks,
    /// Chỉ chứng minh là thắng, theo một cách, xem [`super::Guide`].
    Wins,
}

impl Claim {
    pub fn is_shortest(&self) -> bool {
        *self == Self::Shortest
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CatalogError {
    Format(String),
    /// Lời giải soạn cho một bản kho khác.
    Version {
        catalog: String,
        solutions: String,
    },
    Duplicate(String),
    Source {
        id: String,
        why: &'static str,
    },
    Puzzle {
        id: String,
        why: String,
    },
    Proof {
        id: String,
        error: ProofError,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format(format) => write!(f, "không đọc được dạng {format:?}"),
            Self::Version { catalog, solutions } => {
                write!(f, "kho là bản {catalog} mà lời giải của bản {solutions}")
            }
            Self::Duplicate(id) => write!(f, "{id}: bị trùng"),
            Self::Source { id, why } => write!(f, "nguồn {id}: {why}"),
            Self::Puzzle { id, why } => write!(f, "{id}: {why}"),
            Self::Proof { id, error } => write!(f, "{id}: bằng chứng sai, {error}"),
        }
    }
}

impl std::error::Error for CatalogError {}

pub(super) fn name(id: &Id) -> String {
    id.as_str().to_owned()
}

fn puzzle_error(id: &Id, why: impl Into<String>) -> CatalogError {
    CatalogError::Puzzle {
        id: name(id),
        why: why.into(),
    }
}

/// Luật của ván theo giao ước. `None` khi bản này chưa có `rule_edition` đó.
pub fn rules_terms(terms: RuleTerms) -> Option<Terms> {
    let terms = Terms {
        ruleset: match terms.ruleset {
            Ruleset::CasualV1 => dt_rules::Ruleset::CasualV1,
            Ruleset::Wxf2018 => dt_rules::Ruleset::Wxf2018,
            Ruleset::Cxa2020 => dt_rules::Ruleset::Cxa2020,
        },
        pace: match terms.pace {
            Pace::Standard => dt_rules::Pace::Standard,
            Pace::Rapid => dt_rules::Pace::Rapid,
        },
        edition: terms.rule_edition.get(),
    };
    terms.is_supported().then_some(terms)
}

impl Entry {
    pub fn terms(&self) -> Result<Terms, CatalogError> {
        rules_terms(self.terms)
            .ok_or_else(|| puzzle_error(&self.puzzle_id, "bản cài luật chưa hỗ trợ"))
    }

    /// Kiểm thế theo luật rồi trả bàn cờ. Từ chối thế cần lịch sử mà chỉ có FEN.
    pub fn position(&self) -> Result<Position, CatalogError> {
        let fail = |why: &str| puzzle_error(&self.puzzle_id, why);
        if self.requires_history {
            return Err(fail("cần lịch sử ván, FEN không đủ"));
        }
        let pos = Position::from_fen(&self.fen).map_err(|e| fail(&e.to_string()))?;
        // `from_fen` bỏ qua số lượt không bắt quân, nên phải báo thay vì âm thầm làm mất.
        if let Some(quiet) = self.fen.split_whitespace().nth(4)
            && quiet != "0"
        {
            return Err(fail("FEN có số lượt không bắt quân, cần lịch sử ván"));
        }
        if pos.turn() != Color::Red {
            return Err(fail("Đỏ phải đi trước"));
        }
        if pos.outcome_under(self.terms()?).is_some() {
            return Err(fail("ván đã kết thúc ngay ở thế gốc"));
        }
        Ok(pos)
    }
}

impl Catalog {
    pub fn entry(&self, id: &Id) -> Option<&Entry> {
        self.puzzles.iter().find(|entry| entry.puzzle_id == *id)
    }

    /// Phần công khai theo giao ước, cho thư viện và chế độ Tự giải.
    pub fn public(&self, entry: &Entry) -> Result<PuzzlePublic, CatalogError> {
        let fail = |why: &str| puzzle_error(&entry.puzzle_id, why);
        let source = self
            .sources
            .iter()
            .find(|source| source.source_id == entry.source_id)
            .ok_or_else(|| fail("nguồn không có trong kho"))?;
        let pos = entry.position()?;
        let public = PuzzlePublic {
            v: V1,
            key: PuzzleKey {
                puzzle_id: entry.puzzle_id.clone(),
                catalog_version: self.catalog_version.clone(),
            },
            title: entry.title.clone(),
            provenance: Provenance {
                source_ref: Id::try_from(format!(
                    "{} ({}), {}",
                    source.title, source.year, entry.place
                ))
                .map_err(fail)?,
                rights: source.rights,
                rights_ref: source.source_id.clone(),
            },
            category: entry.category,
            difficulty: entry.difficulty,
            start: PuzzleStart::Fresh {
                board: pos.board().to_vec().try_into().map_err(fail)?,
                turn: Side::Red,
            },
            solver_side: Side::Red,
            goal: entry.goal,
            terms: entry.terms,
            verification: entry.verification,
        };
        public.validate().map_err(fail)?;
        Ok(public)
    }

    /// Kiểm nguồn, quyền, mã và thế cờ. Không cần lời giải.
    pub fn validate(&self) -> Result<(), CatalogError> {
        if self.format != FORMAT {
            return Err(CatalogError::Format(self.format.clone()));
        }
        let mut sources = HashSet::new();
        for source in &self.sources {
            let id = &source.source_id;
            let fail = |why| Err(CatalogError::Source { id: name(id), why });
            if source.rights_basis.trim().is_empty() {
                return fail("thiếu căn cứ quyền sử dụng");
            }
            if source.rights != Rights::ProjectOriginal && source.transcriptions.is_empty() {
                return fail("thiếu bản chép để đối chiếu");
            }
            if !sources.insert(id) {
                return Err(CatalogError::Duplicate(name(id)));
            }
        }
        let mut ids = HashSet::new();
        let mut boards = HashSet::new();
        for entry in &self.puzzles {
            let id = &entry.puzzle_id;
            let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            if !id.as_str().chars().all(plain) {
                return Err(puzzle_error(id, "mã chỉ gồm a-z, 0-9 và dấu gạch"));
            }
            if !ids.insert(id) {
                return Err(CatalogError::Duplicate(name(id)));
            }
            self.public(entry)?;
            // Thế soi gương là cùng một bài.
            let board = unmirrored(entry.position()?.board());
            if !boards.insert((entry.goal == PuzzleGoal::Draw, board)) {
                return Err(puzzle_error(id, "trùng bàn cờ với thế khác"));
            }
        }
        Ok(())
    }
}

pub(super) fn unmirrored(board: &Board) -> Board {
    let mut mirror = *board;
    mirror.chunks_mut(9).for_each(<[i8]>::reverse);
    mirror.min(*board)
}

/// Kiểm lời giải bằng luật, không dùng bộ giải: cây thắng đủ nước đáp, bảng giữ khép kín.
///
/// Điều duy nhất chưa kiểm ở đây là "không thể nhanh hơn", xem [`verify_shortest`].
pub fn verify(entry: &Entry, solution: &PuzzleSolution) -> Result<(), CatalogError> {
    let id = &entry.puzzle_id;
    let fail = |why: &str| Err(puzzle_error(id, why));
    let proof = |error| CatalogError::Proof {
        id: name(id),
        error,
    };
    if solution.puzzle_id != *id {
        return fail("lời giải của thế khác");
    }
    let pos = entry.position()?;
    let terms = entry.terms()?;
    match (&solution.proof, entry.goal) {
        (
            Proof::Win {
                shortest,
                lines,
                rulesets,
                ..
            },
            PuzzleGoal::RedWin,
        ) => {
            if !rulesets.contains(&entry.terms.ruleset) {
                return fail("chưa kiểm theo bộ luật của chính thế này");
            }
            let first: BTreeSet<&str> = lines.iter().map(|line| line.mv.as_str()).collect();
            if first.is_empty() || first.len() != lines.len() {
                return fail("thiếu hoặc trùng nước đầu");
            }
            for &ruleset in rulesets {
                let terms = RuleTerms {
                    ruleset,
                    ..entry.terms
                };
                let Some(terms) = rules_terms(terms) else {
                    return fail("bản cài luật chưa hỗ trợ");
                };
                for line in lines {
                    let win = verify_win(&pos, terms, line).map_err(proof)?;
                    if win.moves != *shortest {
                        return fail("độ dài cây khác với số nước đã ghi");
                    }
                }
            }
        }
        (Proof::Draw { red, black }, PuzzleGoal::Draw) => {
            for (side, table) in [(Color::Red, red), (Color::Black, black)] {
                let used = verify_hold(&pos, terms, side, table).map_err(proof)?;
                if used != table.len() {
                    return fail("bảng giữ có thế không bao giờ gặp");
                }
            }
        }
        _ => return fail("lời giải khác mục tiêu"),
    }
    let mut book = pos;
    for &mv in &solution.book_line {
        if book.try_make(rules_move(mv)).is_err() {
            return fail("biến trong sách có nước không hợp lệ");
        }
    }
    let won = book.outcome_under(terms).map(|end| end.winner) == Some(Winner::Red);
    if entry.goal == PuzzleGoal::RedWin && !solution.book_line.is_empty() && !won {
        return fail("biến trong sách chưa thắng");
    }
    Ok(())
}

/// Vét cạn lại: không có đường nhanh hơn `shortest`, và `lines` kể đủ mọi nước đầu đạt được nó.
/// Với [`Claim::ShortestChecks`] thì chỉ vét các đường chiếu liên tục.
/// `None` khi hết ngân sách. Thế hòa và [`Claim::Wins`] không có gì để kiểm ở đây.
pub fn verify_shortest(entry: &Entry, solution: &PuzzleSolution, work: &mut Work) -> Option<bool> {
    let Proof::Win {
        shortest,
        claim,
        lines,
        ..
    } = &solution.proof
    else {
        return Some(true);
    };
    let pos = entry.position().ok()?;
    let mut forcer = match claim {
        Claim::Shortest => Forcer::new(pos.turn(), work),
        Claim::ShortestChecks => Forcer::checking(pos.turn(), work),
        Claim::Wins => return Some(true),
    };
    let mut best = BTreeSet::new();
    for (mv, force) in forcer.moves(&pos, *shortest) {
        match force {
            Force::Win(n) if n < *shortest => return Some(false),
            Force::Win(_) => {
                best.insert(mv.to_string());
            }
            Force::NoneWithin(_) => {}
            Force::Unknown { .. } => return None,
        }
    }
    Some(best == lines.iter().map(|line| line.mv.clone()).collect())
}

pub(crate) fn rules_move(mv: Move) -> dt_rules::Move {
    dt_rules::Move::new(mv.from().index() as u8, mv.to().index() as u8)
        .expect("ô của giao ước luôn trong bàn")
}
