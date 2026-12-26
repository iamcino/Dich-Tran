-- Mỗi hàng của matches là ảnh trạng thái mới nhất. events là nhật ký gốc, chỉ thêm, không sửa.
CREATE TABLE matches (
    match_id   TEXT PRIMARY KEY,
    setup      TEXT NOT NULL,
    rev        INTEGER NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('active', 'paused', 'finished')),
    snapshot   TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
) STRICT;

CREATE INDEX matches_by_status ON matches (status);

CREATE TABLE events (
    match_id TEXT NOT NULL REFERENCES matches (match_id),
    rev      INTEGER NOT NULL CHECK (rev > 0),
    event    TEXT NOT NULL,
    PRIMARY KEY (match_id, rev)
) STRICT, WITHOUT ROWID;

-- Biên nhận của lệnh đã ghi, để lệnh gửi lại không chạy hai lần.
CREATE TABLE receipts (
    match_id   TEXT NOT NULL,
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    rev        INTEGER NOT NULL,
    PRIMARY KEY (match_id, identity, request_id),
    FOREIGN KEY (match_id, rev) REFERENCES events (match_id, rev)
) STRICT, WITHOUT ROWID;
