use dt_protocol::{
    co_up::{CoUpBoard, CoUpPly, CoUpSnapshot, CoUpViewMeta, Viewer},
    Id, Status,
};
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, CoUpFlip, MaterialResponse, Orientation, Rect,
};
use serde_json::json;

fn sample(secret: i8, face: i8) -> CoUpSnapshot {
    let plies: Vec<CoUpPly> = serde_json::from_value(json!([
        {"move":"b2e2","revealed":4},
        {"move":"h7h0","revealed":face,"captured":{"was_dark":true,"piece":secret}}
    ]))
    .unwrap();
    CoUpSnapshot::project(
        CoUpViewMeta {
            match_id: Id::try_from("CU01".to_owned()).unwrap(),
            rev: 2,
            status: Status::Active,
            legal: vec!["a3a4".parse().unwrap()],
            check: false,
            winner: None,
            reason: None,
        },
        Viewer::Public,
        &plies,
    )
    .unwrap()
}

fn render(
    painter: &mut BoardPainter,
    snapshot: &CoUpSnapshot,
    progress: Option<f32>,
    transit: bool,
) -> Canvas {
    let geom = BoardGeometry::fit(
        Rect {
            x: 0.,
            y: 0.,
            width: 700.,
            height: 660.,
        },
        Orientation::RedBelow,
    )
    .unwrap();
    let mut canvas = Canvas::new(700, 660).unwrap();
    canvas.table_light();
    let last = snapshot.plies.last().unwrap();
    let flip = progress.and_then(|p| CoUpFlip::from_committed_ply(last, p));
    painter.paint_co_up(
        &mut canvas,
        geom,
        &BoardView {
            board: &snapshot.board,
            legal: &snapshot.legal,
            selected: None,
            focus: None,
            last_move: Some(last.mv),
            drag: None,
            animation: transit.then_some((last.mv.to(), geom.point(last.mv.from()), 0.12)),
            drag_lift: 0.,
            checked: None,
            selected_response: MaterialResponse::default(),
            pressed_response: None,
        },
        flip,
    );
    canvas
}

#[test]
fn sealed_pieces_never_use_identity_glyph() {
    assert_eq!(dt_render::piece_glyph(8), None);
    assert_eq!(dt_render::piece_glyph(-8), None);
    let board = CoUpBoard::initial();
    let geom = BoardGeometry::fit(
        Rect {
            x: 0.,
            y: 0.,
            width: 700.,
            height: 660.,
        },
        Orientation::RedBelow,
    )
    .unwrap();
    let mut canvas = Canvas::new(700, 660).unwrap();
    let mut painter = BoardPainter::default();
    for glaze in [false, true] {
        painter.dark_glaze(glaze);
        painter.paint_co_up(
            &mut canvas,
            geom,
            &BoardView {
                board: &board,
                legal: &[],
                selected: Some("a3a4".parse::<dt_protocol::Move>().unwrap().from()),
                focus: None,
                last_move: None,
                drag: None,
                animation: None,
                drag_lift: 0.,
                checked: None,
                selected_response: MaterialResponse::selected(),
                pressed_response: None,
            },
            None,
        );
        assert!(canvas.rgba().iter().any(|p| *p != 0));
    }
}

#[test]
fn projected_render_does_not_leak_hidden_capture() {
    let a = sample(7, -5);
    let b = sample(4, -5);
    assert_eq!(a, b);
    let mut painter = BoardPainter::default();
    for progress in [None, Some(0.), Some(0.3), Some(0.7), Some(1.)] {
        let left = render(&mut painter, &a, progress, false);
        let right = render(&mut painter, &b, progress, false);
        assert_eq!(left.rgba(), right.rgba());
    }
}

#[test]
fn committed_reveal_only_shows_face_after_flip_midpoint() {
    let a = sample(7, -5);
    let b = sample(7, -4);
    let mut painter = BoardPainter::default();
    for (progress, transit) in [(0.15, false), (0.45, false), (0.9, true)] {
        let left = render(&mut painter, &a, Some(progress), transit);
        let right = render(&mut painter, &b, Some(progress), transit);
        assert_eq!(left.rgba(), right.rgba());
    }
    let left = render(&mut painter, &a, Some(0.85), false);
    let right = render(&mut painter, &b, Some(0.85), false);
    assert_ne!(left.rgba(), right.rgba());
    let final_pose = render(&mut painter, &a, Some(1.), false);
    assert!(
        final_pose.rgba() == render(&mut painter, &a, None, false).rgba(),
        "completed flip must match normal public face"
    );
}
