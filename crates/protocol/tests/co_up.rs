use dt_protocol::{
    co_up::*, from_slice, to_vec, Board, Command, EndReason, Id, Receipt, Ruleset, Snapshot,
    Status, Winner,
};
use serde_json::{from_value, json, Value};

fn rows() -> Vec<Value> {
    let data: Value = from_slice(include_bytes!("../../../contracts/co-up-views.json")).unwrap();
    data["views"].as_array().unwrap().clone()
}
fn ply(v: Value) -> CoUpPly {
    from_value(v).unwrap()
}
fn truth(piece: i8) -> Vec<CoUpPly> {
    vec![
        ply(json!({"move":"b2e2","revealed":4})),
        ply(json!({"move":"h7h0","revealed":-5,"captured":{"was_dark":true,"piece":piece}})),
    ]
}
fn meta() -> CoUpViewMeta {
    CoUpViewMeta {
        match_id: Id::try_from("CU01".to_owned()).unwrap(),
        rev: 2,
        status: Status::Active,
        legal: vec!["a3a4".parse().unwrap()],
        check: false,
        winner: None,
        reason: None,
    }
}

#[test]
fn golden_views_match_projected_truth_and_roundtrip() {
    for (row, view) in rows()
        .into_iter()
        .zip([Viewer::Red, Viewer::Black, Viewer::Public])
    {
        let snapshot = CoUpSnapshot::decode(&to_vec(&row).unwrap()).unwrap();
        let projected = CoUpSnapshot::project(meta(), view, &truth(7)).unwrap();
        assert_eq!(snapshot, projected);
        assert_eq!(serde_json::to_value(&projected).unwrap(), row);
        assert_eq!(projected.unseen.black, [2, 2, 2, 1, 2, 5]);
        assert_eq!(projected.board.cells().len(), 90);
    }
    let opening = CoUpBoard::initial();
    assert_eq!(opening.cells().iter().filter(|&&c| c == 8).count(), 15);
    assert_eq!(opening.cells().iter().filter(|&&c| c == -8).count(), 15);
    assert_eq!(opening.cells()[4], -1);
    assert_eq!(opening.cells()[85], 1);
}

#[test]
fn privacy_by_byte_for_state_history_subscription_and_receipt() {
    let a = truth(7);
    let b = truth(4); // same observed move and reveal, a different captured hidden identity.
    for view in [Viewer::Red, Viewer::Public] {
        let left = CoUpSnapshot::project(meta(), view, &a).unwrap();
        let right = CoUpSnapshot::project(meta(), view, &b).unwrap();
        assert_eq!(to_vec(&left).unwrap(), to_vec(&right).unwrap());
        assert_eq!(to_vec(&left.plies).unwrap(), to_vec(&right.plies).unwrap());
        let left_history = left.history_view().unwrap();
        let right_history = right.history_view().unwrap();
        assert_eq!(
            to_vec(&left_history).unwrap(),
            to_vec(&right_history).unwrap()
        );
        assert_eq!(
            CoUpHistory::decode(&to_vec(&left_history).unwrap()).unwrap(),
            left_history
        );
        for seq in [&a[..1], &b[..1]] {
            let mut before = meta();
            before.rev = 1;
            before.legal = vec!["h7h0".parse().unwrap()];
            let first = CoUpSnapshot::project(before, view, seq).unwrap();
            assert_eq!(first.rev, 1);
        }
        // Consecutive projected updates, not the private journal.
        let mut before = meta();
        before.rev = 1;
        before.legal = vec!["h7h0".parse().unwrap()];
        let updates_a = vec![
            CoUpSnapshot::project(before.clone(), view, &a[..1]).unwrap(),
            left,
        ];
        let updates_b = vec![CoUpSnapshot::project(before, view, &b[..1]).unwrap(), right];
        assert_eq!(to_vec(&updates_a).unwrap(), to_vec(&updates_b).unwrap());
    }
    let black_a = CoUpSnapshot::project(meta(), Viewer::Black, &a).unwrap();
    let black_b = CoUpSnapshot::project(meta(), Viewer::Black, &b).unwrap();
    assert_ne!(to_vec(&black_a).unwrap(), to_vec(&black_b).unwrap());
    assert_eq!(black_a.plies[1].captured.unwrap().piece, Some(7));
    assert_eq!(black_b.plies[1].captured.unwrap().piece, Some(4));
    // Receipt remains v1 and independent of what was drawn.
    let receipt: Receipt =
        from_value(json!({"ok":true,"request_id":"black-move-02","applied_rev":2})).unwrap();
    receipt.validate().unwrap();
    assert_eq!(
        serde_json::to_value(&receipt).unwrap(),
        json!({"ok":true,"request_id":"black-move-02","applied_rev":2})
    );
    let command: Command=from_value(json!({"v":1,"op":"move","match_id":"CU01","expected_rev":1,"request_id":"black-move-02","move":"h7h0"})).unwrap();
    assert_eq!(serde_json::to_value(command).unwrap()["v"], 1);
}

#[test]
fn finish_discloses_only_resolved_captures_and_pause_keeps_privacy() {
    let mut paused = meta();
    paused.rev = 3;
    paused.status = Status::Paused;
    paused.legal.clear();
    let view = CoUpSnapshot::project(paused, Viewer::Red, &truth(7)).unwrap();
    assert!(view.plies[1].captured.unwrap().piece.is_none());
    let mut finished = meta();
    finished.rev = 4;
    finished.status = Status::Finished;
    finished.legal.clear();
    finished.winner = Some(Winner::Red);
    finished.reason = Some(EndReason::Resign);
    for viewer in [Viewer::Red, Viewer::Black, Viewer::Public] {
        let end = CoUpSnapshot::project(finished.clone(), viewer, &truth(7)).unwrap();
        assert_eq!(end.plies[1].captured.unwrap().piece, Some(7));
        assert_eq!(end.unseen.red, [2, 2, 1, 2, 2, 4]);
        assert_eq!(
            end.board.cells().iter().filter(|&&p| p.abs() == 8).count(),
            27
        );
    }
    let mut secret_missing = truth(7);
    secret_missing[1].captured.as_mut().unwrap().piece = None;
    assert!(CoUpSnapshot::project(meta(), Viewer::Red, &secret_missing).is_err());
}

#[test]
fn rejects_leak_inconsistent_replay_inventory_and_invalid_version() {
    let red = rows()[0].clone();
    let black = rows()[1].clone();
    let bads = [
        ("leak", {
            let mut r = red.clone();
            r["plies"][1]["captured"]["piece"] = json!(7);
            r
        }),
        ("hidden inventory leak", {
            let mut r = red.clone();
            r["unseen"] = black["unseen"].clone();
            r
        }),
        ("entitled piece missing", {
            let mut r = black.clone();
            r["plies"][1]["captured"]
                .as_object_mut()
                .unwrap()
                .remove("piece");
            r
        }),
        ("wrong reveal sign", {
            let mut r = red.clone();
            r["plies"][0]["revealed"] = json!(-4);
            r
        }),
        ("missing reveal", {
            let mut r = red.clone();
            r["plies"][0].as_object_mut().unwrap().remove("revealed");
            r
        }),
        ("illegal captured identity", {
            let mut r = black.clone();
            r["plies"][1]["captured"]["piece"] = json!(1);
            r
        }),
        ("board mismatch", {
            let mut r = red.clone();
            r["board"][0] = json!(-5);
            r
        }),
        ("turn mismatch", {
            let mut r = red.clone();
            r["turn"] = json!("black");
            r
        }),
        ("same-side destination", {
            let mut r = red.clone();
            r["legal"] = json!(["a3c3"]);
            r
        }),
        ("rev before ply", {
            let mut r = red.clone();
            r["rev"] = json!(1);
            r
        }),
        ("private field", {
            let mut r = red.clone();
            r["secret_bag"] = json!([1, 2, 3]);
            r
        }),
        ("wrong version", {
            let mut r = red.clone();
            r["v"] = json!(1);
            r
        }),
        ("wrong ruleset", {
            let mut r = red.clone();
            r["ruleset"] = json!("wxf-2018");
            r
        }),
    ];
    for (name, bad) in bads {
        assert!(
            CoUpSnapshot::decode(&to_vec(&bad).unwrap()).is_err(),
            "{name}"
        );
    }
    assert!(Snapshot::decode(&to_vec(&red).unwrap()).is_err());
    assert!(Board::try_from(CoUpBoard::initial().cells().to_vec()).is_err());
    assert!(from_value::<Ruleset>(json!("co-up-v1")).is_err());

    let query: CoUpQuery = from_value(
        json!({"op":"view_subscribe","match_id":"CU01","after_rev":1,"viewer":"public"}),
    )
    .unwrap();
    assert_eq!(
        serde_json::to_value(query).unwrap(),
        json!({"op":"view_subscribe","match_id":"CU01","after_rev":1,"viewer":"public"})
    );
}
