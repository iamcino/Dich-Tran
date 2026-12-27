PRAGMA foreign_keys = OFF;
BEGIN TRANSACTION;
CREATE TABLE events (
    match_id TEXT NOT NULL REFERENCES matches (match_id),
    rev      INTEGER NOT NULL CHECK (rev > 0),
    event    TEXT NOT NULL,
    PRIMARY KEY (match_id, rev)
) STRICT, WITHOUT ROWID;
INSERT INTO "events" VALUES('covered',1,'{"rev":1,"by":"me","op":"move","move":"b2e2","at_ms":1798354437418,"revealed":5}');
INSERT INTO "events" VALUES('covered',2,'{"rev":2,"by":"me","op":"move","move":"b7e7","at_ms":1798354437419,"revealed":-2}');
INSERT INTO "events" VALUES('covered',3,'{"rev":3,"by":"me","op":"move","move":"h2h9","at_ms":1798354437421,"revealed":4,"captured_dark":-3}');
INSERT INTO "events" VALUES('early',1,'{"rev":1,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798354437369}');
INSERT INTO "events" VALUES('early',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":605000,"turn":"red"},"at_ms":1798354437370}');
INSERT INTO "events" VALUES('early',3,'{"rev":3,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609998,"black_ms":605000,"turn":"black"},"at_ms":1798354437371}');
INSERT INTO "events" VALUES('early',4,'{"rev":4,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609998,"black_ms":609998,"turn":"red"},"at_ms":1798354437372}');
INSERT INTO "events" VALUES('early',5,'{"rev":5,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":614997,"black_ms":609998,"turn":"black"},"at_ms":1798354437373}');
INSERT INTO "events" VALUES('early',6,'{"rev":6,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":614997,"black_ms":614997,"turn":"red"},"at_ms":1798354437374}');
INSERT INTO "events" VALUES('early',7,'{"rev":7,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":619996,"black_ms":614997,"turn":"black"},"at_ms":1798354437376}');
INSERT INTO "events" VALUES('early',8,'{"rev":8,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":619996,"black_ms":619996,"turn":"red"},"at_ms":1798354437377}');
INSERT INTO "events" VALUES('early',9,'{"rev":9,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":624995,"black_ms":619996,"turn":"black"},"at_ms":1798354437378}');
INSERT INTO "events" VALUES('early',10,'{"rev":10,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":624995,"black_ms":624995,"turn":"red"},"at_ms":1798354437379}');
INSERT INTO "events" VALUES('early',11,'{"rev":11,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":629993,"black_ms":624995,"turn":"black"},"at_ms":1798354437380}');
INSERT INTO "events" VALUES('early',12,'{"rev":12,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":629993,"black_ms":629994,"turn":"red"},"at_ms":1798354437382}');
INSERT INTO "events" VALUES('odds',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","at_ms":1798354437414}');
INSERT INTO "events" VALUES('odds',2,'{"rev":2,"by":"me","op":"offer_draw","side":"black","at_ms":1798354437415}');
INSERT INTO "events" VALUES('resigned',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","at_ms":1798354437410}');
INSERT INTO "events" VALUES('resigned',2,'{"rev":2,"by":"me","op":"resign","side":"black","at_ms":1798354437411}');
INSERT INTO "events" VALUES('running',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798354437424}');
INSERT INTO "events" VALUES('running',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":604999,"turn":"red"},"at_ms":1798354437425}');
INSERT INTO "events" VALUES('running',3,'{"rev":3,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609997,"black_ms":604999,"turn":"black"},"at_ms":1798354437427}');
INSERT INTO "events" VALUES('undo',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798354437360}');
INSERT INTO "events" VALUES('undo',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":604999,"turn":"red"},"at_ms":1798354437362}');
INSERT INTO "events" VALUES('undo',3,'{"rev":3,"by":"me","op":"undo","plies":1,"clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604998,"black_ms":604999,"turn":"black"},"at_ms":1798354437363}');
INSERT INTO "events" VALUES('undo',4,'{"rev":4,"by":"me","op":"move","move":"b9c7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604998,"black_ms":609997,"turn":"red"},"at_ms":1798354437365}');
INSERT INTO "events" VALUES('undo',5,'{"rev":5,"by":"me","op":"pause","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604996,"black_ms":609997,"turn":"red"},"at_ms":1798354437366}');
CREATE TABLE matches (
    match_id   TEXT PRIMARY KEY,
    setup      TEXT NOT NULL,
    rev        INTEGER NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('active', 'paused', 'finished')),
    snapshot   TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
, edition INTEGER NOT NULL DEFAULT 1) STRICT;
INSERT INTO "matches" VALUES('undo','{"red":"me","black":"me","ruleset":"casual-v1","control":{"base_s":600,"increment_s":5},"allow_undo":true}',5,'paused','{"v":1,"match_id":"undo","rev":5,"ply":2,"status":"paused","turn":"red","board":[-5,0,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,-4,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h2e2","b9c7"],"legal":[],"check":false,"ruleset":"casual-v1"}',1798354437359,1798354437366,2);
INSERT INTO "matches" VALUES('early','{"red":"me","black":"me","ruleset":"cxa-2020","control":{"base_s":600,"increment_s":5},"allow_undo":false}',12,'finished','{"v":1,"match_id":"early","rev":12,"ply":12,"status":"finished","turn":"red","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h0g2","h9g7","g2h0","g7h9","h0g2","h9g7","g2h0","g7h9","h0g2","h9g7","g2h0","g7h9"],"legal":[],"check":false,"ruleset":"cxa-2020","reason":"early_repetition","winner":"black"}',1798354437368,1798354437382,2);
INSERT INTO "matches" VALUES('resigned','{"red":"me","black":"me","ruleset":"wxf-2018","allow_undo":false}',2,'finished','{"v":1,"match_id":"resigned","rev":2,"ply":1,"status":"finished","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h2e2"],"legal":[],"check":false,"ruleset":"wxf-2018","reason":"resign","winner":"red"}',1798354437409,1798354437411,2);
INSERT INTO "matches" VALUES('odds','{"red":"me","black":"me","ruleset":"casual-v1","allow_undo":false,"initial_board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"initial_turn":"red"}',2,'active','{"v":1,"match_id":"odds","rev":2,"ply":1,"status":"active","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"history":["h2e2"],"legal":["a6a5","a9a7","a9a8","b7a7","b7b3","b7b4","b7b5","b7b6","b7b8","b7c7","b7d7","b7e7","b7f7","b7g7","b9a7","b9c7","c6c5","c9a7","c9e7","d9e8","e6e5","e9e8","f9e8","g6g5","g9e7","g9i7","h7c7","h7d7","h7e7","h7f7","h7g7","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7i7","h9g7","h9i7","i6i5","i9i7","i9i8"],"check":false,"ruleset":"casual-v1","initial_board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"initial_turn":"red"}',1798354437413,1798354437415,2);
INSERT INTO "matches" VALUES('covered','{"red":"me","black":"me","ruleset":"co-up-v1","allow_undo":false}',3,'active','{"v":2,"viewer":"public","ruleset":"co-up-v1","match_id":"covered","rev":3,"ply":3,"status":"active","turn":"black","board":[-8,-8,-8,-8,-1,-8,-8,4,-8,0,0,0,0,0,0,0,0,0,0,0,0,0,-2,0,0,-8,0,-8,0,-8,0,-8,0,-8,0,-8,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,8,0,8,0,8,0,8,0,8,0,0,0,0,5,0,0,0,0,0,0,0,0,0,0,0,0,0,8,8,8,8,1,8,8,8,8],"plies":[{"move":"b2e2","revealed":5},{"move":"b7e7","revealed":-2},{"move":"h2h9","revealed":4,"captured":{"was_dark":true}}],"legal":["a6a5","a9a7","a9a8","b9a7","b9c7","c6c5","c9a7","d9e8","e6e5","e7d6","e7d8","e7f6","e7f8","e9e8","f9e8","g6g5","g9i7","h7f7","h7g7","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7i7","i6i5","i9h9","i9i7","i9i8"],"check":false,"unseen":{"red":[2,2,1,1,2,5],"black":[1,2,2,2,2,5]}}',1798354437417,1798354437421,1);
INSERT INTO "matches" VALUES('running','{"red":"me","black":"me","ruleset":"wxf-2018","control":{"base_s":600,"increment_s":5},"allow_undo":false}',3,'active','{"v":1,"match_id":"running","rev":3,"ply":3,"status":"active","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,0,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,-4,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,4,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,0,5],"history":["h2e2","h9g7","h0g2"],"legal":["a6a5","a9a7","a9a8","b7a7","b7b0","b7b3","b7b4","b7b5","b7b6","b7b8","b7c7","b7d7","b7e7","b7f7","b9a7","b9c7","c6c5","c9a7","c9e7","d9e8","e6e5","e9e8","f9e8","g6g5","g7e8","g7h9","g9e7","g9i7","h7h0","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7h9","h7i7","i6i5","i9h9","i9i7","i9i8"],"check":false,"ruleset":"wxf-2018"}',1798354437422,1798354437427,2);
CREATE TABLE receipts (
    match_id   TEXT NOT NULL REFERENCES matches (match_id),
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    PRIMARY KEY (match_id, identity, request_id)
) STRICT, WITHOUT ROWID;
INSERT INTO "receipts" VALUES('covered','me','move-0-True','{"v":1,"match_id":"covered","expected_rev":0,"request_id":"move-0-True","op":"move","move":"b2e2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('covered','me','move-1-True','{"v":1,"match_id":"covered","expected_rev":1,"request_id":"move-1-True","op":"move","move":"b7e7"}','{"ok":true,"request_id":"move-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('covered','me','move-2-True','{"v":1,"match_id":"covered","expected_rev":2,"request_id":"move-2-True","op":"move","move":"h2h9"}','{"ok":true,"request_id":"move-2-True","applied_rev":3}');
INSERT INTO "receipts" VALUES('early','me','move-0-True','{"v":1,"match_id":"early","expected_rev":0,"request_id":"move-0-True","op":"move","move":"h0g2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('early','me','move-1-True','{"v":1,"match_id":"early","expected_rev":1,"request_id":"move-1-True","op":"move","move":"h9g7"}','{"ok":true,"request_id":"move-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('early','me','move-10-True','{"v":1,"match_id":"early","expected_rev":10,"request_id":"move-10-True","op":"move","move":"g2h0"}','{"ok":true,"request_id":"move-10-True","applied_rev":11}');
INSERT INTO "receipts" VALUES('early','me','move-11-True','{"v":1,"match_id":"early","expected_rev":11,"request_id":"move-11-True","op":"move","move":"g7h9"}','{"ok":true,"request_id":"move-11-True","applied_rev":12}');
INSERT INTO "receipts" VALUES('early','me','move-2-True','{"v":1,"match_id":"early","expected_rev":2,"request_id":"move-2-True","op":"move","move":"g2h0"}','{"ok":true,"request_id":"move-2-True","applied_rev":3}');
INSERT INTO "receipts" VALUES('early','me','move-3-True','{"v":1,"match_id":"early","expected_rev":3,"request_id":"move-3-True","op":"move","move":"g7h9"}','{"ok":true,"request_id":"move-3-True","applied_rev":4}');
INSERT INTO "receipts" VALUES('early','me','move-4-True','{"v":1,"match_id":"early","expected_rev":4,"request_id":"move-4-True","op":"move","move":"h0g2"}','{"ok":true,"request_id":"move-4-True","applied_rev":5}');
INSERT INTO "receipts" VALUES('early','me','move-5-True','{"v":1,"match_id":"early","expected_rev":5,"request_id":"move-5-True","op":"move","move":"h9g7"}','{"ok":true,"request_id":"move-5-True","applied_rev":6}');
INSERT INTO "receipts" VALUES('early','me','move-6-True','{"v":1,"match_id":"early","expected_rev":6,"request_id":"move-6-True","op":"move","move":"g2h0"}','{"ok":true,"request_id":"move-6-True","applied_rev":7}');
INSERT INTO "receipts" VALUES('early','me','move-7-True','{"v":1,"match_id":"early","expected_rev":7,"request_id":"move-7-True","op":"move","move":"g7h9"}','{"ok":true,"request_id":"move-7-True","applied_rev":8}');
INSERT INTO "receipts" VALUES('early','me','move-8-True','{"v":1,"match_id":"early","expected_rev":8,"request_id":"move-8-True","op":"move","move":"h0g2"}','{"ok":true,"request_id":"move-8-True","applied_rev":9}');
INSERT INTO "receipts" VALUES('early','me','move-9-True','{"v":1,"match_id":"early","expected_rev":9,"request_id":"move-9-True","op":"move","move":"h9g7"}','{"ok":true,"request_id":"move-9-True","applied_rev":10}');
INSERT INTO "receipts" VALUES('odds','me','move-0-True','{"v":1,"match_id":"odds","expected_rev":0,"request_id":"move-0-True","op":"move","move":"h2e2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('odds','me','offer_draw-1-True','{"v":1,"match_id":"odds","expected_rev":1,"request_id":"offer_draw-1-True","op":"offer_draw"}','{"ok":true,"request_id":"offer_draw-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('resigned','me','move-0-True','{"v":1,"match_id":"resigned","expected_rev":0,"request_id":"move-0-True","op":"move","move":"h2e2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('resigned','me','resign-1-True','{"v":1,"match_id":"resigned","expected_rev":1,"request_id":"resign-1-True","op":"resign"}','{"ok":true,"request_id":"resign-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('running','me','move-0-True','{"v":1,"match_id":"running","expected_rev":0,"request_id":"move-0-True","op":"move","move":"h2e2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('running','me','move-1-True','{"v":1,"match_id":"running","expected_rev":1,"request_id":"move-1-True","op":"move","move":"h9g7"}','{"ok":true,"request_id":"move-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('running','me','move-2-True','{"v":1,"match_id":"running","expected_rev":2,"request_id":"move-2-True","op":"move","move":"h0g2"}','{"ok":true,"request_id":"move-2-True","applied_rev":3}');
INSERT INTO "receipts" VALUES('undo','me','late','{"v":1,"match_id":"undo","expected_rev":0,"request_id":"late","op":"move","move":"h2e2"}','{"ok":false,"request_id":"late","error":"stale_rev"}');
INSERT INTO "receipts" VALUES('undo','me','move-0-True','{"v":1,"match_id":"undo","expected_rev":0,"request_id":"move-0-True","op":"move","move":"h2e2"}','{"ok":true,"request_id":"move-0-True","applied_rev":1}');
INSERT INTO "receipts" VALUES('undo','me','move-1-True','{"v":1,"match_id":"undo","expected_rev":1,"request_id":"move-1-True","op":"move","move":"h9g7"}','{"ok":true,"request_id":"move-1-True","applied_rev":2}');
INSERT INTO "receipts" VALUES('undo','me','move-3-False','{"v":1,"match_id":"undo","expected_rev":3,"request_id":"move-3-False","op":"move","move":"a0a9"}','{"ok":false,"request_id":"move-3-False","error":"illegal_move"}');
INSERT INTO "receipts" VALUES('undo','me','move-3-True','{"v":1,"match_id":"undo","expected_rev":3,"request_id":"move-3-True","op":"move","move":"b9c7"}','{"ok":true,"request_id":"move-3-True","applied_rev":4}');
INSERT INTO "receipts" VALUES('undo','me','pause-4-True','{"v":1,"match_id":"undo","expected_rev":4,"request_id":"pause-4-True","op":"pause"}','{"ok":true,"request_id":"pause-4-True","applied_rev":5}');
INSERT INTO "receipts" VALUES('undo','me','undo-2-True','{"v":1,"match_id":"undo","expected_rev":2,"request_id":"undo-2-True","op":"undo"}','{"ok":true,"request_id":"undo-2-True","applied_rev":3}');
CREATE INDEX matches_by_status ON matches (status);
COMMIT;
PRAGMA application_id = 1146385006;
PRAGMA user_version = 2;
