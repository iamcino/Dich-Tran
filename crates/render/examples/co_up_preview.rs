//! Render a public fixture only; no Host or playable variant is simulated.
use dt_protocol::co_up::{CoUpBoard, CoUpSnapshot};
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, CoUpFlip, MaterialResponse, Orientation, Rect,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "co-up-preview".to_string());
    std::fs::create_dir_all(&dir)?;
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/co-up-views.json"))?;
    let public = CoUpSnapshot::decode(&serde_json::to_vec(&data["views"][2])?)?;
    let initial = CoUpBoard::initial();
    let geom = BoardGeometry::fit(
        Rect {
            x: 24.,
            y: 24.,
            width: 852.,
            height: 770.,
        },
        Orientation::RedBelow,
    )
    .unwrap();
    let mut painter = BoardPainter::default();
    for (name, board, progress) in [
        ("opening", &initial, None),
        ("flip-early", &public.board, Some(0.2)),
        ("flip-late", &public.board, Some(0.8)),
        ("revealed", &public.board, None),
    ] {
        let mut canvas = Canvas::new(900, 820).unwrap();
        canvas.table_light();
        let last = (name != "opening").then(|| public.plies.last().unwrap());
        painter.paint_co_up(
            &mut canvas,
            geom,
            &BoardView {
                board,
                legal: &[],
                selected: None,
                focus: None,
                last_move: last.map(|p| p.mv),
                drag: None,
                animation: None,
                drag_lift: 0.,
                checked: None,
                selected_response: MaterialResponse::default(),
                pressed_response: None,
            },
            last.and_then(|p| progress.and_then(|t| CoUpFlip::from_committed_ply(p, t))),
        );
        canvas.save_png(format!("{dir}/{name}.png"))?;
    }
    Ok(())
}
