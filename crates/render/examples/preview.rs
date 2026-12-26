use dt_protocol::Snapshot;
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, MaterialFace, MaterialPart, Orientation, Rect,
    GOLD, IVORY, MUTED,
};
use fontdue::{Font, FontSettings};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 || args.len() > 4 {
        return Err("preview <font-file> <output-dir> [100|all] [dark]".into());
    }
    let font_file = &args[0];
    let out = &args[1];
    let dark = args.iter().any(|a| a == "dark");
    let scales: Vec<u32> = if args.iter().any(|a| a == "100") {
        vec![100]
    } else {
        vec![100, 125, 150, 175, 200, 300]
    };
    let font = Font::from_bytes(std::fs::read(font_file)?, FontSettings::default())?;
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json"))?;
    std::fs::create_dir_all(out)?;
    for dpi in scales {
        let s = dpi as f32 / 100.;
        let p = |x: f32| x * s;
        let w = p(1100.) as u32;
        let h = p(720.) as u32;
        let mut frame = Canvas::new(w, h).ok_or("canvas allocation")?;
        frame.table_light();
        frame.text(&font, "Dịch Trận", [p(26.), p(35.)], p(30.), IVORY, false);
        frame.text(
            &font,
            "SỞ HÀ · HÁN GIỚI",
            [p(270.), p(35.)],
            p(15.),
            GOLD,
            false,
        );
        frame.line(
            [p(24.), p(65.)],
            [p(1076.), p(65.)],
            p(1.),
            [101, 75, 44, 255],
        );
        let geo = BoardGeometry::fit(
            Rect {
                x: p(20.),
                y: p(112.),
                width: p(1060.),
                height: p(506.),
            },
            Orientation::RedBelow,
        )
        .unwrap();
        let state = &states[0];
        let selection = Some("h2e2".parse::<dt_protocol::Move>()?.from());
        let mut painter = BoardPainter::default();
        painter.dark_glaze(dark);
        painter.paint(
            &mut frame,
            geo,
            &font,
            &BoardView {
                board: &state.board,
                legal: &state.legal,
                selected: selection,
                focus: None,
                last_move: state.history.last().copied(),
                drag: None,
                animation: None,
                drag_lift: 0.,
                checked: None,
                selected_response: dt_render::MaterialResponse::selected(),
                pressed_response: None,
            },
        );
        for (y, label, status) in [(71., "Đen", "Chờ"), (626., "Đỏ", "Đến lượt")] {
            frame.material_face(
                Rect {
                    x: p(415.),
                    y: p(y),
                    width: p(270.),
                    height: p(40.),
                },
                MaterialFace::lacquer(MaterialPart::Well, true, p(7.), false),
            );
            frame.text(&font, label, [p(446.), p(y + 20.)], p(15.), IVORY, false);
            frame.text(&font, status, [p(500.), p(y + 20.)], p(12.), MUTED, false);
            frame.text(&font, "10:00", [p(632.), p(y + 20.)], p(22.), IVORY, true);
        }
        frame.text(
            &font,
            "Ván DT01 · 0 nước",
            [p(550.), p(693.)],
            p(14.),
            GOLD,
            true,
        );
        for (x, w, label) in [(20., 105., "Tạm dừng"), (948., 132., "Kỳ phổ · Cài đặt")]
        {
            frame.material_face(
                Rect {
                    x: p(x),
                    y: p(665.),
                    width: p(w),
                    height: p(36.),
                },
                MaterialFace::lacquer(MaterialPart::Key, true, p(7.), false),
            );
            frame.text(&font, label, [p(x + w / 2.), p(683.)], p(14.), IVORY, true);
        }
        frame.save_png(format!("{out}/board-{dpi}.png"))?;
    }
    Ok(())
}
