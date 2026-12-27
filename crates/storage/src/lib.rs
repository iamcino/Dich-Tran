//! Lưu ván đấu bằng SQLite. Không biết luật cờ và không tự cấp `rev`.
//!
//! Mỗi lần ghi gồm sự kiện, ảnh trạng thái và biên nhận trong một giao dịch.
//! Khi hàm ghi trả lỗi thì chưa có gì được ghi.
#![forbid(unsafe_code)]

mod attempts;
mod migrate;
mod reports;

pub use attempts::{Attempt, AttemptReceipt, AttemptRow, AttemptWrite};
pub use reports::{AttemptScore, NewReport, ScoredAttempt, ScoredGame, StageSums, Versions};

use std::{fmt, path::Path, time::Duration};

use dt_protocol::{co_up::CoUpSnapshot, Id, Receipt, Snapshot, Status, WireCommand};
use rusqlite::{
    params, Connection, ErrorCode, OptionalExtension, Transaction, TransactionBehavior,
};

#[derive(Debug)]
pub enum Error {
    /// Một tiến trình khác đang mở tệp này.
    InUse,
    /// Tệp do bản Dịch Trận mới hơn tạo ra.
    TooNew {
        found: u32,
        supported: u32,
    },
    /// Tệp SQLite của chương trình khác.
    NotOurs,
    /// Đã có ván mang mã này.
    MatchExists,
    /// `rev` trong tệp không phải là rev ngay trước rev đang ghi.
    Conflict,
    Json(serde_json::Error),
    Sqlite(rusqlite::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InUse => f.write_str("tệp ván đang được tiến trình khác mở"),
            Error::TooNew { found, supported } => write!(
                f,
                "tệp ván thuộc phiên bản {found}, bản này chỉ đọc được đến {supported}"
            ),
            Error::NotOurs => f.write_str("tệp này không phải tệp ván của Dịch Trận"),
            Error::MatchExists => f.write_str("mã ván đã tồn tại"),
            Error::Conflict => f.write_str("rev trong tệp không khớp"),
            Error::Json(e) => write!(f, "dữ liệu ván không đọc được: {e}"),
            Error::Sqlite(e) => write!(f, "SQLite: {e}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Json(e) => Some(e),
            Error::Sqlite(e) => Some(e),
            _ => None,
        }
    }
}

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked) => Error::InUse,
            Some(ErrorCode::NotADatabase) => Error::NotOurs,
            _ => Error::Sqlite(e),
        }
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Lệnh đã được trả lời, giữ lại để nhận ra khi bị gửi lại.
#[derive(Clone, Copy)]
pub struct Answered<'a> {
    pub identity: &'a Id,
    pub command: &'a WireCommand,
    pub receipt: &'a Receipt,
}

/// Ảnh trạng thái ghi vào hàng của ván.
pub trait Image {
    fn match_id(&self) -> &Id;
    fn rev(&self) -> u64;
    fn status(&self) -> Status;
    fn to_json(&self) -> serde_json::Result<String>;
}

macro_rules! image {
    ($($snapshot:ty),+) => {$(
        impl Image for $snapshot {
            fn match_id(&self) -> &Id {
                &self.match_id
            }
            fn rev(&self) -> u64 {
                self.rev
            }
            fn status(&self) -> Status {
                self.status
            }
            fn to_json(&self) -> serde_json::Result<String> {
                serde_json::to_string(self)
            }
        }
    )+};
}
image!(Snapshot, CoUpSnapshot);

/// Ván mới tại rev 0.
#[derive(Clone, Copy)]
pub struct NewMatch<'a> {
    pub setup: &'a str,
    pub engine: Option<&'a str>,
    pub edition: u32,
    pub snapshot: &'a dyn Image,
}

/// Một lần ghi. `snapshot.rev` là rev mới, `event` là sự kiện đã tạo ra rev đó.
#[derive(Clone, Copy)]
pub struct Commit<'a> {
    pub snapshot: &'a dyn Image,
    pub event: &'a str,
    /// `None` khi Host tự ghi, không theo lệnh của ai.
    pub answered: Option<Answered<'a>>,
    pub at_ms: i64,
}

/// Dữ liệu để dựng lại một ván.
pub struct Saved {
    pub setup: String,
    /// Ghế máy ghi lúc tạo ván, `None` khi không có máy.
    pub engine: Option<String>,
    /// Bản cài luật ghi lúc tạo ván.
    pub edition: u32,
    /// Ảnh trạng thái dạng JSON. Nơi gọi đối chiếu với kết quả dựng từ `events`.
    pub snapshot: String,
    /// Sự kiện theo thứ tự `rev` tăng dần, bắt đầu từ 1.
    pub events: Vec<String>,
}

/// Một hàng trong danh sách ván.
pub struct Row {
    pub match_id: String,
    pub setup: String,
    pub engine: Option<String>,
    pub snapshot: String,
    pub created_ms: i64,
    pub updated_ms: i64,
}

/// Tệp ván đang mở. Giữ khóa độc quyền đến khi đóng, nên chỉ một Host ghi được.
pub struct Store {
    conn: Connection,
}

impl Store {
    /// Mở tệp, tạo mới nếu chưa có, rồi nâng cấp cấu trúc nếu tệp thuộc bản cũ.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(1))?;
        // Đặt trước lần đọc WAL đầu tiên để SQLite giữ khóa suốt phiên.
        conn.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        migrate::check_owner(&conn)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        // FULL: mỗi giao dịch xuống đĩa trước khi Host trả lời.
        conn.pragma_update(None, "synchronous", "FULL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate::run(&mut conn, migrate::MIGRATIONS)?;
        Ok(Self { conn })
    }

    /// Giới hạn tệp ở số trang này. Dùng để thử tình huống hết đĩa.
    pub fn set_max_pages(&self, pages: u32) -> Result<()> {
        self.conn
            .query_row(&format!("PRAGMA max_page_count = {pages}"), [], |_| Ok(()))?;
        Ok(())
    }

    /// Từ chối mọi lần ghi cho đến khi tắt. Dùng để thử tình huống ghi đĩa lỗi.
    pub fn set_read_only(&self, on: bool) -> Result<()> {
        self.conn.pragma_update(None, "query_only", on)?;
        Ok(())
    }

    pub fn create(&mut self, new: &NewMatch, at_ms: i64) -> Result<()> {
        let tx = self.write()?;
        insert_match(&tx, new, at_ms)?;
        tx.commit()?;
        Ok(())
    }

    /// `attempt` là lượt giải đổi theo ván, như khi ván kết thúc.
    pub fn commit(&mut self, commit: &Commit, attempt: Option<&Attempt>) -> Result<()> {
        let tx = self.write()?;
        insert_commit(&tx, commit)?;
        if let Some(attempt) = attempt {
            attempts::update(&tx, attempt, commit.at_ms)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Giữ biên nhận của lệnh bị từ chối. Ván không đổi.
    pub fn reject(&mut self, answered: &Answered) -> Result<()> {
        insert_receipt(&self.conn, answered)
    }

    /// Thay ảnh trạng thái hỏng bằng ảnh dựng lại từ nhật ký, giữ nguyên `rev`.
    pub fn repair(&mut self, snapshot: &dyn Image) -> Result<()> {
        self.conn.execute(
            "UPDATE matches SET rev = ?2, status = ?3, snapshot = ?4 WHERE match_id = ?1",
            params![
                snapshot.match_id().as_str(),
                sql_rev(snapshot.rev()),
                status(snapshot.status()),
                snapshot.to_json()?
            ],
        )?;
        Ok(())
    }

    /// Lệnh đã trả lời với mã yêu cầu này và biên nhận của nó.
    pub fn receipt(
        &self,
        match_id: &Id,
        identity: &Id,
        request_id: &Id,
    ) -> Result<Option<(WireCommand, Receipt)>> {
        let row: Option<(String, String)> = self
            .conn
            .query_row(
                "SELECT command, receipt FROM receipts
                 WHERE match_id = ?1 AND identity = ?2 AND request_id = ?3",
                params![match_id.as_str(), identity.as_str(), request_id.as_str()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        row.map(|(command, receipt)| {
            Ok((
                serde_json::from_str(&command)?,
                serde_json::from_str(&receipt)?,
            ))
        })
        .transpose()
    }

    pub fn load(&self, match_id: &Id) -> Result<Option<Saved>> {
        let id = match_id.as_str();
        let head = self
            .conn
            .query_row(
                "SELECT setup, engine, edition, snapshot FROM matches WHERE match_id = ?1",
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .optional()?;
        let Some((setup, engine, edition, snapshot)) = head else {
            return Ok(None);
        };
        let events = self
            .conn
            .prepare("SELECT event FROM events WHERE match_id = ?1 ORDER BY rev")?
            .query_map([id], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(Some(Saved {
            setup,
            engine,
            edition,
            snapshot,
            events,
        }))
    }

    /// Mọi ván, ván vừa đổi đứng trước. Không gồm ván của lượt giải thế, xem [`Store::attempts`].
    pub fn list(&self) -> Result<Vec<Row>> {
        let rows = self
            .conn
            .prepare(
                "SELECT match_id, setup, engine, snapshot, created_ms, updated_ms FROM matches
                 WHERE match_id NOT IN (SELECT match_id FROM attempts)
                 ORDER BY updated_ms DESC, match_id",
            )?
            .query_map([], |row| {
                Ok(Row {
                    match_id: row.get(0)?,
                    setup: row.get(1)?,
                    engine: row.get(2)?,
                    snapshot: row.get(3)?,
                    created_ms: row.get(4)?,
                    updated_ms: row.get(5)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        Ok(rows)
    }

    /// Snapshot của `most` ván xong gần nhất, gồm cả ván của lượt giải thế.
    pub fn finished(&self, most: u32) -> Result<Vec<String>> {
        let snapshots = self
            .conn
            .prepare(
                "SELECT snapshot FROM matches WHERE status = 'finished'
                 ORDER BY updated_ms DESC, match_id LIMIT ?1",
            )?
            .query_map([most], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(snapshots)
    }

    /// Mã các ván còn ghi là đang chạy.
    pub fn active(&self) -> Result<Vec<String>> {
        let ids = self
            .conn
            .prepare("SELECT match_id FROM matches WHERE status = 'active'")?
            .query_map([], |row| row.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(ids)
    }

    fn write(&mut self) -> Result<Transaction<'_>> {
        Ok(self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?)
    }
}

fn insert_match(conn: &Connection, new: &NewMatch, at_ms: i64) -> Result<()> {
    let NewMatch {
        setup,
        engine,
        edition,
        snapshot,
    } = new;
    let added = conn.execute(
        "INSERT INTO matches (match_id, setup, rev, status, snapshot, created_ms, updated_ms, edition, engine)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7, ?8) ON CONFLICT DO NOTHING",
        params![
            snapshot.match_id().as_str(),
            setup,
            sql_rev(snapshot.rev()),
            status(snapshot.status()),
            snapshot.to_json()?,
            at_ms,
            edition,
            engine
        ],
    )?;
    if added == 0 {
        return Err(Error::MatchExists);
    }
    Ok(())
}

fn insert_commit(conn: &Connection, commit: &Commit) -> Result<()> {
    let Commit {
        snapshot,
        event,
        answered,
        at_ms,
    } = commit;
    let id = snapshot.match_id().as_str();
    let rev = sql_rev(snapshot.rev());
    let updated = conn.execute(
        "UPDATE matches SET rev = ?2, status = ?3, snapshot = ?4, updated_ms = ?5
         WHERE match_id = ?1 AND rev = ?2 - 1",
        params![
            id,
            rev,
            status(snapshot.status()),
            snapshot.to_json()?,
            at_ms
        ],
    )?;
    if updated == 0 {
        return Err(Error::Conflict);
    }
    conn.execute(
        "INSERT INTO events (match_id, rev, event) VALUES (?1, ?2, ?3)",
        params![id, rev, event],
    )?;
    if let Some(answered) = answered {
        insert_receipt(conn, answered)?;
    }
    Ok(())
}

fn insert_receipt(conn: &Connection, answered: &Answered) -> Result<()> {
    let Answered {
        identity,
        command,
        receipt,
    } = answered;
    let (match_id, request_id) = match command {
        WireCommand::Game(c) => (&c.match_id, &c.request_id),
        WireCommand::Draw(c) => (&c.match_id, &c.request_id),
    };
    conn.execute(
        "INSERT INTO receipts (match_id, identity, request_id, command, receipt)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            match_id.as_str(),
            identity.as_str(),
            request_id.as_str(),
            serde_json::to_string(command)?,
            serde_json::to_string(receipt)?
        ],
    )?;
    Ok(())
}

/// SQLite chỉ có số nguyên có dấu. `rev` thật không bao giờ tới giới hạn này.
fn sql_rev(rev: u64) -> i64 {
    i64::try_from(rev).unwrap_or(i64::MAX)
}

fn status(status: Status) -> &'static str {
    match status {
        Status::Active => "active",
        Status::Paused => "paused",
        Status::Finished => "finished",
    }
}
