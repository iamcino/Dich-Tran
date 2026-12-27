//! Board-only CPU raster benchmark. No window, GPU, frame presentation,
//! application event loop, or claim about native display latency.
use dt_protocol::{Move, Snapshot};
use dt_render::{
    han_font, BoardGeometry, BoardPainter, BoardView, Canvas, MaterialResponse, Orientation, Rect,
};
use std::{hint::black_box, time::Instant};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json"))?;
    let state = &states[0];
    let mv: Move = "h2e2".parse()?;
    for (w, h) in [(760, 520), (1100, 720), (1520, 1040)] {
        let geometry = BoardGeometry::fit(
            Rect {
                x: 20.,
                y: 112.,
                width: w as f32 - 40.,
                height: h as f32 - 214.,
            },
            Orientation::RedBelow,
        )
        .ok_or("geometry")?;
        let mut painter = BoardPainter::default();
        let mut canvas = Canvas::new(w, h).ok_or("canvas")?;
        let mut paint = |frame: i32| {
            canvas.fill([20, 15, 9, 255]);
            let moving = frame >= 0;
            let t = if moving {
                (frame % 20) as f32 / 19.
            } else {
                0.
            };
            let from = geometry.point(mv.from());
            let to = geometry.point(mv.to());
            let r = MaterialResponse {
                on: t,
                press: t * 0.4,
                hover: 0.,
                touch: [0.42, 0.42],
            };
            painter.paint(
                &mut canvas,
                geometry,
                han_font(),
                &BoardView {
                    board: &state.board,
                    legal: &state.legal,
                    selected: moving.then_some(mv.from()),
                    focus: None,
                    last_move: None,
                    drag: moving.then_some((
                        mv.from(),
                        [
                            from[0] + (to[0] - from[0]) * t,
                            from[1] + (to[1] - from[1]) * t,
                        ],
                    )),
                    animation: None,
                    drag_lift: 1.,
                    checked: None,
                    selected_response: r,
                    pressed_response: moving.then_some((mv.from(), r)),
                },
            );
            black_box(canvas.rgba());
        };
        let start = Instant::now();
        paint(-1);
        let cold = start.elapsed().as_secs_f64() * 1000.;
        for (name, mode) in [("cached-rest", false), ("changing-drag", true)] {
            let mut times = Vec::new();
            for frame in 0..60 {
                let start = Instant::now();
                paint(if mode { frame } else { -1 });
                times.push(start.elapsed().as_secs_f64() * 1000.);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "{w}x{h} {name} p50={:.2} ms p95={:.2} ms cold={cold:.2} ms",
                times[30], times[56]
            );
        }
    }
    Ok(())
}
