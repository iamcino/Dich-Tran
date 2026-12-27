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

#[test]
fn exact_active_search_binds_snapshot_model_and_reply_kind() {
    let current = snapshot(0);
    let request: EngineRequest = from_value(json!({
        "op":"search", "search_id":"s1", "match_id":"DT01", "rev":0,
        "state":states()[0], "limits":{"time_ms":500,"nodes":100000,"threads":1},
        "model":"baseline"
    }))
    .unwrap();
    let best = json!({"op":"best","search_id":"s1","match_id":"DT01","rev":0,"move":"h2e2",
        "score":{"kind":"cp","value":12},"pv":["h2e2"],"depth":3,"nodes":9800,
        "elapsed_ms":70,"model":"baseline"});
    let event: EngineEvent = from_value(best.clone()).unwrap();
    assert!(event.matches_active_search(&current, Some(&request)));
    assert_eq!(
        event.candidate_for(&current, Some(&request)),
        Some("h2e2".parse().unwrap())
    );
    assert!(
        event.candidate_for(&current, None).is_none(),
        "cancel removes active request instantly"
    );

    let wrong_model: EngineEvent = from_value({
        let mut r = best.clone();
        r["model"] = json!("different");
        r
    })
    .unwrap();
    assert!(!wrong_model.matches_active_search(&current, Some(&request)));
    assert!(wrong_model
        .candidate_for(&current, Some(&request))
        .is_none());
    let mut wrong_pv = best.clone();
    wrong_pv["pv"] = json!(["a3a4"]);
    assert!(from_value::<EngineEvent>(wrong_pv)
        .unwrap()
        .candidate_for(&current, Some(&request))
        .is_none());

    let mut info = best.clone();
    info["op"] = json!("info");
    info.as_object_mut().unwrap().remove("move");
    let info: EngineEvent = from_value(info).unwrap();
    assert!(info.matches_active_search(&current, Some(&request)));
    assert!(
        info.candidate_for(&current, Some(&request)).is_none(),
        "info never moves"
    );
    let cancelled = EngineEvent::Cancelled {
        search_id: "s1".to_owned().try_into().unwrap(),
    };
    assert!(!cancelled.matches_active_search(&current, Some(&request)));
    let cancel = EngineRequest::Cancel {
        search_id: "s1".to_owned().try_into().unwrap(),
    };
    assert!(event.candidate_for(&current, Some(&cancel)).is_none());

    // Rev can change without ply or board changing (pause/resume, draw metadata).
    let mut next = current.clone();
    next.rev += 1;
    assert!(event.candidate_for(&next, Some(&request)).is_none());
    next = current.clone();
    next.ruleset = Ruleset::Cxa2020;
    assert!(
        event.candidate_for(&next, Some(&request)).is_none(),
        "same key but different state"
    );
    next = current.clone();
    next.status = Status::Paused;
    next.legal.clear();
    assert!(event.candidate_for(&next, Some(&request)).is_none());

    let mut new_request = to_value(&request).unwrap();
    new_request["search_id"] = json!("s2");
    assert!(event
        .candidate_for(&current, Some(&from_value(new_request).unwrap()))
        .is_none());
    let mut fallback = best.clone();
    fallback["pv"] = json!([]);
    fallback["depth"] = json!(0);
    assert!(from_value::<EngineEvent>(fallback)
        .unwrap()
        .candidate_for(&current, Some(&request))
        .is_some());
}

#[test]
fn v1_ruleset_and_end_reason_codes() {
    let data: Value = from_slice(include_bytes!("../../../contracts/rulesets.json")).unwrap();
    assert_eq!(data["v"], 1);
    assert_eq!(data["default"], Ruleset::CasualV1.as_str());
    assert_eq!(data["rulesets"], json!(Ruleset::ALL));
    for ruleset in Ruleset::ALL {
        assert_eq!(to_value(ruleset).unwrap(), ruleset.as_str());
        let mut row = states()[0].clone();
        row["ruleset"] = json!(ruleset);
        let state = Snapshot::decode(&to_vec(&row).unwrap()).unwrap();
        assert_eq!(state.ruleset, ruleset);
        assert_eq!(to_value(state).unwrap(), row);
    }
    let mut unknown = states()[0].clone();
    unknown["ruleset"] = json!("unknown-v9");
    assert!(Snapshot::decode(&to_vec(&unknown).unwrap()).is_err());
    for reason in EndReason::ALL {
        assert_eq!(to_value(reason).unwrap(), reason.as_str());
        assert_eq!(EndReason::parse(reason.as_str()), Some(reason));
        let term = &data["end_reasons"][reason.as_str()];
        assert!(term == "draw" || term == "decisive");
        let mut state = snapshot(4);
        state.ruleset = match reason {
            EndReason::EarlyRepetition => Ruleset::Cxa2020,
            EndReason::PerpetualCheck | EndReason::PerpetualChase => Ruleset::Wxf2018,
            _ => Ruleset::CasualV1,
        };
        state.status = Status::Finished;
        state.legal.clear();
        state.winner = Some(if term == "draw" {
            Winner::Draw
        } else {
            Winner::Black
        });
        state.reason = Some(reason.as_str().to_owned());
        assert_eq!(Snapshot::decode(&to_vec(&state).unwrap()).unwrap(), state);
    }
    assert_eq!(
        data["end_reasons"].as_object().unwrap().len(),
        EndReason::ALL.len()
    );
    assert_eq!(EndReason::parse("agent_offline"), None);
}

#[test]
fn tournament_outcomes_match_wire_contract() {
    use dt_rules::{Color, Position};
    for (ruleset, code) in Ruleset::ALL.into_iter().zip([
        dt_rules::Ruleset::CasualV1,
        dt_rules::Ruleset::Wxf2018,
        dt_rules::Ruleset::Cxa2020,
    ]) {
        assert_eq!(ruleset.as_str(), code.as_str());
        assert_eq!(ruleset.as_str().parse::<dt_rules::Ruleset>().unwrap(), code);
    }
    for (pieces, cycle, ruleset, expected, times) in [
        (
            [("e9", -1), ("d0", 1), ("a8", 5), ("i4", -5)],
            "a8a9 e9e8 a9a8 e8e9",
            Ruleset::Wxf2018,
            EndReason::PerpetualCheck,
            4,
        ),
        (
            [("e9", -1), ("d0", 1), ("a8", 5), ("i4", -5)],
            "a8a9 e9e8 a9a8 e8e9",
            Ruleset::Cxa2020,
            EndReason::PerpetualCheck,
            3,
        ),
        (
            [("e9", -1), ("d0", 1), ("a3", 5), ("c5", -4)],
            "a3a5 c5b3 a5a3 b3c5",
            Ruleset::Wxf2018,
            EndReason::PerpetualChase,
            4,
        ),
        (
            [("e9", -1), ("d0", 1), ("a3", 5), ("c5", -4)],
            "a3a5 c5b3 a5a3 b3c5",
            Ruleset::Cxa2020,
            EndReason::PerpetualChase,
            4,
        ),
    ] {
        let mut board = [0; 90];
        for (coordinate, cell) in pieces {
            let mv: dt_rules::Move = format!("{coordinate}{coordinate}").parse().unwrap();
            board[usize::from(mv.from())] = cell;
        }
        let mut position = Position::from_board(board, Color::Red).unwrap();
        let rule = ruleset.as_str().parse().unwrap();
        let outcome = cycle
            .split(' ')
            .cycle()
            .take(20)
            .find_map(|mv| {
                position.try_make(mv.parse().unwrap()).unwrap();
                position.outcome(rule)
            })
            .unwrap();
        assert_eq!(position.repetitions(), times);
        assert_eq!(outcome.winner, dt_rules::Winner::Black);
        assert_eq!(EndReason::parse(outcome.reason.as_str()), Some(expected));
        let s = Snapshot {
            v: V1,
            match_id: "tournament-test".to_owned().try_into().unwrap(),
            rev: position.ply() as u64,
            ply: position.ply() as u32,
            status: Status::Finished,
            turn: if position.turn() == Color::Red {
                Side::Red
            } else {
                Side::Black
            },
            board: position.board().to_vec().try_into().unwrap(),
            history: position
                .moves()
                .map(|m| m.to_string().parse().unwrap())
                .collect(),
            legal: Vec::new(),
            check: position.in_check(),
            ruleset,
            winner: Some(Winner::Black),
            reason: Some(expected.as_str().to_owned()),
            initial_board: Some(board.to_vec().try_into().unwrap()),
            initial_turn: Some(Side::Red),
        };
        assert_eq!(Snapshot::decode(&to_vec(&s).unwrap()).unwrap(), s);
    }
}

#[test]
fn draw_negotiation_wire_roundtrip_is_strict_without_breaking_legacy_host() {
    let f: Value = from_slice(include_bytes!("../../../contracts/draw-negotiation.json")).unwrap();
    for (key, expected) in [
        ("offer", DrawAction::OfferDraw {}),
        ("accept", DrawAction::AnswerDraw { accept: true }),
        ("decline", DrawAction::AnswerDraw { accept: false }),
    ] {
        let row = f[key].clone();
        let command: DrawCommand = from_value(row.clone()).unwrap();
        assert_eq!(command.action, expected);
        assert_eq!(to_value(&command).unwrap(), row);
        assert_eq!(
            from_value::<WireCommand>(row.clone()).unwrap(),
            WireCommand::Draw(command)
        );
        assert!(
            from_value::<Command>(row).is_err(),
            "legacy Game Command decoder must reject a DrawCommand"
        );
    }
    let pending: DrawOffer = from_value(f["pending"].clone()).unwrap();
    assert_eq!(pending.offered_by, Side::Red);
    assert_eq!(pending.offer_rev, 5);
    let legacy = json!({"v":1,"op":"move","match_id":"DT01","expected_rev":0,"request_id":"sample-01","move":"h2e2"});
    assert!(matches!(
        from_value::<WireCommand>(legacy).unwrap(),
        WireCommand::Game(_)
    ));
    let mut bad = f["accept"].clone();
    bad.as_object_mut().unwrap().remove("accept");
    assert!(from_value::<WireCommand>(bad).is_err());
    let mut bad = f["accept"].clone();
    bad["accept"] = json!("true");
    assert!(from_value::<WireCommand>(bad).is_err());
    let mut bad = f["offer"].clone();
    bad["accept"] = json!(true);
    assert!(from_value::<WireCommand>(bad).is_err());
    let mut bad = f["offer"].clone();
    bad["side"] = json!("red");
    assert!(from_value::<WireCommand>(bad).is_err());
}

#[test]
fn new_end_reasons_require_the_correct_winner_and_ruleset() {
    let mut s = snapshot(4);
    s.status = Status::Finished;
    s.legal.clear();
    s.reason = Some("early_repetition".into());
    s.ruleset = Ruleset::Cxa2020;
    s.winner = Some(Winner::Black);
    assert!(s.validate().is_ok());
    s.winner = Some(Winner::Red);
    assert!(s.validate().is_err());
    s.winner = Some(Winner::Black);
    s.ruleset = Ruleset::Wxf2018;
    assert!(s.validate().is_err());
    for code in ["no_winning_chance", "agreement"] {
        s.reason = Some(code.into());
        assert!(s.validate().is_err());
        s.winner = Some(Winner::Draw);
        assert!(s.validate().is_ok());
        s.winner = Some(Winner::Black);
    }
    s.reason = Some("future_reason".into());
    assert!(s.validate().is_ok());
}
