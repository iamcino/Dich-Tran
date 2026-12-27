//! Báo cáo đánh giá đã lưu, kèm các con số để cộng hồ sơ mà không phải đọc lại báo cáo.

use dt_protocol::{puzzle::PuzzleGoal, Id};
use rusqlite::{params, OptionalExtension};

use crate::{Result, Store};

/// Kết quả chỉ so và cộng được với nhau khi cùng cả ba phiên bản.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Versions<'a> {
    pub model: &'a str,
    pub eval: &'a str,
    pub scoring: &'a str,
}

/// Phần chung của một báo cáo sắp lưu.
#[derive(Clone, Copy, Debug)]
pub struct NewReport<'a> {
    pub versions: Versions<'a>,
    /// Báo cáo đã xét hết. Báo cáo tạm không thay được báo cáo đã xét hết.
    pub complete: bool,
    /// Nguyên văn `AnalysisReport`.
    pub json: &'a str,
    pub at_ms: i64,
}

/// Kết quả của một lượt giải.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AttemptScore {
    /// `GoalStatus` như trên dây.
    pub goal_status: String,
    /// 0 khi lượt này không được điểm.
    pub points: u32,
    pub max_points: u32,
    /// Tự giải được, không gợi ý và chưa từng xem lời giải.
    pub independent: bool,
}

/// Một lượt giải đã đánh giá của một người.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScoredAttempt {
    pub puzzle_id: String,
    pub goal: PuzzleGoal,
    pub score: AttemptScore,
    pub at_ms: i64,
}

/// Số nước được chấm và tổng số điểm chúng làm mất, theo khai cuộc, trung cuộc, tàn cuộc.
///
/// Các cột `*_quality` giữ tổng này. Dòng `scoring-v1` trong đó là tổng chất lượng, nhưng mọi lần
/// đọc đều lọc theo phiên bản nên hai nghĩa không gặp nhau.
pub type StageSums = [(u32, u32); 3];

/// Một ván đã phân tích của một người.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScoredGame {
    pub stages: StageSums,
    pub at_ms: i64,
}

fn status(complete: bool) -> &'static str {
    if complete {
        "complete"
    } else {
        "provisional"
    }
}

impl Store {
    /// Lưu báo cáo của một lượt giải. Cùng phiên bản thì thay báo cáo cũ.
    pub fn save_attempt_report(
        &mut self,
        attempt_id: &Id,
        score: &AttemptScore,
        new: &NewReport,
    ) -> Result<()> {
        self.conn.execute(
            "INSERT INTO attempt_reports (attempt_id, model, eval_version, scoring_version,
                 status, goal_status, points, max_points, independent, report, at_ms, saved_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)
             ON CONFLICT DO UPDATE SET
                 status = excluded.status, goal_status = excluded.goal_status,
                 points = excluded.points, max_points = excluded.max_points,
                 independent = excluded.independent, report = excluded.report,
                 saved_ms = excluded.saved_ms
             WHERE status = 'provisional' OR excluded.status = 'complete'",
            params![
                attempt_id.as_str(),
                new.versions.model,
                new.versions.eval,
                new.versions.scoring,
                status(new.complete),
                score.goal_status,
                score.points,
                score.max_points,
                score.independent,
                new.json,
                new.at_ms
            ],
        )?;
        Ok(())
    }

    /// Báo cáo lưu gần nhất của lượt giải.
    pub fn attempt_report(&self, attempt_id: &Id) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT report FROM attempt_reports WHERE attempt_id = ?1
                 ORDER BY saved_ms DESC, scoring_version DESC LIMIT 1",
                [attempt_id.as_str()],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Lưu báo cáo của một bên trong ván thường. `side` là `red` hoặc `black`.
    pub fn save_game_report(
        &mut self,
        match_id: &Id,
        side: &str,
        profile_id: Option<&Id>,
        stages: &StageSums,
        new: &NewReport,
    ) -> Result<()> {
        let [opening, middlegame, endgame] = stages;
        self.conn.execute(
            "INSERT INTO game_reports (match_id, side, model, eval_version, scoring_version,
                 status, profile_id, opening_moves, opening_quality, middlegame_moves,
                 middlegame_quality, endgame_moves, endgame_quality, report, at_ms, saved_ms)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)
             ON CONFLICT DO UPDATE SET
                 status = excluded.status,
                 opening_moves = excluded.opening_moves,
                 opening_quality = excluded.opening_quality,
                 middlegame_moves = excluded.middlegame_moves,
                 middlegame_quality = excluded.middlegame_quality,
                 endgame_moves = excluded.endgame_moves,
                 endgame_quality = excluded.endgame_quality,
                 report = excluded.report, saved_ms = excluded.saved_ms
             WHERE status = 'provisional' OR excluded.status = 'complete'",
            params![
                match_id.as_str(),
                side,
                new.versions.model,
                new.versions.eval,
                new.versions.scoring,
                status(new.complete),
                profile_id.map(Id::as_str),
                opening.0,
                opening.1,
                middlegame.0,
                middlegame.1,
                endgame.0,
                endgame.1,
                new.json,
                new.at_ms
            ],
        )?;
        Ok(())
    }

    /// Báo cáo lưu gần nhất của một bên trong ván thường.
    pub fn game_report(&self, match_id: &Id, side: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT report FROM game_reports WHERE match_id = ?1 AND side = ?2
                 ORDER BY saved_ms DESC, scoring_version DESC LIMIT 1",
                [match_id.as_str(), side],
                |row| row.get(0),
            )
            .optional()?)
    }

    /// Mọi lượt giải của một người đã đánh giá bằng đúng bộ phiên bản này, cũ trước.
    pub fn scored_attempts(
        &self,
        profile_id: &Id,
        versions: Versions,
    ) -> Result<Vec<ScoredAttempt>> {
        let rows: Vec<(String, ScoredAttempt)> = self
            .conn
            .prepare(
                "SELECT a.goal, a.puzzle_id, r.goal_status, r.points, r.max_points,
                     r.independent, r.at_ms
                 FROM attempt_reports r JOIN attempts a USING (attempt_id)
                 WHERE a.profile_id = ?1 AND r.model = ?2 AND r.eval_version = ?3
                     AND r.scoring_version = ?4
                 ORDER BY r.at_ms, r.attempt_id",
            )?
            .query_map(by(profile_id, versions), |row| {
                let scored = ScoredAttempt {
                    puzzle_id: row.get(1)?,
                    goal: PuzzleGoal::Draw,
                    score: AttemptScore {
                        goal_status: row.get(2)?,
                        points: row.get(3)?,
                        max_points: row.get(4)?,
                        independent: row.get(5)?,
                    },
                    at_ms: row.get(6)?,
                };
                Ok((row.get(0)?, scored))
            })?
            .collect::<Result<_, _>>()?;
        rows.into_iter()
            .map(|(goal, scored)| {
                Ok(ScoredAttempt {
                    goal: serde_json::from_value(serde_json::Value::String(goal))?,
                    ..scored
                })
            })
            .collect()
    }

    /// Mọi ván của một người đã phân tích bằng đúng bộ phiên bản này, cũ trước.
    pub fn scored_games(&self, profile_id: &Id, versions: Versions) -> Result<Vec<ScoredGame>> {
        Ok(self
            .conn
            .prepare(
                "SELECT opening_moves, opening_quality, middlegame_moves, middlegame_quality,
                     endgame_moves, endgame_quality, at_ms
                 FROM game_reports
                 WHERE profile_id = ?1 AND model = ?2 AND eval_version = ?3
                     AND scoring_version = ?4
                 ORDER BY at_ms, match_id",
            )?
            .query_map(by(profile_id, versions), |row| {
                Ok(ScoredGame {
                    stages: [
                        (row.get(0)?, row.get(1)?),
                        (row.get(2)?, row.get(3)?),
                        (row.get(4)?, row.get(5)?),
                    ],
                    at_ms: row.get(6)?,
                })
            })?
            .collect::<Result<_, _>>()?)
    }

    /// Mã các thế mà người này đã xem lời giải.
    pub fn solutions_seen(&self, profile_id: &Id) -> Result<Vec<String>> {
        Ok(self
            .conn
            .prepare("SELECT DISTINCT puzzle_id FROM solutions_seen WHERE profile_id = ?1")?
            .query_map([profile_id.as_str()], |row| row.get(0))?
            .collect::<Result<_, _>>()?)
    }
}

fn by<'a>(profile_id: &'a Id, versions: Versions<'a>) -> [&'a str; 4] {
    [
        profile_id.as_str(),
        versions.model,
        versions.eval,
        versions.scoring,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lần chấm bị ngắt sớm không được xóa kết quả đã xét hết, và ngày đầu tiên luôn giữ nguyên.
    #[test]
    fn a_partial_report_never_replaces_a_full_one() {
        let mut store = Store::open(":memory:").unwrap();
        // Chỉ thử bảng báo cáo, không cần ván thật.
        store
            .conn
            .pragma_update(None, "foreign_keys", false)
            .unwrap();
        let id = |s: &str| Id::try_from(s.to_owned()).unwrap();
        let (game, me) = (id("van"), id("me"));
        let mut save = |scoring, complete, moves, json, at_ms| {
            let versions = Versions {
                model: "m",
                eval: "e",
                scoring,
            };
            let new = NewReport {
                versions,
                complete,
                json,
                at_ms,
            };
            let stages = [(moves, moves * 90), (0, 0), (0, 0)];
            store
                .save_game_report(&game, "red", Some(&me), &stages, &new)
                .unwrap();
            let games = store.scored_games(&me, versions).unwrap();
            assert_eq!(games.len(), 1);
            let latest = store.game_report(&game, "red").unwrap().unwrap();
            (games[0].at_ms, games[0].stages[0].0, latest)
        };
        assert_eq!(save("s1", false, 3, "a", 10), (10, 3, "a".into()));
        assert_eq!(save("s1", true, 9, "b", 20), (10, 9, "b".into()));
        assert_eq!(save("s1", false, 4, "c", 30), (10, 9, "b".into()));
        // Cách tính mới đứng riêng, không trộn với cách cũ.
        assert_eq!(save("s2", true, 9, "d", 40), (40, 9, "d".into()));
    }
}
