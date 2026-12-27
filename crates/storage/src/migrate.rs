use rusqlite::{Connection, TransactionBehavior};

use crate::{Error, Result};

/// Chuỗi ASCII "DTrn", ghi vào tệp để nhận ra tệp ván của Dịch Trận.
const APPLICATION_ID: i32 = i32::from_be_bytes(*b"DTrn");

/// Phần tử thứ n đưa tệp từ phiên bản n lên n + 1. Chỉ thêm vào cuối, không sửa tệp đã phát hành.
pub(crate) const MIGRATIONS: &[&str] = &[
    include_str!("../../../migrations/0001_init.sql"),
    include_str!("../../../migrations/0002_edition.sql"),
    include_str!("../../../migrations/0003_engine.sql"),
    include_str!("../../../migrations/0004_puzzle_attempts.sql"),
    include_str!("../../../migrations/0005_scoring.sql"),
];

/// Từ chối tệp SQLite của chương trình khác trước khi ghi bất cứ gì.
pub(crate) fn check_owner(conn: &Connection) -> Result<()> {
    let app: i32 = conn.pragma_query_value(None, "application_id", |row| row.get(0))?;
    let tables: i64 = conn.query_row("SELECT count(*) FROM sqlite_master", [], |row| row.get(0))?;
    if app == APPLICATION_ID || (app == 0 && tables == 0) {
        Ok(())
    } else {
        Err(Error::NotOurs)
    }
}

/// Mỗi bước là một giao dịch: lỗi giữa chừng thì tệp ở nguyên phiên bản trước.
pub(crate) fn run(conn: &mut Connection, migrations: &[&str]) -> Result<()> {
    let found: u32 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    let supported = migrations.len() as u32;
    if found > supported {
        return Err(Error::TooNew { found, supported });
    }
    for (version, sql) in (1u32..).zip(migrations).skip(found as usize) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "application_id", APPLICATION_ID)?;
        tx.pragma_update(None, "user_version", version)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(conn: &Connection) -> i64 {
        conn.pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }

    #[test]
    fn upgrades_an_old_file_and_keeps_its_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        run(&mut conn, &MIGRATIONS[..1]).unwrap();
        conn.execute(
            "INSERT INTO matches VALUES ('DT01', '{}', 0, 'active', '{}', 1, 1)",
            [],
        )
        .unwrap();
        run(&mut conn, MIGRATIONS).unwrap();
        let edition: i64 = conn
            .query_row("SELECT edition FROM matches", [], |row| row.get(0))
            .unwrap();
        assert_eq!(edition, 1);

        let mut next = MIGRATIONS.to_vec();
        let broken = "ALTER TABLE matches ADD COLUMN note TEXT; SELECT * FROM missing;";
        next.push(broken);
        assert!(run(&mut conn, &next).is_err());
        assert_eq!(version(&conn), 5);
        assert!(conn.prepare("SELECT note FROM matches").is_err());

        next.pop();
        next.push("ALTER TABLE matches ADD COLUMN note TEXT NOT NULL DEFAULT 'x';");
        run(&mut conn, &next).unwrap();
        run(&mut conn, &next).unwrap();
        assert_eq!(version(&conn), 6);
        let row: (String, String) = conn
            .query_row("SELECT match_id, note FROM matches", [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("DT01".into(), "x".into()));

        assert!(matches!(
            run(&mut conn, MIGRATIONS),
            Err(Error::TooNew {
                found: 6,
                supported: 5
            })
        ));
    }

    #[test]
    fn refuses_a_foreign_database() {
        let conn = Connection::open_in_memory().unwrap();
        check_owner(&conn).unwrap();
        conn.execute("CREATE TABLE other (x)", []).unwrap();
        assert!(matches!(check_owner(&conn), Err(Error::NotOurs)));
    }
}
