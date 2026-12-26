use dt_protocol::*;
use serde_json::{from_value, json, to_value, Value};
fn states() -> Vec<Value> {
    from_slice(include_bytes!("../../../contracts/states.json")).unwrap()
}
fn snapshot(i: usize) -> Snapshot {
    Snapshot::decode(&to_vec(&states()[i]).unwrap()).unwrap()
}

#[test]
fn round_trip_all_fixtures() {
    let data = states();
    assert_eq!(data.len(), 7);
    for (i, row) in data.iter().enumerate() {
        let state = snapshot(i);
        assert_eq!(to_value(&state).unwrap(), *row);
        assert_eq!(state.rev, i as u64);
        if (1..=4).contains(&i) {
            let prev = snapshot(i - 1);
            let mut board = prev.board.cells().to_vec();
            let m = *state.history.last().unwrap();
            assert!(prev.legal.contains(&m));
            board[m.to().index()] = board[m.from().index()];
            board[m.from().index()] = 0;
            assert_eq!(state.board.cells(), board);
        }
    }
    assert_eq!(snapshot(4).board, snapshot(5).board);
    assert_eq!(snapshot(5).board, snapshot(6).board);
    assert_eq!(snapshot(6).ply, 4);
}

#[test]
fn notation() {
    for n in 0..90 {
        let sq = Square::from_index(n).unwrap();
        assert_eq!(sq.index(), n as usize);
        let to = if n == 81 { "i9" } else { "a0" };
        let m: Move = format!("{sq}{to}").parse().unwrap();
        assert_eq!(m.from(), sq);
    }
    let m: Move = "h2e2".parse().unwrap();
    assert_eq!((m.from().index(), m.to().index()), (70, 67));
    assert!(Square::from_index(90).is_none());
    for bad in ["a0a0", "j0h3", "a2c", "b3漢", "A2a3", "a/b0", "h2e22"] {
        assert!(bad.parse::<Move>().is_err());
    }
}

#[test]
fn reject_bad_state() {
    for (key, v) in [
        ("v", json!(2)),
        ("turn", json!("green")),
        ("board", json!([0])),
        ("board", json!(vec![8; 90])),
        ("status", json!("paused")),
        ("ply", json!(1)),
        ("match_id", json!(" ")),
        ("initial_turn", json!("red")),
        ("winner", json!("draw")),
    ] {
        let mut row = states()[0].clone();
        row[key] = v;
        assert!(Snapshot::decode(&to_vec(&row).unwrap()).is_err(), "{key}");
    }
    let mut s = snapshot(5);
    s.status = Status::Finished;
    assert!(s.validate().is_err());
    s.winner = Some(Winner::Red);
    s.reason = Some("mate".into());
    s.validate().unwrap();
}

#[test]
fn commands_and_receipts() {
    let mut cmd = json!({"v":1,"op":"move","match_id":"DT01","expected_rev":0,"request_id":"sample-01","move":"h2e2"});
    assert_eq!(
        to_value(from_value::<Command>(cmd.clone()).unwrap()).unwrap(),
        cmd
    );
    cmd.as_object_mut().unwrap().remove("move");
    assert!(from_value::<Command>(cmd.clone()).is_err());
    for op in ["pause", "resume", "undo", "resign"] {
        cmd["op"] = json!(op);
        assert_eq!(
            to_value(from_value::<Command>(cmd.clone()).unwrap()).unwrap(),
            cmd
        )
    }
    cmd["v"] = json!(3);
    assert!(from_value::<Command>(cmd).is_err());
    for receipt in [
        json!({"ok":true,"request_id":"sample-01","applied_rev":1}),
        json!({"ok":false,"request_id":"sample-01","error":"id_conflict"}),
    ] {
        let r: Receipt = from_value(receipt.clone()).unwrap();
        r.validate().unwrap();
        assert_eq!(to_value(r).unwrap(), receipt);
    }
}
#[test]
fn reject_stale_or_cancelled_best() {
    let best = json!({"op":"best","search_id":"s1","match_id":"DT01","rev":0,"move":"h2e2","score":{"kind":"cp","value":12},"pv":["h2e2"],"depth":3,"nodes":9800,"elapsed_ms":70,"model":"baseline"});
    let id = Id::try_from("s1".to_owned()).unwrap();
    let e: EngineEvent = from_value(best.clone()).unwrap();
    assert_eq!(to_value(&e).unwrap(), best);
    assert_eq!(
        e.candidate(&snapshot(0), &id),
        Some("h2e2".parse().unwrap())
    );
    assert!(e.candidate(&snapshot(1), &id).is_none());
    for (key, v) in [
        ("search_id", "other"),
        ("match_id", "other"),
        ("move", "a0a9"),
    ] {
        let mut b = best.clone();
        b[key] = json!(v);
        assert!(from_value::<EngineEvent>(b)
            .unwrap()
            .candidate(&snapshot(0), &id)
            .is_none());
    }
    assert!(EngineEvent::Cancelled {
        search_id: id.clone()
    }
    .candidate(&snapshot(0), &id)
    .is_none());
}
#[test]
fn search_limits_and_binding() {
    let mut req = json!({"op":"search","search_id":"s1","match_id":"DT01","rev":0,"state":states()[0],"limits":{"time_ms":500,"nodes":100000,"threads":1},"model":"baseline"});
    from_value::<EngineRequest>(req.clone())
        .unwrap()
        .validate()
        .unwrap();
    req["rev"] = json!(1);
    assert!(from_value::<EngineRequest>(req.clone())
        .unwrap()
        .validate()
        .is_err());
    req["limits"]["threads"] = json!(0);
    assert!(from_value::<EngineRequest>(req).is_err());
}
