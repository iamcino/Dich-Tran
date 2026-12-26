use dt_protocol::Snapshot;
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, Orientation, Rect, GOLD, INK, IVORY, MUTED,
    PANEL,
};
use fontdue::{Font, FontSettings};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [font_file, out] = args.as_slice() else {
        return Err("preview <font-file> <output-dir>".into());
    };
    let font = Font::from_bytes(std::fs::read(font_file)?, FontSettings::default())?;
    let states: Vec<Snapshot> =
        serde_json::from_str(include_str!("../../../contracts/states.json"))?;
    std::fs::create_dir_all(out)?;
    for dpi in [100, 125, 150, 175, 200, 300] {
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
        BoardPainter::default().paint(
            &mut frame,
            geo,
            &font,
            &BoardView {
                board: &state.board,
                legal: &state.legal,
                selected: selection,
                focus: None,
                last_move: None,
                drag: None,
            },
        );
        frame.rounded(
            Rect {
                x: p(650.),
                y: p(86.),
                width: p(426.),
                height: p(606.),
            },
            p(18.),
            PANEL,
        );
        frame.text(
            &font,
            "VÁN DT01 / CỤC BỘ",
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
        frame.text(
            &font,
            "Đen  •  10:00",
            [p(680.), p(226.)],
            p(20.),
            IVORY,
            false,
        );
        frame.text(
            &font,
            "Đỏ   •  10:00",
            [p(680.), p(266.)],
            p(20.),
            IVORY,
            false,
        );
        frame.text(
            &font,
            "Chọn quân hoặc kéo thả",
            [p(680.), p(323.)],
            p(15.),
            MUTED,
            false,
        );
        frame.rounded(
            Rect {
                x: p(680.),
                y: p(610.),
                width: p(178.),
                height: p(45.),
            },
            p(10.),
            [68, 48, 30, 255],
        );
        frame.rounded(
            Rect {
                x: p(868.),
                y: p(610.),
                width: p(178.),
                height: p(45.),
            },
            p(10.),
            GOLD,
        );
        frame.text(&font, "Ván mới", [p(769.), p(632.)], p(17.), IVORY, true);
        frame.text(&font, "Đi lại", [p(957.), p(632.)], p(17.), INK, true);
        frame.save_png(format!("{out}/board-{dpi}.png"))?;
    }
    Ok(())
}
