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

-- Ai đã xem lời giải của thế nào. Không bao giờ xóa, kể cả khi giải lại từ đầu.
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

-- Báo cáo đánh giá mới nhất của mỗi lượt giải, gồm nguyên việc đã giao và mã nguồn của nó.
CREATE TABLE attempt_reports (
    attempt_id TEXT PRIMARY KEY REFERENCES attempts (attempt_id),
    report     TEXT NOT NULL,
    at_ms      INTEGER NOT NULL
) STRICT;
