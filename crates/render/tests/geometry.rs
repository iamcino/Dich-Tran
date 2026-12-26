use dt_protocol::{Move, Snapshot, Square};
use dt_render::{BoardGeometry, Orientation, Rect};

#[test]
fn all_90_points_at_six_dpi_scales_in_both_orientations() {
    for scale in [1., 1.25, 1.5, 1.75, 2., 3.] {
        for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
            let area = Rect {
                x: 13. * scale,
                y: 21. * scale,
                width: 610. * scale,
                height: 650. * scale,
            };
            let geometry = BoardGeometry::fit(area, orientation).unwrap();
            let bounds = geometry.bounds();
            for n in 0..90 {
                let s = Square::from_index(n).unwrap();
                let p = geometry.point(s);
                assert_eq!(geometry.square_at(p), Some(s));
                assert!(bounds.contains([
                    p[0] - geometry.pitch() * 0.44,
                    p[1] - geometry.pitch() * 0.44
                ]));
                assert!(bounds.contains([
                    p[0] + geometry.pitch() * 0.44,
                    p[1] + geometry.pitch() * 0.44
                ]));
                assert_eq!(
                    geometry
                        .square_at([p[0] + geometry.pitch() * 0.2, p[1] - geometry.pitch() * 0.2]),
                    Some(s)
                );
            }
            assert!(geometry.square_at([area.x - 20., area.y - 20.]).is_none());
        }
    }
}
#[test]
fn protocol_indices_do_not_change_on_flip() {
    let m: Move = "h2e2".parse().unwrap();
    assert_eq!((m.from().index(), m.to().index()), (70, 67));
    let area = Rect {
        x: 0.,
        y: 0.,
        width: 640.,
        height: 680.,
    };
    let red = BoardGeometry::fit(area, Orientation::RedBelow).unwrap();
    let black = BoardGeometry::fit(area, Orientation::BlackBelow).unwrap();
    assert!(red.point(m.from())[0] > red.point(m.to())[0]);
    assert!(black.point(m.from())[0] < black.point(m.to())[0]);
    assert_eq!(red.square_at(red.point(m.to())), Some(m.to()));
    assert_eq!(black.square_at(black.point(m.to())), Some(m.to()));
}
#[test]
fn dt01_has_all_32_initial_pieces() {
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
    assert_eq!(
        states[0].board.cells().iter().filter(|&&c| c > 0).count(),
        16
    );
    assert_eq!(
        states[0].board.cells().iter().filter(|&&c| c < 0).count(),
        16
    );
    assert_eq!(states[0].legal.len(), 44);
    assert_eq!(states[4].history.len(), 4);
    assert_eq!(states[2].history.len(), 2);
}
