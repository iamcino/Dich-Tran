-- Lượt giải thế. Ván của lượt giải là một hàng bình thường ở matches, có máy cầm ghế Đen.
CREATE TABLE attempts (
    attempt_id      TEXT PRIMARY KEY,
    match_id        TEXT NOT NULL UNIQUE REFERENCES matches (match_id),
    profile_id      TEXT NOT NULL,
    puzzle_id       TEXT NOT NULL,
    catalog_version TEXT NOT NULL,
    goal            TEXT NOT NULL CHECK (goal IN ('red_win', 'draw')),
    rev             INTEGER NOT NULL CHECK (rev >= 0),
    mode            TEXT NOT NULL CHECK (mode IN ('self_solve', 'study')),
    phase           TEXT NOT NULL CHECK (phase IN ('active', 'submitted', 'finished', 'cancelled')),
    highest_hint    TEXT NOT NULL CHECK (highest_hint IN ('none', 'idea', 'move')),
    solution_seen   INTEGER NOT NULL CHECK (solution_seen IN (0, 1)),
    created_ms      INTEGER NOT NULL,
    updated_ms      INTEGER NOT NULL,
    CHECK (mode = 'self_solve' OR solution_seen = 1)
) STRICT;

CREATE INDEX attempts_by_profile ON attempts (profile_id, puzzle_id, catalog_version);

-- Ai đã xem lời giải của thế nào. Không bao giờ xóa, kể cả khi giải lại từ đầu. Đã xem ở một phiên
-- bản kho thì tính là đã xem ở mọi phiên bản.
CREATE TABLE solutions_seen (
    profile_id      TEXT NOT NULL,
    puzzle_id       TEXT NOT NULL,
    catalog_version TEXT NOT NULL,
    seen_ms         INTEGER NOT NULL,
    PRIMARY KEY (profile_id, puzzle_id, catalog_version)
) STRICT, WITHOUT ROWID;

-- Biên nhận của lệnh về lượt giải. scope là mã lượt giải, hoặc rỗng với lệnh bắt đầu.
-- attempt_id là lượt giải mà lệnh tạo ra hoặc thay đổi.
CREATE TABLE attempt_receipts (
    scope      TEXT NOT NULL,
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    attempt_id TEXT NOT NULL REFERENCES attempts (attempt_id),
    PRIMARY KEY (scope, identity, request_id)
) STRICT, WITHOUT ROWID;

-- Báo cáo đánh giá, mỗi nguồn một báo cáo cho mỗi bộ phiên bản. Chấm lại bằng cùng phiên bản thì
-- thay chỗ và giữ at_ms đầu tiên, nên không cộng thêm được gì. Phiên bản khác thì thêm hàng mới.
CREATE TABLE attempt_reports (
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
