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

#[test]
fn traditional_inscriptions_are_distinct_on_both_sides_and_font_has_all_glyphs() {
    let red = ['帥', '仕', '相', '傌', '俥', '炮', '兵'];
    let black = ['將', '士', '象', '馬', '車', '砲', '卒'];
    for n in 1..=7 {
        assert_eq!(dt_render::piece_glyph(n), Some(red[(n - 1) as usize]));
        assert_eq!(dt_render::piece_glyph(-n), Some(black[(n - 1) as usize]));
    }
    assert_eq!(dt_render::piece_glyph(0), None);
    assert_eq!(dt_render::piece_glyph(i8::MIN), None);
    let font = dt_render::han_font();
    for ch in red.into_iter().chain(black).chain(['楚', '河', '漢', '界']) {
        assert_ne!(font.lookup_glyph_index(ch), 0, "missing glyph {ch}");
        let (metrics, pixels) = font.rasterize(ch, 36.);
        assert!(
            metrics.width > 5 && metrics.height > 5 && pixels.iter().any(|&p| p > 0),
            "empty glyph {ch}"
        );
    }
}

#[test]
fn exact_dt01_cannon_targets_from_handoff() {
    use dt_render::{targets, TargetMark};
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json")).unwrap();
    let state = &states[0];
    let source = "h2e2".parse::<Move>().unwrap().from();
    let marks = targets(&state.board, &state.legal, source);
    let mut empty = marks
        .iter()
        .filter_map(|m| match m {
            TargetMark::Empty(s) => Some(s.to_string()),
            _ => None,
        })
        .collect::<Vec<_>>();
    empty.sort();
    assert_eq!(
        empty,
        ["c2", "d2", "e2", "f2", "g2", "h1", "h3", "h4", "h5", "h6", "i2"]
    );
    let captures = marks
        .iter()
        .filter_map(|m| match m {
            TargetMark::Capture(s) => Some(s.to_string()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(captures, ["h9"]);
    let area = Rect {
        x: 10.,
        y: 10.,
        width: 620.,
        height: 660.,
    };
    for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
        let geo = BoardGeometry::fit(area, orientation).unwrap();
        for mark in &marks {
            let sq = match mark {
                TargetMark::Empty(s) | TargetMark::Capture(s) => *s,
            };
            assert_eq!(geo.square_at(geo.point(sq)), Some(sq));
        }
    }
}

#[test]
fn perspective_widens_near_edge_and_keyboard_moves_exactly_one_point() {
    let area = Rect {
        x: 0.,
        y: 0.,
        width: 800.,
        height: 640.,
    };
    for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
        let g = BoardGeometry::fit(area, orientation).unwrap();
        assert!(
            g.project(8., 9.)[0] - g.project(0., 9.)[0]
                > g.project(8., 0.)[0] - g.project(0., 0.)[0]
        );
        for n in 0..90 {
            let sq = Square::from_index(n).unwrap();
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if let Some(next) = g.neighbor(sq, dx, dy) {
                    assert_eq!(g.square_at(g.point(next)), Some(next));
                    assert_eq!(g.neighbor(next, -dx, -dy), Some(sq));
                }
            }
        }
    }
}

#[test]
fn compact_touch_projection_preserves_all_intersections() {
    for width in [305., 375., 390.] {
        let area = Rect {
            x: 4.,
            y: 4.,
            width: width - 8.,
            height: width * 1.12,
        };
        for orientation in [Orientation::RedBelow, Orientation::BlackBelow] {
            let geo = BoardGeometry::fit_for_touch(area, orientation, true).unwrap();
            for n in 0..90 {
                let sq = Square::from_index(n).unwrap();
                let p = geo.point(sq);
                assert_eq!(geo.square_at(p), Some(sq));
                assert_eq!(
                    geo.square_at([p[0] + geo.pitch() * 0.20, p[1] - geo.pitch() * 0.20]),
                    Some(sq)
                );
            }
            assert!(geo.scale_at(geo.project(4., 0.)) > 0.90);
        }
    }
}
