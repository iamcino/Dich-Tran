PRAGMA foreign_keys = OFF;
BEGIN TRANSACTION;
CREATE TABLE events (
    match_id TEXT NOT NULL REFERENCES matches (match_id),
    rev      INTEGER NOT NULL CHECK (rev > 0),
    event    TEXT NOT NULL,
    PRIMARY KEY (match_id, rev)
) STRICT, WITHOUT ROWID;
INSERT INTO "events" VALUES('covered',1,'{"rev":1,"by":"me","op":"move","move":"b2e2","at_ms":1798359450485,"revealed":2}');
INSERT INTO "events" VALUES('covered',2,'{"rev":2,"by":"me","op":"move","move":"b7e7","at_ms":1798359450486,"revealed":-3}');
INSERT INTO "events" VALUES('covered',3,'{"rev":3,"by":"me","op":"move","move":"h2h9","at_ms":1798359450488,"revealed":7,"captured_dark":-4}');
INSERT INTO "events" VALUES('early',1,'{"rev":1,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798359450436}');
INSERT INTO "events" VALUES('early',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":604999,"turn":"red"},"at_ms":1798359450437}');
INSERT INTO "events" VALUES('early',3,'{"rev":3,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609998,"black_ms":604999,"turn":"black"},"at_ms":1798359450438}');
INSERT INTO "events" VALUES('early',4,'{"rev":4,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609998,"black_ms":609998,"turn":"red"},"at_ms":1798359450439}');
INSERT INTO "events" VALUES('early',5,'{"rev":5,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":614997,"black_ms":609998,"turn":"black"},"at_ms":1798359450440}');
INSERT INTO "events" VALUES('early',6,'{"rev":6,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":614997,"black_ms":614997,"turn":"red"},"at_ms":1798359450441}');
INSERT INTO "events" VALUES('early',7,'{"rev":7,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":619996,"black_ms":614997,"turn":"black"},"at_ms":1798359450442}');
INSERT INTO "events" VALUES('early',8,'{"rev":8,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":619996,"black_ms":619997,"turn":"red"},"at_ms":1798359450443}');
INSERT INTO "events" VALUES('early',9,'{"rev":9,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":624994,"black_ms":619997,"turn":"black"},"at_ms":1798359450444}');
INSERT INTO "events" VALUES('early',10,'{"rev":10,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":624994,"black_ms":624996,"turn":"red"},"at_ms":1798359450445}');
INSERT INTO "events" VALUES('early',11,'{"rev":11,"by":"me","op":"move","move":"g2h0","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":629993,"black_ms":624996,"turn":"black"},"at_ms":1798359450447}');
INSERT INTO "events" VALUES('early',12,'{"rev":12,"by":"me","op":"move","move":"g7h9","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":629993,"black_ms":629994,"turn":"red"},"at_ms":1798359450448}');
INSERT INTO "events" VALUES('machine',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","at_ms":1798359450498}');
INSERT INTO "events" VALUES('machine',2,'{"rev":2,"by":"cino-engine","op":"move","move":"b9c7","at_ms":1798359450513}');
INSERT INTO "events" VALUES('machine',3,'{"rev":3,"by":"me","op":"pause","at_ms":1798359450514}');
INSERT INTO "events" VALUES('odds',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","at_ms":1798359450481}');
INSERT INTO "events" VALUES('odds',2,'{"rev":2,"by":"me","op":"offer_draw","side":"black","at_ms":1798359450482}');
INSERT INTO "events" VALUES('resigned',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","at_ms":1798359450476}');
INSERT INTO "events" VALUES('resigned',2,'{"rev":2,"by":"me","op":"resign","side":"black","at_ms":1798359450478}');
INSERT INTO "events" VALUES('running',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798359450491}');
INSERT INTO "events" VALUES('running',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":604999,"turn":"red"},"at_ms":1798359450492}');
INSERT INTO "events" VALUES('running',3,'{"rev":3,"by":"me","op":"move","move":"h0g2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":609998,"black_ms":604999,"turn":"black"},"at_ms":1798359450494}');
INSERT INTO "events" VALUES('undo',1,'{"rev":1,"by":"me","op":"move","move":"h2e2","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":600000,"turn":"black"},"at_ms":1798359450427}');
INSERT INTO "events" VALUES('undo',2,'{"rev":2,"by":"me","op":"move","move":"h9g7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604999,"black_ms":604999,"turn":"red"},"at_ms":1798359450429}');
INSERT INTO "events" VALUES('undo',3,'{"rev":3,"by":"me","op":"undo","plies":1,"clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604998,"black_ms":604999,"turn":"black"},"at_ms":1798359450430}');
INSERT INTO "events" VALUES('undo',4,'{"rev":4,"by":"me","op":"move","move":"b9c7","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604998,"black_ms":609998,"turn":"red"},"at_ms":1798359450431}');
INSERT INTO "events" VALUES('undo',5,'{"rev":5,"by":"me","op":"pause","clock":{"control":{"base_s":600,"increment_s":5},"red_ms":604996,"black_ms":609998,"turn":"red"},"at_ms":1798359450433}');
CREATE TABLE matches (
    match_id   TEXT PRIMARY KEY,
    setup      TEXT NOT NULL,
    rev        INTEGER NOT NULL,
    status     TEXT NOT NULL CHECK (status IN ('active', 'paused', 'finished')),
    snapshot   TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL
, edition INTEGER NOT NULL DEFAULT 1, engine TEXT) STRICT;
INSERT INTO "matches" VALUES('undo','{"red":"me","black":"me","ruleset":"casual-v1","control":{"base_s":600,"increment_s":5},"allow_undo":true}',5,'paused','{"v":1,"match_id":"undo","rev":5,"ply":2,"status":"paused","turn":"red","board":[-5,0,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,-4,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h2e2","b9c7"],"legal":[],"check":false,"ruleset":"casual-v1"}',1798359450426,1798359450433,2,NULL);
INSERT INTO "matches" VALUES('early','{"red":"me","black":"me","ruleset":"cxa-2020","control":{"base_s":600,"increment_s":5},"allow_undo":false}',12,'finished','{"v":1,"match_id":"early","rev":12,"ply":12,"status":"finished","turn":"red","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h0g2","h9g7","g2h0","g7h9","h0g2","h9g7","g2h0","g7h9","h0g2","h9g7","g2h0","g7h9"],"legal":[],"check":false,"ruleset":"cxa-2020","reason":"early_repetition","winner":"black"}',1798359450434,1798359450448,2,NULL);
INSERT INTO "matches" VALUES('resigned','{"red":"me","black":"me","ruleset":"wxf-2018","allow_undo":false}',2,'finished','{"v":1,"match_id":"resigned","rev":2,"ply":1,"status":"finished","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h2e2"],"legal":[],"check":false,"ruleset":"wxf-2018","reason":"resign","winner":"red"}',1798359450475,1798359450478,2,NULL);
INSERT INTO "matches" VALUES('odds','{"red":"me","black":"me","ruleset":"casual-v1","allow_undo":false,"initial_board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"initial_turn":"red"}',2,'active','{"v":1,"match_id":"odds","rev":2,"ply":1,"status":"active","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"history":["h2e2"],"legal":["a6a5","a9a7","a9a8","b7a7","b7b3","b7b4","b7b5","b7b6","b7b8","b7c7","b7d7","b7e7","b7f7","b7g7","b9a7","b9c7","c6c5","c9a7","c9e7","d9e8","e6e5","e9e8","f9e8","g6g5","g9e7","g9i7","h7c7","h7d7","h7e7","h7f7","h7g7","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7i7","h9g7","h9i7","i6i5","i9i7","i9i8"],"check":false,"ruleset":"casual-v1","initial_board":[-5,-4,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,0,0,0,6,0,0,0,0,0,0,0,0,0,0,5,0,3,2,1,2,3,4,5],"initial_turn":"red"}',1798359450479,1798359450482,2,NULL);
INSERT INTO "matches" VALUES('covered','{"red":"me","black":"me","ruleset":"co-up-v1","allow_undo":false}',3,'active','{"v":2,"viewer":"public","ruleset":"co-up-v1","match_id":"covered","rev":3,"ply":3,"status":"active","turn":"black","board":[-8,-8,-8,-8,-1,-8,-8,7,-8,0,0,0,0,0,0,0,0,0,0,0,0,0,-3,0,0,-8,0,-8,0,-8,0,-8,0,-8,0,-8,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,8,0,8,0,8,0,8,0,8,0,0,0,0,2,0,0,0,0,0,0,0,0,0,0,0,0,0,8,8,8,8,1,8,8,8,8],"plies":[{"move":"b2e2","revealed":2},{"move":"b7e7","revealed":-3},{"move":"h2h9","revealed":7,"captured":{"was_dark":true}}],"legal":["a6a5","a9a7","a9a8","b9a7","b9c7","c6c5","c9a7","d9e8","e6e5","e7c5","e7g5","e9e8","f9e8","g6g5","g9i7","h7f7","h7g7","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7i7","i6i5","i9h9","i9i7","i9i8"],"check":false,"unseen":{"red":[1,2,2,2,2,4],"black":[2,1,2,2,2,5]}}',1798359450483,1798359450488,1,NULL);
INSERT INTO "matches" VALUES('running','{"red":"me","black":"me","ruleset":"wxf-2018","control":{"base_s":600,"increment_s":5},"allow_undo":false}',3,'active','{"v":1,"match_id":"running","rev":3,"ply":3,"status":"active","turn":"black","board":[-5,-4,-3,-2,-1,-2,-3,0,-5,0,0,0,0,0,0,0,0,0,0,-6,0,0,0,0,-4,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,4,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,0,5],"history":["h2e2","h9g7","h0g2"],"legal":["a6a5","a9a7","a9a8","b7a7","b7b0","b7b3","b7b4","b7b5","b7b6","b7b8","b7c7","b7d7","b7e7","b7f7","b9a7","b9c7","c6c5","c9a7","c9e7","d9e8","e6e5","e9e8","f9e8","g6g5","g7e8","g7h9","g9e7","g9i7","h7h0","h7h1","h7h2","h7h3","h7h4","h7h5","h7h6","h7h8","h7h9","h7i7","i6i5","i9h9","i9i7","i9i8"],"check":false,"ruleset":"wxf-2018"}',1798359450489,1798359450494,2,NULL);
INSERT INTO "matches" VALUES('machine','{"red":"me","black":"cino-engine","ruleset":"casual-v1","allow_undo":false}',3,'paused','{"v":1,"match_id":"machine","rev":3,"ply":2,"status":"paused","turn":"red","board":[-5,0,-3,-2,-1,-2,-3,-4,-5,0,0,0,0,0,0,0,0,0,0,-6,-4,0,0,0,0,-6,0,-7,0,-7,0,-7,0,-7,0,-7,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,0,7,0,7,0,7,0,7,0,7,0,6,0,0,6,0,0,0,0,0,0,0,0,0,0,0,0,0,5,4,3,2,1,2,3,4,5],"history":["h2e2","b9c7"],"legal":[],"check":false,"ruleset":"casual-v1"}',1798359450496,1798359450514,2,'{"side":"black","level":"easy"}');
CREATE TABLE receipts (
    match_id   TEXT NOT NULL REFERENCES matches (match_id),
    identity   TEXT NOT NULL,
    request_id TEXT NOT NULL,
    command    TEXT NOT NULL,
    receipt    TEXT NOT NULL,
    PRIMARY KEY (match_id, identity, request_id)
) STRICT, WITHOUT ROWID;
INSERT INTO "receipts" VALUES('covered','me','r22','{"v":1,"match_id":"covered","expected_rev":0,"request_id":"r22","op":"move","move":"b2e2"}','{"ok":true,"request_id":"r22","applied_rev":1}');
INSERT INTO "receipts" VALUES('covered','me','r23','{"v":1,"match_id":"covered","expected_rev":1,"request_id":"r23","op":"move","move":"b7e7"}','{"ok":true,"request_id":"r23","applied_rev":2}');
INSERT INTO "receipts" VALUES('covered','me','r24','{"v":1,"match_id":"covered","expected_rev":2,"request_id":"r24","op":"move","move":"h2h9"}','{"ok":true,"request_id":"r24","applied_rev":3}');
INSERT INTO "receipts" VALUES('early','me','r10','{"v":1,"match_id":"early","expected_rev":4,"request_id":"r10","op":"move","move":"h0g2"}','{"ok":true,"request_id":"r10","applied_rev":5}');
INSERT INTO "receipts" VALUES('early','me','r11','{"v":1,"match_id":"early","expected_rev":5,"request_id":"r11","op":"move","move":"h9g7"}','{"ok":true,"request_id":"r11","applied_rev":6}');
INSERT INTO "receipts" VALUES('early','me','r12','{"v":1,"match_id":"early","expected_rev":6,"request_id":"r12","op":"move","move":"g2h0"}','{"ok":true,"request_id":"r12","applied_rev":7}');
INSERT INTO "receipts" VALUES('early','me','r13','{"v":1,"match_id":"early","expected_rev":7,"request_id":"r13","op":"move","move":"g7h9"}','{"ok":true,"request_id":"r13","applied_rev":8}');
INSERT INTO "receipts" VALUES('early','me','r14','{"v":1,"match_id":"early","expected_rev":8,"request_id":"r14","op":"move","move":"h0g2"}','{"ok":true,"request_id":"r14","applied_rev":9}');
INSERT INTO "receipts" VALUES('early','me','r15','{"v":1,"match_id":"early","expected_rev":9,"request_id":"r15","op":"move","move":"h9g7"}','{"ok":true,"request_id":"r15","applied_rev":10}');
INSERT INTO "receipts" VALUES('early','me','r16','{"v":1,"match_id":"early","expected_rev":10,"request_id":"r16","op":"move","move":"g2h0"}','{"ok":true,"request_id":"r16","applied_rev":11}');
INSERT INTO "receipts" VALUES('early','me','r17','{"v":1,"match_id":"early","expected_rev":11,"request_id":"r17","op":"move","move":"g7h9"}','{"ok":true,"request_id":"r17","applied_rev":12}');
INSERT INTO "receipts" VALUES('early','me','r6','{"v":1,"match_id":"early","expected_rev":0,"request_id":"r6","op":"move","move":"h0g2"}','{"ok":true,"request_id":"r6","applied_rev":1}');
INSERT INTO "receipts" VALUES('early','me','r7','{"v":1,"match_id":"early","expected_rev":1,"request_id":"r7","op":"move","move":"h9g7"}','{"ok":true,"request_id":"r7","applied_rev":2}');
INSERT INTO "receipts" VALUES('early','me','r8','{"v":1,"match_id":"early","expected_rev":2,"request_id":"r8","op":"move","move":"g2h0"}','{"ok":true,"request_id":"r8","applied_rev":3}');
INSERT INTO "receipts" VALUES('early','me','r9','{"v":1,"match_id":"early","expected_rev":3,"request_id":"r9","op":"move","move":"g7h9"}','{"ok":true,"request_id":"r9","applied_rev":4}');
INSERT INTO "receipts" VALUES('machine','cino-engine','search-abbe9dc738fcf461','{"v":1,"match_id":"machine","expected_rev":1,"request_id":"search-abbe9dc738fcf461","op":"move","move":"b9c7"}','{"ok":true,"request_id":"search-abbe9dc738fcf461","applied_rev":2}');
INSERT INTO "receipts" VALUES('machine','me','r29','{"v":1,"match_id":"machine","expected_rev":0,"request_id":"r29","op":"move","move":"h2e2"}','{"ok":true,"request_id":"r29","applied_rev":1}');
INSERT INTO "receipts" VALUES('machine','me','r30','{"v":1,"match_id":"machine","expected_rev":2,"request_id":"r30","op":"pause"}','{"ok":true,"request_id":"r30","applied_rev":3}');
INSERT INTO "receipts" VALUES('odds','me','r20','{"v":1,"match_id":"odds","expected_rev":0,"request_id":"r20","op":"move","move":"h2e2"}','{"ok":true,"request_id":"r20","applied_rev":1}');
INSERT INTO "receipts" VALUES('odds','me','r21','{"v":1,"match_id":"odds","expected_rev":1,"request_id":"r21","op":"offer_draw"}','{"ok":true,"request_id":"r21","applied_rev":2}');
INSERT INTO "receipts" VALUES('resigned','me','r18','{"v":1,"match_id":"resigned","expected_rev":0,"request_id":"r18","op":"move","move":"h2e2"}','{"ok":true,"request_id":"r18","applied_rev":1}');
INSERT INTO "receipts" VALUES('resigned','me','r19','{"v":1,"match_id":"resigned","expected_rev":1,"request_id":"r19","op":"resign"}','{"ok":true,"request_id":"r19","applied_rev":2}');
INSERT INTO "receipts" VALUES('running','me','r25','{"v":1,"match_id":"running","expected_rev":0,"request_id":"r25","op":"move","move":"h2e2"}','{"ok":true,"request_id":"r25","applied_rev":1}');
INSERT INTO "receipts" VALUES('running','me','r26','{"v":1,"match_id":"running","expected_rev":1,"request_id":"r26","op":"move","move":"h9g7"}','{"ok":true,"request_id":"r26","applied_rev":2}');
INSERT INTO "receipts" VALUES('running','me','r27','{"v":1,"match_id":"running","expected_rev":2,"request_id":"r27","op":"move","move":"h0g2"}','{"ok":true,"request_id":"r27","applied_rev":3}');
INSERT INTO "receipts" VALUES('undo','me','late','{"v":1,"match_id":"undo","expected_rev":0,"request_id":"late","op":"move","move":"h2e2"}','{"ok":false,"request_id":"late","error":"stale_rev"}');
INSERT INTO "receipts" VALUES('undo','me','r1','{"v":1,"match_id":"undo","expected_rev":0,"request_id":"r1","op":"move","move":"h2e2"}','{"ok":true,"request_id":"r1","applied_rev":1}');
INSERT INTO "receipts" VALUES('undo','me','r2','{"v":1,"match_id":"undo","expected_rev":1,"request_id":"r2","op":"move","move":"h9g7"}','{"ok":true,"request_id":"r2","applied_rev":2}');
INSERT INTO "receipts" VALUES('undo','me','r3','{"v":1,"match_id":"undo","expected_rev":2,"request_id":"r3","op":"undo"}','{"ok":true,"request_id":"r3","applied_rev":3}');
INSERT INTO "receipts" VALUES('undo','me','r4','{"v":1,"match_id":"undo","expected_rev":3,"request_id":"r4","op":"move","move":"b9c7"}','{"ok":true,"request_id":"r4","applied_rev":4}');
INSERT INTO "receipts" VALUES('undo','me','r5','{"v":1,"match_id":"undo","expected_rev":4,"request_id":"r5","op":"pause"}','{"ok":true,"request_id":"r5","applied_rev":5}');
CREATE INDEX matches_by_status ON matches (status);
COMMIT;
PRAGMA application_id = 1146385006;
PRAGMA user_version = 3;
