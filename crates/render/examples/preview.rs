use dt_protocol::Snapshot;
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, MaterialFace, MaterialPart, Orientation, Rect,
    GOLD, INK, IVORY, MUTED,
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
        frame.fill(INK);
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
                x: p(18.),
                y: p(86.),
                width: p(620.),
                height: p(606.),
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
            },
        );
        frame.material_face(
            Rect {
                x: p(650.),
                y: p(86.),
                width: p(426.),
                height: p(606.),
            },
            MaterialFace::lacquer(MaterialPart::Card, true, p(12.), false),
        );
        frame.text(
            &font,
            "Ván DT01 · Cục bộ",
            [p(680.), p(120.)],
            p(16.),
            GOLD,
            false,
        );
        frame.text(
            &font,
            "Đỏ đi trước",
            [p(680.), p(171.)],
            p(25.),
            IVORY,
            false,
        );
        for (y, label, time) in [
            (205., "Đen · Chờ lượt", "10:00"),
            (275., "Đỏ · Đến lượt", "10:00"),
        ] {
            frame.material_face(
                Rect {
                    x: p(680.),
                    y: p(y),
                    width: p(366.),
                    height: p(58.),
                },
                MaterialFace::lacquer(MaterialPart::Well, true, p(7.), false),
            );
            frame.text(&font, label, [p(694.), p(y + 29.)], p(14.), IVORY, false);
            frame.text(&font, time, [p(989.), p(y + 29.)], p(23.), IVORY, true);
        }
        frame.text(&font, "Kỳ phổ", [p(680.), p(370.)], p(17.), IVORY, false);
        frame.line(
            [p(680.), p(390.)],
            [p(1046.), p(390.)],
            p(1.),
            [104, 73, 42, 255],
        );
        frame.text(
            &font,
            "Chưa có nước đi.",
            [p(680.), p(412.)],
            p(15.),
            MUTED,
            false,
        );
        frame.text(&font, "", [p(680.), p(446.)], p(15.), MUTED, false);
        frame.text(
            &font,
            "Chọn quân hoặc kéo đến giao điểm.",
            [p(680.), p(516.)],
            p(14.),
            MUTED,
            false,
        );
        frame.material_face(
            Rect {
                x: p(680.),
                y: p(610.),
                width: p(178.),
                height: p(45.),
            },
            MaterialFace::lacquer(MaterialPart::Key, true, p(7.), false),
        );
        frame.material_face(
            Rect {
                x: p(868.),
                y: p(610.),
                width: p(178.),
                height: p(45.),
            },
            MaterialFace::lacquer(MaterialPart::Key, true, p(7.), false),
        );
        frame.text(&font, "Ván mới", [p(769.), p(632.)], p(17.), IVORY, true);
        frame.text(
            &font,
            "Đi lại",
            [p(957.), p(632.)],
            p(17.),
            [135, 119, 95, 255],
            true,
        );
        frame.save_png(format!("{out}/board-{dpi}.png"))?;
    }
    Ok(())
}
