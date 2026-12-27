//! Lượt giải thế: hàng riêng nằm cạnh ván, luôn ghi cùng giao dịch với ván.

use dt_protocol::{
    puzzle::{AttemptMode, AttemptPhase, HintLevel, PuzzleGoal, PuzzleKey},
    Id, Receipt,
};
use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::{insert_commit, insert_match, sql_rev, Commit, Error, NewMatch, Result, Store};

/// Phần của lượt giải nằm ngoài ván. Bàn cờ, luật và kết quả lấy từ ván `match_id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attempt {
    pub attempt_id: Id,
    pub match_id: Id,
    pub profile_id: Id,
    pub puzzle: PuzzleKey,
    pub goal: PuzzleGoal,
    pub rev: u64,
    pub mode: AttemptMode,
    pub phase: AttemptPhase,
    pub highest_hint: HintLevel,
    pub solution_seen: bool,
}

/// Lượt giải kèm giờ ghi, cho danh sách.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptRow {
    pub attempt: Attempt,
    pub created_ms: i64,
    pub updated_ms: i64,
}

/// Lệnh về lượt giải đã trả lời, giữ lại để nhận ra khi bị gửi lại.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptReceipt {
    /// Mã lượt giải mà lệnh nhắm tới, `None` với lệnh bắt đầu.
    pub scope: Option<Id>,
    pub identity: Id,
    /// Nguyên văn lệnh dạng JSON.
    pub command: String,
    pub receipt: Receipt,
    /// Lượt giải mà lệnh tạo ra hoặc thay đổi.
    pub attempt_id: Id,
}

/// Một lần ghi. Mọi phần vào cùng một giao dịch, theo thứ tự khai báo.
#[derive(Default)]
pub struct AttemptWrite<'a> {
    /// Thay đổi của ván thuộc lượt giải đang có.
    pub commit: Option<Commit<'a>>,
    /// Trạng thái mới của lượt giải đang có. `rev` phải hơn rev trong tệp đúng một.
    pub update: Option<&'a Attempt>,
    /// Lượt giải mới cùng ván của nó. `solution_seen` trong tệp do kho này điền,
    /// xem [`Store::solution_seen`].
    pub create: Option<(NewMatch<'a>, &'a Attempt)>,
    /// Ghi rằng người của `update` đã xem lời giải. Mọi lượt đang giải dở khác của cùng
    /// người, cùng thế cũng nhận dấu này.
    pub reveal: bool,
    pub answered: Option<&'a AttemptReceipt>,
    pub at_ms: i64,
}

/// Chữ của một giá trị enum, đúng như trên dây.
macro_rules! text {
    ($value:expr) => {
        serde_json::from_value::<String>(serde_json::to_value($value)?)?
    };
}

/// Đọc lại chữ do [`text!`] ghi, hoặc một `Id`.
macro_rules! parse {
    ($text:expr) => {
        serde_json::from_value(serde_json::Value::String($text))?
    };
}

const COLUMNS: &str = "attempt_id, match_id, profile_id, puzzle_id, catalog_version, goal, rev, \
                       mode, phase, highest_hint, solution_seen, created_ms, updated_ms";

impl Store {
    pub fn write_attempt(&mut self, write: &AttemptWrite) -> Result<()> {
        let at_ms = write.at_ms;
        let tx = self.write()?;
        if let Some(commit) = &write.commit {
            insert_commit(&tx, commit)?;
        }
        if let Some(attempt) = write.update {
            update(&tx, attempt, at_ms)?;
            if write.reveal {
                reveal(&tx, attempt, at_ms)?;
            }
        }
        if let Some((new, attempt)) = &write.create {
            insert_match(&tx, new, at_ms)?;
            insert(&tx, attempt, at_ms)?;
        }
        if let Some(answered) = write.answered {
            insert_receipt(&tx, answered)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn attempt(&self, attempt_id: &Id) -> Result<Option<Attempt>> {
        self.attempt_where("attempt_id = ?1", attempt_id)
    }

    /// Lượt giải mà ván này thuộc về.
    pub fn attempt_of_match(&self, match_id: &Id) -> Result<Option<Attempt>> {
        self.attempt_where("match_id = ?1", match_id)
    }

    fn attempt_where(&self, filter: &str, id: &Id) -> Result<Option<Attempt>> {
        let sql = format!("SELECT {COLUMNS} FROM attempts WHERE {filter}");
        let row = self
            .conn
            .query_row(&sql, [id.as_str()], |row| Ok(read(row)))
            .optional()?;
        Ok(row.transpose()?.map(|row| row.attempt))
    }

    /// Mọi lượt giải của một người, lượt vừa đổi đứng trước.
    pub fn attempts(&self, profile_id: &Id) -> Result<Vec<AttemptRow>> {
        let sql = format!(
            "SELECT {COLUMNS} FROM attempts WHERE profile_id = ?1
             ORDER BY updated_ms DESC, attempt_id"
        );
        self.conn
            .prepare(&sql)?
            .query_map([profile_id.as_str()], |row| Ok(read(row)))?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .collect()
    }

    /// Người này đã từng xem lời giải của thế này chưa.
    pub fn solution_seen(&self, profile_id: &Id, puzzle: &PuzzleKey) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM solutions_seen
             WHERE profile_id = ?1 AND puzzle_id = ?2 AND catalog_version = ?3)",
            key(profile_id, puzzle),
            |row| row.get(0),
        )?)
    }

    pub fn attempt_receipt(
        &self,
        scope: Option<&Id>,
        identity: &Id,
        request_id: &Id,
    ) -> Result<Option<AttemptReceipt>> {
        let row: Option<(String, String, String)> = self
            .conn
            .query_row(
                "SELECT command, receipt, attempt_id FROM attempt_receipts
                 WHERE scope = ?1 AND identity = ?2 AND request_id = ?3",
                [scope_text(scope), identity.as_str(), request_id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        row.map(|(command, receipt, attempt_id)| {
            Ok(AttemptReceipt {
                scope: scope.cloned(),
                identity: identity.clone(),
                command,
                receipt: serde_json::from_str(&receipt)?,
                attempt_id: parse!(attempt_id),
            })
        })
        .transpose()
    }

    /// Giữ báo cáo đánh giá mới nhất của lượt giải, thay báo cáo cũ.
    pub fn save_report(&mut self, attempt_id: &Id, report: &str, at_ms: i64) -> Result<()> {
        self.conn.execute(
            "INSERT INTO attempt_reports (attempt_id, report, at_ms) VALUES (?1, ?2, ?3)
             ON CONFLICT (attempt_id) DO UPDATE SET report = ?2, at_ms = ?3",
            params![attempt_id.as_str(), report, at_ms],
        )?;
        Ok(())
    }

    pub fn report(&self, attempt_id: &Id) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT report FROM attempt_reports WHERE attempt_id = ?1",
                [attempt_id.as_str()],
                |row| row.get(0),
            )
            .optional()?)
    }
}

fn insert(conn: &Connection, attempt: &Attempt, at_ms: i64) -> Result<()> {
    conn.execute(
        &format!(
            "INSERT INTO attempts ({COLUMNS})
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)"
        ),
        params![
            attempt.attempt_id.as_str(),
            attempt.match_id.as_str(),
            attempt.profile_id.as_str(),
            attempt.puzzle.puzzle_id.as_str(),
            attempt.puzzle.catalog_version.as_str(),
            text!(&attempt.goal),
            sql_rev(attempt.rev),
            text!(&attempt.mode),
            text!(&attempt.phase),
            text!(&attempt.highest_hint),
            attempt.solution_seen,
            at_ms
        ],
    )?;
    Ok(())
}

pub(crate) fn update(conn: &Connection, attempt: &Attempt, at_ms: i64) -> Result<()> {
    let updated = conn.execute(
        "UPDATE attempts SET rev = ?2, mode = ?3, phase = ?4, highest_hint = ?5,
             solution_seen = ?6, updated_ms = ?7
         WHERE attempt_id = ?1 AND rev = ?2 - 1",
        params![
            attempt.attempt_id.as_str(),
            sql_rev(attempt.rev),
            text!(&attempt.mode),
            text!(&attempt.phase),
            text!(&attempt.highest_hint),
            attempt.solution_seen,
            at_ms
        ],
    )?;
    if updated == 0 {
        return Err(Error::Conflict);
    }
    Ok(())
}

fn reveal(conn: &Connection, attempt: &Attempt, at_ms: i64) -> Result<()> {
    let [profile_id, puzzle_id, catalog_version] = key(&attempt.profile_id, &attempt.puzzle);
    conn.execute(
        "INSERT INTO solutions_seen (profile_id, puzzle_id, catalog_version, seen_ms)
         VALUES (?1, ?2, ?3, ?4) ON CONFLICT DO NOTHING",
        params![profile_id, puzzle_id, catalog_version, at_ms],
    )?;
    // Lượt đã nộp hoặc đã xong thì nước đi có trước khi xem, nên giữ nguyên.
    conn.execute(
        "UPDATE attempts SET solution_seen = 1, rev = rev + 1, updated_ms = ?4
         WHERE profile_id = ?1 AND puzzle_id = ?2 AND catalog_version = ?3
             AND phase = 'active' AND solution_seen = 0",
        params![profile_id, puzzle_id, catalog_version, at_ms],
    )?;
    Ok(())
}

fn insert_receipt(conn: &Connection, answered: &AttemptReceipt) -> Result<()> {
    conn.execute(
        "INSERT INTO attempt_receipts (scope, identity, request_id, command, receipt, attempt_id)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            scope_text(answered.scope.as_ref()),
            answered.identity.as_str(),
            answered.receipt.request_id.as_str(),
            answered.command,
            serde_json::to_string(&answered.receipt)?,
            answered.attempt_id.as_str()
        ],
    )?;
    Ok(())
}

/// `Id` không bao giờ rỗng, nên chuỗi rỗng chỉ dành cho lệnh bắt đầu.
fn scope_text(scope: Option<&Id>) -> &str {
    scope.map_or("", Id::as_str)
}

fn key<'a>(profile_id: &'a Id, puzzle: &'a PuzzleKey) -> [&'a str; 3] {
    [
        profile_id.as_str(),
        puzzle.puzzle_id.as_str(),
        puzzle.catalog_version.as_str(),
    ]
}

fn read(row: &Row) -> Result<AttemptRow> {
    Ok(AttemptRow {
        attempt: Attempt {
            attempt_id: parse!(row.get(0)?),
            match_id: parse!(row.get(1)?),
            profile_id: parse!(row.get(2)?),
            puzzle: PuzzleKey {
                puzzle_id: parse!(row.get(3)?),
                catalog_version: parse!(row.get(4)?),
            },
            goal: parse!(row.get(5)?),
            rev: row.get::<_, i64>(6)?.unsigned_abs(),
            mode: parse!(row.get(7)?),
            phase: parse!(row.get(8)?),
            highest_hint: parse!(row.get(9)?),
            solution_seen: row.get(10)?,
        },
        created_ms: row.get(11)?,
        updated_ms: row.get(12)?,
    })
}
