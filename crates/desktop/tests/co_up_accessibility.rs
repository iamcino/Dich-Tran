use dt_desktop::co_up_accessibility::{
    live_squares, read_only_squares, square_label, Delivery, RevealAnnouncements,
};
use dt_protocol::{
    co_up::{CoUpBoard, CoUpPly, CoUpSnapshot, CoUpViewMeta, Viewer},
    EndReason, Id, Move, Side, Square, Status, Winner,
};
use dt_render::{BoardGeometry, Orientation, Rect};
use serde_json::json;

fn square(coord: &str) -> Square {
    format!("{coord}{}", if coord == "a0" { "a1" } else { "a0" })
        .parse::<Move>()
        .unwrap()
        .from()
}

fn truth(secret: i8) -> Vec<CoUpPly> {
    serde_json::from_value(json!([
        {"move":"b2e2","revealed":4},
        {"move":"h7h0","revealed":-5,"captured":{"was_dark":true,"piece":secret}},
        {"move":"e2c1"}
    ]))
    .unwrap()
}

fn snapshot(n: usize, rev: u64, viewer: Viewer, secret: i8) -> CoUpSnapshot {
    let legal = ["b2e2", "h7h0", "e2c1", "h0h1"][n];
    CoUpSnapshot::project(
        CoUpViewMeta {
            match_id: Id::try_from("CU01".to_owned()).unwrap(),
            rev,
            status: Status::Active,
            legal: vec![legal.parse().unwrap()],
            check: false,
            winner: None,
            reason: None,
        },
        viewer,
        &truth(secret)[..n],
    )
    .unwrap()
}

fn geometry(orientation: Orientation) -> BoardGeometry {
    BoardGeometry::fit(
        Rect {
            x: 20.,
            y: 10.,
            width: 720.,
            height: 650.,
        },
        orientation,
    )
    .unwrap()
}

#[test]
fn projected_names_include_both_sealed_sides_without_identity() {
    let initial = CoUpBoard::initial();
    assert_eq!(
        square_label(&initial, square("a0"), true, false, false),
        "Đỏ Quân úp, ô a0, đã chọn"
    );
    assert_eq!(
        square_label(&initial, square("a9"), false, false, false),
        "Đen Quân úp, ô a9"
    );
    assert_eq!(
        square_label(&initial, square("e0"), false, true, false),
        "Đỏ Tướng, ô e0, đang bị chiếu"
    );
    assert_eq!(
        square_label(&initial, square("e2"), false, false, true),
        "Ô e2, trống, đích hợp lệ"
    );
    let shown = snapshot(1, 1, Viewer::Public, 7);
    assert_eq!(
        square_label(&shown.board, square("e2"), false, false, false),
        "Đỏ Mã, ô e2"
    );
    for code in 1..=8 {
        let mut board = vec![0; 90];
        board[0] = code;
        board[89] = -code;
        let board = CoUpBoard::try_from(board).unwrap();
        assert!(square_label(&board, square("a9"), false, false, false).starts_with("Đỏ "));
        assert!(square_label(&board, square("i0"), false, false, false).starts_with("Đen "));
    }
}

#[test]
fn orientation_focus_and_targets_use_canonical_square() {
    let snap = snapshot(0, 0, Viewer::Public, 7);
    let from = square("b2");
    let target = square("e2");
    let mut positions = Vec::new();
    for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
        let geo = geometry(orientation);
        let nodes = live_squares(&snap, geo, Some(from), Some(target), true).unwrap();
        assert_eq!(nodes.len(), 90);
        for n in &nodes {
            assert_eq!(n.square.index(), nodes[n.square.index()].square.index());
            assert!(n.bounds.contains(geo.point(n.square)));
        }
        assert_eq!(nodes.iter().filter(|n| n.focused).count(), 1);
        assert_eq!(nodes[target.index()].square, target);
        assert!(nodes[target.index()].focused);
        assert_eq!(nodes[target.index()].label, "Ô e2, trống, đích hợp lệ");
        assert_eq!(nodes[from.index()].label, "Đỏ Quân úp, ô b2, đã chọn");
        assert!(nodes.iter().all(|n| n.enabled));
        assert_eq!(
            nodes
                .iter()
                .filter(|n| n.label.contains("đích hợp lệ"))
                .count(),
            1
        );
        positions.push(nodes[from.index()].bounds.center());
        for nodes in [
            live_squares(&snap, geo, Some(from), Some(target), false).unwrap(),
            read_only_squares(&snap.board, geo, Some(target)),
        ] {
            assert!(nodes.iter().all(|n| !n.enabled
                && !n.label.contains("đích hợp lệ")
                && !n.label.contains("đã chọn")));
            assert!(nodes[target.index()].focused);
        }
    }
    assert_ne!(positions[0], positions[1]);
}

#[test]
fn announce_committed_mover_once_and_do_not_announce_review_or_reconnect() {
    let start = snapshot(0, 0, Viewer::Public, 7);
    let first = snapshot(1, 1, Viewer::Public, 7);
    let second = snapshot(2, 2, Viewer::Public, 7);
    let third = snapshot(3, 3, Viewer::Public, 7);
    let mut gate = RevealAnnouncements::default();
    assert!(gate.observe(&start, Delivery::Baseline).unwrap().is_none());
    assert!(gate.observe(&first, Delivery::Review).unwrap().is_none());
    let cue = gate.observe(&first, Delivery::Live).unwrap().unwrap();
    assert_eq!(
        (cue.rev, cue.ply, cue.square, cue.revealed),
        (1, 1, square("e2"), 4)
    );
    assert_eq!(cue.announcement, "Quân úp Đỏ lật thành Mã tại ô e2");
    assert!(cue.matches_snapshot(&first));
    assert!(!cue.matches_snapshot(&second));
    assert!(!cue.matches_snapshot(&snapshot(1, 1, Viewer::Red, 7)));
    assert!(gate.observe(&first, Delivery::Live).unwrap().is_none());
    assert!(gate.observe(&start, Delivery::Baseline).unwrap().is_none());
    assert!(gate.observe(&first, Delivery::Live).unwrap().is_none());
    assert!(gate.observe(&start, Delivery::Live).unwrap().is_none());
    assert!(gate
        .observe(&second, Delivery::LiveWhileReviewing)
        .unwrap()
        .is_none());
    assert!(gate.observe(&second, Delivery::Live).unwrap().is_none());
    assert!(gate.observe(&third, Delivery::Live).unwrap().is_none()); // face-up move
    let mut reconnect = RevealAnnouncements::default();
    assert!(reconnect
        .observe(&second, Delivery::Baseline)
        .unwrap()
        .is_none());
    assert!(reconnect
        .observe(&second, Delivery::Live)
        .unwrap()
        .is_none());
    let mut gap = RevealAnnouncements::default();
    assert!(gap.observe(&start, Delivery::Baseline).unwrap().is_none());
    assert!(gap.observe(&second, Delivery::Live).unwrap().is_none());
}

#[test]
fn capture_identity_and_viewer_switch_cannot_leak_through_live_cue() {
    let mut cues = Vec::new();
    let mut boards = Vec::new();
    for viewer in [Viewer::Public, Viewer::Red, Viewer::Black] {
        for secret in [4, 7] {
            let first = snapshot(1, 1, viewer, secret);
            let second = snapshot(2, 2, viewer, secret);
            let mut gate = RevealAnnouncements::default();
            assert!(gate.observe(&first, Delivery::Baseline).unwrap().is_none());
            let cue = gate.observe(&second, Delivery::Live).unwrap().unwrap();
            assert_eq!(cue.announcement, "Quân úp Đen lật thành Xe tại ô h0");
            assert!(cue.matches_snapshot(&second));
            cues.push((cue.rev, cue.ply, cue.square, cue.revealed, cue.announcement));
            boards.push(
                live_squares(&second, geometry(Orientation::RedBelow), None, None, true).unwrap(),
            );
            let switched = snapshot(2, 2, Viewer::Public, secret);
            assert!(gate.observe(&switched, Delivery::Live).unwrap().is_none());
        }
    }
    assert!(cues.windows(2).all(|p| p[0] == p[1]));
    assert!(boards.windows(2).all(|p| p[0] == p[1]));
}

#[test]
fn paused_terminal_retroactive_disclosure_and_invalid_snapshot_are_silent() {
    let mut state = snapshot(2, 2, Viewer::Public, 7);
    let mut gate = RevealAnnouncements::default();
    gate.observe(&state, Delivery::Baseline).unwrap();
    state.rev = 3;
    state.status = Status::Paused;
    state.legal.clear();
    assert!(gate.observe(&state, Delivery::Live).unwrap().is_none());
    assert!(live_squares(
        &state,
        geometry(Orientation::RedBelow),
        Some(square("e2")),
        None,
        true
    )
    .unwrap()
    .iter()
    .all(|n| !n.enabled));
    let terminal = CoUpSnapshot::project(
        CoUpViewMeta {
            match_id: state.match_id.clone(),
            rev: 4,
            status: Status::Finished,
            legal: vec![],
            check: false,
            winner: Some(Winner::Red),
            reason: Some(EndReason::Resign),
        },
        Viewer::Public,
        &truth(7)[..2],
    )
    .unwrap();
    assert!(terminal.plies[1].captured.unwrap().piece.is_some());
    assert!(gate.observe(&terminal, Delivery::Live).unwrap().is_none());
    let mut invalid = terminal;
    invalid.ply = 99;
    assert!(gate.observe(&invalid, Delivery::Live).is_err());
    assert_eq!(state.turn, Side::Red);
}
