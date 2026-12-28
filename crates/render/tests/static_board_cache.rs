//! A cached board must preserve exact rendering versus a new painter,
//! including orientation, focus, material switches and legal receiving cells.
use dt_protocol::{Move, Snapshot};
use dt_render::{
    han_font, BoardGeometry, BoardMaterial, BoardPainter, BoardView, Canvas, MaterialPair,
    MaterialResponse, Orientation, PieceMaterial, Rect,
};
#[test]
fn stationary_cache_matches_fresh_painter_across_motion_and_context_changes() {
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
    let state = &states[0];
    let mv: Move = "h2e2".parse().unwrap();
    let mut warm = BoardPainter::default();
    let mut frame = Canvas::new(400, 300).unwrap();
    let mut cold_frame = Canvas::new(400, 300).unwrap();
    for (orientation, pair) in [
        (Orientation::RedBelow, MaterialPair::default()),
        (
            Orientation::BlackBelow,
            MaterialPair {
                board: BoardMaterial::Lacquer,
                piece: PieceMaterial::Jade,
            },
        ),
        (
            Orientation::RedBelow,
            MaterialPair {
                board: BoardMaterial::Paper,
                piece: PieceMaterial::CarvedWood,
            },
        ),
        (Orientation::RedBelow, MaterialPair::default()),
    ] {
        warm.set_materials(pair);
        let geometry = BoardGeometry::fit(
            Rect {
                x: 20.,
                y: 70.,
                width: 360.,
                height: 210.,
            },
            orientation,
        )
        .unwrap();
        let from = geometry.point(mv.from());
        let to = geometry.point(mv.to());
        for phase in [0, 1, 2, 5, 6, 7] {
            let dragging = (1..=5).contains(&phase);
            let f = phase as f32 / 5.;
            let point = [
                from[0] + (to[0] - from[0]) * f,
                from[1] + (to[1] - from[1]) * f,
            ];
            let response = MaterialResponse {
                on: f.min(1.),
                press: f.min(1.) * 0.3,
                ..MaterialResponse::default()
            };
            let view = BoardView {
                board: &state.board,
                legal: &state.legal,
                selected: dragging.then_some(mv.from()),
                focus: (phase == 6).then_some(mv.to()),
                last_move: None,
                drag: dragging.then_some((mv.from(), point)),
                animation: None,
                drag_lift: f.min(1.),
                checked: None,
                selected_response: response,
                pressed_response: dragging.then_some((mv.from(), response)),
            };
            let mut fresh = BoardPainter::default();
            fresh.set_materials(pair);
            frame.fill([20, 15, 9, 255]);
            cold_frame.fill([20, 15, 9, 255]);
            warm.paint(&mut frame, geometry, han_font(), &view);
            fresh.paint(&mut cold_frame, geometry, han_font(), &view);
            assert!(
                frame.rgba() == cold_frame.rgba(),
                "phase {phase}, {pair:?}, {orientation:?}"
            );
        }
    }
}

#[test]
fn transparent_frame_replaces_previous_pixels_and_matches_blending() {
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
    let state = &states[0];
    let mv: Move = "h2e2".parse().unwrap();
    let mut reuse = BoardPainter::default();
    let mut canvas = Canvas::new(320, 360).unwrap();
    for (orientation, pair) in [
        (Orientation::RedBelow, MaterialPair::default()),
        (
            Orientation::BlackBelow,
            MaterialPair {
                board: BoardMaterial::Lacquer,
                piece: PieceMaterial::Jade,
            },
        ),
        (Orientation::RedBelow, MaterialPair::default()),
    ] {
        reuse.set_materials(pair);
        let geometry = BoardGeometry::fit(
            Rect {
                x: 10.,
                y: 10.,
                width: 300.,
                height: 340.,
            },
            orientation,
        )
        .unwrap();
        let p = geometry.point(mv.from());
        let q = geometry.point(mv.to());
        for phase in [0, 1, 2, 3, 4] {
            let moving = (1..=3).contains(&phase);
            let t = (phase as f32 / 4.).clamp(0., 1.);
            let view = BoardView {
                board: &state.board,
                legal: &state.legal,
                selected: None,
                focus: (phase == 4).then_some(mv.to()),
                last_move: Some(mv),
                drag: None,
                animation: moving.then_some((
                    mv.from(),
                    [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t],
                    0.30,
                )),
                drag_lift: 0.,
                checked: None,
                selected_response: MaterialResponse::default(),
                pressed_response: None,
            };
            let mut reference = Canvas::new(320, 360).unwrap();
            let mut fresh = BoardPainter::default();
            fresh.set_materials(pair);
            fresh.paint(&mut reference, geometry, han_font(), &view);
            reuse.paint_frame(&mut canvas, geometry, &view);
            assert!(
                canvas.rgba() == reference.rgba(),
                "phase {phase} {orientation:?} {pair:?}"
            );
        }
    }
}
