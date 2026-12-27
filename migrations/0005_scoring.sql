-- Báo cáo theo phiên bản chấm, và phân tích ván thường. Bảng cũ chỉ giữ được một báo cáo mỗi lượt.
-- Mỗi nguồn một báo cáo cho mỗi bộ phiên bản. Chấm lại bằng cùng phiên bản thì
-- thay chỗ và giữ at_ms đầu tiên, nên không cộng thêm được gì. Phiên bản khác thì thêm hàng mới.
CREATE TABLE scored_reports (
    attempt_id      TEXT NOT NULL REFERENCES attempts (attempt_id),
    model           TEXT NOT NULL,
    eval_version    TEXT NOT NULL,
    scoring_version TEXT NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('complete', 'provisional')),
    goal_status     TEXT NOT NULL,
    points          INTEGER NOT NULL CHECK (points BETWEEN 0 AND max_points),
    max_points      INTEGER NOT NULL CHECK (max_points > 0),
    independent     INTEGER NOT NULL CHECK (independent IN (0, 1)),
    report          TEXT NOT NULL,
    at_ms           INTEGER NOT NULL,
    saved_ms        INTEGER NOT NULL,
    PRIMARY KEY (attempt_id, model, eval_version, scoring_version)
) STRICT, WITHOUT ROWID;

-- Báo cáo có từ trước giữ nguyên. Chúng mang scoring_version cũ nên không vào điểm.
INSERT INTO scored_reports
SELECT attempt_id,
       report ->> '$.job.model',
       report ->> '$.job.eval_version',
       report ->> '$.job.scoring_version',
       report ->> '$.status',
       report ->> '$.attempt_assessment.status',
       coalesce(report ->> '$.attempt_assessment.points', 0),
       report ->> '$.attempt_assessment.max_points',
       report ->> '$.attempt_assessment.independent_eligible',
       report,
       at_ms,
       at_ms
FROM attempt_reports;

DROP TABLE attempt_reports;
ALTER TABLE scored_reports RENAME TO attempt_reports;

-- Ván thường đã phân tích, nhìn từ một bên. profile_id trống khi không biết chắc ai đã đi bên đó.
-- Các cột moves và quality là số nước được chấm và tổng chất lượng của chúng theo giai đoạn ván.
CREATE TABLE game_reports (
    match_id           TEXT NOT NULL REFERENCES matches (match_id),
    side               TEXT NOT NULL CHECK (side IN ('red', 'black')),
    model              TEXT NOT NULL,
    eval_version       TEXT NOT NULL,
    scoring_version    TEXT NOT NULL,
    status             TEXT NOT NULL CHECK (status IN ('complete', 'provisional')),
    profile_id         TEXT,
    opening_moves      INTEGER NOT NULL,
    opening_quality    INTEGER NOT NULL,
    middlegame_moves   INTEGER NOT NULL,
    middlegame_quality INTEGER NOT NULL,
    endgame_moves      INTEGER NOT NULL,
    endgame_quality    INTEGER NOT NULL,
    report             TEXT NOT NULL,
    at_ms              INTEGER NOT NULL,
    saved_ms           INTEGER NOT NULL,
    PRIMARY KEY (match_id, side, model, eval_version, scoring_version)
) STRICT, WITHOUT ROWID;

CREATE INDEX game_reports_by_profile ON game_reports (profile_id) WHERE profile_id IS NOT NULL;
