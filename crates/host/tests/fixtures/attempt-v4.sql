PRAGMA foreign_keys=OFF;
BEGIN TRANSACTION;
CREATE TABLE attempt_receipts (
    scope      TEXT NOT NULL,
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    attempt_id TEXT NOT NULL REFERENCES attempts (attempt_id),
    PRIMARY KEY (scope, identity, request_id)
) STRICT, WITHOUT ROWID;
INSERT INTO "attempt_receipts" VALUES('','me','s','{"v":1,"puzzle":{"puzzle_id":"song-lo-khuy-ngu","catalog_version":"catalog-1"},"profile_id":"me","request_id":"s"}','{"ok":true,"request_id":"s","applied_rev":0}','attempt-1e686c0e5a37e1bc');
CREATE TABLE attempt_reports (
    attempt_id TEXT PRIMARY KEY REFERENCES attempts (attempt_id),
    report     TEXT NOT NULL,
    at_ms      INTEGER NOT NULL
) STRICT;
INSERT INTO "attempt_reports" VALUES('attempt-1e686c0e5a37e1bc','{"v":1,"job":{"v":1,"analysis_id":"analysis-328bd5388ef44c62","source":{"kind":"puzzle","attempt":{"v":1,"attempt_id":"attempt-1e686c0e5a37e1bc","attempt_rev":1,"profile_id":"me","puzzle":{"puzzle_id":"song-lo-khuy-ngu","catalog_version":"catalog-1"},"mode":"self_solve","phase":"finished","goal":"red_win","solver_side":"red","terms":{"ruleset":"casual-v1","pace":"standard","rule_edition":2},"state":{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","rev":7,"ply":7,"status":"finished","turn":"black","board":[0,0,0,-2,0,0,0,0,0,0,0,0,0,0,-1,0,4,0,0,0,0,0,0,-2,0,4,0,0,-5,-5,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-7,0,0,0,0,0,0,0,1,0,0,0,0],"history":["f8f9","e9f9","i7f7","e8f7","i6h8","f9f8","i9h7"],"legal":[],"check":true,"ruleset":"casual-v1","reason":"checkmate","winner":"red","initial_board":[0,0,0,-2,-1,0,0,0,4,0,0,0,0,-2,7,0,0,0,0,0,0,0,0,0,0,0,5,0,-5,-5,0,0,0,0,0,4,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-7,0,0,0,0,0,0,0,1,0,0,0,0],"initial_turn":"red"},"highest_hint":"none","solution_seen":false}},"source_sha256":"e5f2537e28a1f1789ec968d2cdb3e3635fa843e4f126ff913b7aa930d722c14b","model":"baseline","eval_version":"puzzle-solver-1","scoring_version":"none","limits":{"time_ms":120000,"nodes":2000000,"threads":1}},"status":"complete","moves":[{"ply":1,"side":"red","played":"f8f9","best":null,"played_eval":null,"class":"best","confidence":"high","tags":["found_mate"],"quality":null},{"ply":3,"side":"red","played":"i7f7","best":null,"played_eval":null,"class":"best","confidence":"high","tags":["found_mate"],"quality":null},{"ply":5,"side":"red","played":"i6h8","best":null,"played_eval":null,"class":"best","confidence":"high","tags":["found_mate"],"quality":null},{"ply":7,"side":"red","played":"i9h7","best":null,"played_eval":null,"class":"best","confidence":"high","tags":["found_mate"],"quality":null}],"assessed_moves":0,"eligible_moves":4,"game_quality":null,"attempt_assessment":{"attempt_id":"attempt-1e686c0e5a37e1bc","attempt_rev":1,"puzzle":{"puzzle_id":"song-lo-khuy-ngu","catalog_version":"catalog-1"},"status":"solved_verified","evidence":"proven","comparison":"matched","solution_version":"solution-1","optimal_solver_moves":4,"actual_solver_moves":4,"points":null,"max_points":200,"independent_eligible":true}}',1798375594287);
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
INSERT INTO "attempts" VALUES('attempt-1e686c0e5a37e1bc','puzzle-5978dbf0f5d3e50c','me','song-lo-khuy-ngu','catalog-1','red_win',1,'self_solve','finished','none',0,1798375594232,1798375594280);
CREATE TABLE events (
    match_id TEXT NOT NULL REFERENCES matches (match_id),
    rev      INTEGER NOT NULL CHECK (rev > 0),
    event    TEXT NOT NULL,
    PRIMARY KEY (match_id, rev)
) STRICT, WITHOUT ROWID;
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',1,'{"rev":1,"by":"me","op":"move","move":"f8f9","at_ms":1798375594235}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',2,'{"rev":2,"by":"cino-engine","op":"move","move":"e9f9","at_ms":1798375594265}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',3,'{"rev":3,"by":"me","op":"move","move":"i7f7","at_ms":1798375594268}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',4,'{"rev":4,"by":"cino-engine","op":"move","move":"e8f7","at_ms":1798375594271}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',5,'{"rev":5,"by":"me","op":"move","move":"i6h8","at_ms":1798375594274}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',6,'{"rev":6,"by":"cino-engine","op":"move","move":"f9f8","at_ms":1798375594277}');
INSERT INTO "events" VALUES('puzzle-5978dbf0f5d3e50c',7,'{"rev":7,"by":"me","op":"move","move":"i9h7","at_ms":1798375594280}');
CREATE TABLE matches (
    match_id   TEXT PRIMARY KEY,
    setup      TEXT NOT NULL,
    rev        INTEGER NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('active', 'paused', 'finished')),
    snapshot   TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
, edition INTEGER NOT NULL DEFAULT 1, engine TEXT) STRICT;
INSERT INTO "matches" VALUES('puzzle-5978dbf0f5d3e50c','{"red":"me","black":"cino-engine","ruleset":"casual-v1","allow_undo":false,"initial_board":[0,0,0,-2,-1,0,0,0,4,0,0,0,0,-2,7,0,0,0,0,0,0,0,0,0,0,0,5,0,-5,-5,0,0,0,0,0,4,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-7,0,0,0,0,0,0,0,1,0,0,0,0],"initial_turn":"red"}',7,'finished','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","rev":7,"ply":7,"status":"finished","turn":"black","board":[0,0,0,-2,0,0,0,0,0,0,0,0,0,0,-1,0,4,0,0,0,0,0,0,-2,0,4,0,0,-5,-5,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-7,0,0,0,0,0,0,0,1,0,0,0,0],"history":["f8f9","e9f9","i7f7","e8f7","i6h8","f9f8","i9h7"],"legal":[],"check":true,"ruleset":"casual-v1","reason":"checkmate","winner":"red","initial_board":[0,0,0,-2,-1,0,0,0,4,0,0,0,0,-2,7,0,0,0,0,0,0,0,0,0,0,0,5,0,-5,-5,0,0,0,0,0,4,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,-7,0,0,0,0,0,0,0,1,0,0,0,0],"initial_turn":"red"}',1798375594232,1798375594280,2,'{"side":"black","level":"hard"}');
CREATE TABLE receipts (
    match_id   TEXT NOT NULL REFERENCES matches (match_id),
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    PRIMARY KEY (match_id, identity, request_id)
) STRICT, WITHOUT ROWID;
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','cino-engine','search-5cc164993685fa70','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":3,"request_id":"search-5cc164993685fa70","op":"move","move":"e8f7"}','{"ok":true,"request_id":"search-5cc164993685fa70","applied_rev":4}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','cino-engine','search-648c893ba3c9928c','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":1,"request_id":"search-648c893ba3c9928c","op":"move","move":"e9f9"}','{"ok":true,"request_id":"search-648c893ba3c9928c","applied_rev":2}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','cino-engine','search-6a38e2f314417060','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":5,"request_id":"search-6a38e2f314417060","op":"move","move":"f9f8"}','{"ok":true,"request_id":"search-6a38e2f314417060","applied_rev":6}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','me','m1','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":0,"request_id":"m1","op":"move","move":"f8f9"}','{"ok":true,"request_id":"m1","applied_rev":1}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','me','m2','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":2,"request_id":"m2","op":"move","move":"i7f7"}','{"ok":true,"request_id":"m2","applied_rev":3}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','me','m3','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":4,"request_id":"m3","op":"move","move":"i6h8"}','{"ok":true,"request_id":"m3","applied_rev":5}');
INSERT INTO "receipts" VALUES('puzzle-5978dbf0f5d3e50c','me','m4','{"v":1,"match_id":"puzzle-5978dbf0f5d3e50c","expected_rev":6,"request_id":"m4","op":"move","move":"i9h7"}','{"ok":true,"request_id":"m4","applied_rev":7}');
CREATE TABLE solutions_seen (
    profile_id      TEXT NOT NULL,
    puzzle_id       TEXT NOT NULL,
    catalog_version TEXT NOT NULL,
    seen_ms         INTEGER NOT NULL,
    PRIMARY KEY (profile_id, puzzle_id, catalog_version)
) STRICT, WITHOUT ROWID;
CREATE INDEX matches_by_status ON matches (status);
CREATE INDEX attempts_by_profile ON attempts (profile_id, puzzle_id, catalog_version);
COMMIT;
PRAGMA application_id = 1146385006;
PRAGMA user_version = 4;
