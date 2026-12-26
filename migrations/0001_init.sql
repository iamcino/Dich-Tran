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

-- Biên nhận của lệnh từ người giữ ghế, kể cả lệnh bị từ chối, để gửi lại thì nhận đúng câu cũ.
CREATE TABLE receipts (
    match_id   TEXT NOT NULL REFERENCES matches (match_id),
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    PRIMARY KEY (match_id, identity, request_id)
) STRICT, WITHOUT ROWID;
