#![forbid(unsafe_code)]
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod brand;
mod gpu;
mod model;

use brand::Brand;
use dt_host::TimeControl;
use dt_protocol::{Action, Ruleset, Side, Square, Status, Winner};
use dt_render::{
    BoardGeometry, BoardPainter, BoardView, Canvas, MaterialFace, MaterialPart, Orientation, Rect,
    GOLD, INK, IVORY, JADE, MUTED,
};
use fontdue::{Font, FontSettings};
use gpu::Gpu;
use model::{clock_seconds, GameModel};
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Icon, Window, WindowId},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Click {
    New,
    Continue,
    Home,
    Standard,
    Rapid,
    Blitz,
    Casual,
    Wxf,
    Cxa,
    Pause,
    Undo,
    Resign,
    Previous,
    Next,
    Live,
    Flip,
    Glaze,
    ConfirmResign,
    CancelResign,
}
#[derive(Clone, Copy)]
struct Hit {
    rect: Rect,
    action: Click,
}
struct Layout {
    scale: f32,
    panel: Rect,
    geo: BoardGeometry,
}
impl Layout {
    fn new(size: PhysicalSize<u32>, dpi: f64, orientation: Orientation) -> Option<Self> {
        let w = size.width as f32;
        let h = size.height as f32;
        let s = (dpi as f32).min(w / 1040.).min(h / 700.).max(0.45);
        let margin = 20. * s;
        let top = 76. * s;
        let gap = 18. * s;
        let rail = (w * 0.34).max(310. * s).min(w * 0.43);
        let panel = Rect {
            x: w - margin - rail,
            y: top,
            width: rail,
            height: h - top - margin,
        };
        let geo = BoardGeometry::fit(
            Rect {
                x: margin,
                y: top,
                width: panel.x - margin - gap,
                height: panel.height,
            },
            orientation,
        )?;
        Some(Self {
            scale: s,
            panel,
            geo,
        })
    }
}
/// The actual Cino material is rest-painted once per size and reused. Press
/// is the only transient variant; no animation or GPU frames in idle state.
#[derive(Default)]
struct Faces {
    cache: Vec<(FaceKey, Canvas)>,
}
#[derive(Clone, PartialEq, Eq)]
struct FaceKey {
    w: u32,
    h: u32,
    radius: u32,
    part: MaterialPart,
    on: bool,
}
impl Faces {
    fn draw(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        part: MaterialPart,
        radius: f32,
        on: bool,
        touch: Option<(f32, f32)>,
    ) {
        if touch.is_some() {
            let mut style = MaterialFace::lacquer(part, true, radius, on);
            style.press = 1.;
            style.touch = touch;
            c.material_face(r, style);
            return;
        }
        let key = FaceKey {
            w: r.width.round().max(1.) as u32,
            h: r.height.round().max(1.) as u32,
            radius: radius.round() as u32,
            part,
            on,
        };
        let ix = self.cache.iter().position(|(k, _)| *k == key);
        let ix = if let Some(ix) = ix {
            ix
        } else {
            if self.cache.len() >= 40 {
                self.cache.clear();
            }
            let pad = 24u32;
            let Some(mut pic) = Canvas::new(key.w + 2 * pad, key.h + 2 * pad) else {
                return;
            };
            pic.material_face(
                Rect {
                    x: pad as f32,
                    y: pad as f32,
                    width: key.w as f32,
                    height: key.h as f32,
                },
                MaterialFace::lacquer(part, true, key.radius as f32, on),
            );
            self.cache.push((key, pic));
            self.cache.len() - 1
        };
        c.blit(
            &self.cache[ix].1,
            (r.x - 24.).round() as i32,
            (r.y - 24.).round() as i32,
        );
    }
}
struct App {
    model: GameModel,
    font: Font,
    heading: Font,
    numbers: Font,
    brand: Brand,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    board: BoardPainter,
    faces: Faces,
    orientation: Orientation,
    dark_glaze: bool,
    pointer: [f32; 2],
    pointer_down: Option<[f32; 2]>,
    pressed: Option<Click>,
    drag_origin: Option<Square>,
    focus: Option<Square>,
    focus_button: Option<usize>,
    hits: Vec<Hit>,
    occluded: bool,
    confirm_resign: bool,
    tick: Instant,
    fatal: Option<String>,
    retry_frame: bool,
    metrics: Option<std::io::BufWriter<std::fs::File>>,
    started: Instant,
}
impl App {
    fn request(&self) {
        if !self.occluded {
            if let Some(w) = &self.window {
                w.request_redraw();
            }
        }
    }
    fn layout(&self) -> Option<Layout> {
        let w = self.window.as_ref()?;
        Layout::new(w.inner_size(), w.scale_factor(), self.orientation)
    }
    fn action(&mut self, action: Click) {
        let result: Result<(), Box<dyn std::error::Error>> = (|| {
            match action {
                Click::New => {
                    if self.model.home {
                        self.model.start_new()?;
                    } else {
                        self.model.return_live();
                        self.model.home = true;
                    }
                }
                Click::Continue => {
                    self.model.home = false;
                    self.model.return_live();
                }
                Click::Home => {
                    self.model.return_live();
                    self.model.home = true;
                }
                Click::Standard => self.model.time = TimeControl::STANDARD,
                Click::Rapid => {
                    if self.model.ruleset != Ruleset::Cxa2020 {
                        self.model.time = TimeControl::RAPID;
                    }
                }
                Click::Blitz => {
                    if self.model.ruleset != Ruleset::Cxa2020 {
                        self.model.time = TimeControl::BLITZ;
                    }
                }
                Click::Casual => self.model.ruleset = Ruleset::CasualV1,
                Click::Wxf => self.model.ruleset = Ruleset::Wxf2018,
                Click::Cxa => {
                    self.model.ruleset = Ruleset::Cxa2020;
                    self.model.time = TimeControl::STANDARD;
                }
                Click::Pause => {
                    if let Some(s) = self.model.snapshot() {
                        match s.status {
                            Status::Active => self.model.intent(Action::Pause {})?,
                            Status::Paused => self.model.intent(Action::Resume {})?,
                            Status::Finished => {}
                        }
                    }
                }
                Click::Undo => self.model.intent(Action::Undo {})?,
                Click::Resign => self.confirm_resign = true,
                Click::ConfirmResign => {
                    self.confirm_resign = false;
                    self.model.intent(Action::Resign {})?;
                }
                Click::CancelResign => self.confirm_resign = false,
                Click::Previous => self.model.review_back(),
                Click::Next => self.model.review_forward(),
                Click::Live => self.model.return_live(),
                Click::Flip => {
                    self.orientation = match self.orientation {
                        Orientation::RedBelow => Orientation::BlackBelow,
                        Orientation::BlackBelow => Orientation::RedBelow,
                    }
                }
                Click::Glaze => {
                    self.dark_glaze = !self.dark_glaze;
                    self.board.dark_glaze(self.dark_glaze);
                }
            }
            Ok(())
        })();
        if let Err(e) = result {
            self.model.message = e.to_string();
        }
        self.request();
    }
    fn begin_pointer(&mut self) {
        self.focus_button = None;
        self.pointer_down = Some(self.pointer);
        self.pressed = self
            .hits
            .iter()
            .find(|h| h.rect.contains(self.pointer))
            .map(|h| h.action);
        self.drag_origin = None;
        if self.pressed.is_none()
            && !self.model.home
            && !self.confirm_resign
            && self.model.review.is_none()
        {
            if let Some(sq) = self.layout().and_then(|l| l.geo.square_at(self.pointer)) {
                if self
                    .model
                    .snapshot()
                    .is_some_and(|s| s.legal.iter().any(|m| m.from() == sq))
                {
                    self.drag_origin = Some(sq);
                    self.model.selected = Some(sq);
                }
            }
        }
        self.request();
    }
    fn release_pointer(&mut self) {
        let released = self
            .hits
            .iter()
            .find(|h| h.rect.contains(self.pointer))
            .map(|h| h.action);
        if let (Some(pressed), Some(action)) = (self.pressed.take(), released) {
            if pressed == action {
                self.action(action);
            }
        } else if let Some(down) = self.pointer_down.take() {
            if !self.model.home && !self.confirm_resign {
                let target = self.layout().and_then(|l| l.geo.square_at(self.pointer));
                if let Some(sq) = target {
                    let moved = (down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > 5.;
                    let r = if moved {
                        if let Some(from) = self.drag_origin {
                            self.model.drag_to(from, sq)
                        } else {
                            Ok(())
                        }
                    } else {
                        self.model.choose(sq)
                    };
                    if let Err(e) = r {
                        self.model.message = e.to_string();
                    }
                }
            }
        }
        self.pointer_down = None;
        self.drag_origin = None;
        self.request();
    }
    fn drag_preview(&self) -> Option<(Square, [f32; 2])> {
        let from = self.drag_origin?;
        let down = self.pointer_down?;
        ((down[0] - self.pointer[0]).hypot(down[1] - self.pointer[1]) > 5.)
            .then_some((from, self.pointer))
    }
    fn keyboard(&mut self, key: KeyCode) {
        if key == KeyCode::Escape {
            if self.confirm_resign {
                self.confirm_resign = false;
            } else if self.model.review.is_some() {
                self.model.return_live();
            } else {
                self.model.selected = None;
                self.focus = None;
                self.focus_button = None;
            }
            self.request();
            return;
        }
        if key == KeyCode::Tab && !self.hits.is_empty() {
            self.focus_button = Some(self.focus_button.map_or(0, |n| (n + 1) % self.hits.len()));
            self.focus = None;
            self.request();
            return;
        }
        if matches!(key, KeyCode::Enter | KeyCode::Space) {
            if let Some(action) = self
                .focus_button
                .and_then(|i| self.hits.get(i))
                .map(|h| h.action)
            {
                self.action(action);
                return;
            }
            if self.model.home {
                self.action(Click::New);
                return;
            }
            if let Some(sq) = self.focus {
                if let Err(e) = self.model.choose(sq) {
                    self.model.message = e.to_string();
                }
                self.request();
            }
            return;
        }
        if self.model.home {
            return;
        }
        let dir = match key {
            KeyCode::ArrowLeft => Some([-1., 0.]),
            KeyCode::ArrowRight => Some([1., 0.]),
            KeyCode::ArrowUp => Some([0., -1.]),
            KeyCode::ArrowDown => Some([0., 1.]),
            _ => None,
        };
        if let (Some(dir), Some(l)) = (dir, self.layout()) {
            self.focus_button = None;
            let start = self
                .focus
                .unwrap_or_else(|| Square::from_index(85).expect("board center"));
            let p = l.geo.point(start);
            let step = l.geo.pitch();
            self.focus = l
                .geo
                .square_at([p[0] + step * dir[0], p[1] + step * dir[1]])
                .or(Some(start));
            self.request();
        } else {
            match key {
                KeyCode::KeyF => self.action(Click::Flip),
                KeyCode::KeyP => self.action(Click::Pause),
                KeyCode::KeyU => self.action(Click::Undo),
                KeyCode::PageUp => self.action(Click::Previous),
                KeyCode::PageDown => self.action(Click::Next),
                KeyCode::Home => self.action(Click::Live),
                _ => {}
            }
        }
    }
    fn render_canvas(&mut self, size: PhysicalSize<u32>, dpi: f64) -> Result<Canvas, String> {
        let layout = Layout::new(size, dpi, self.orientation).ok_or("window too small")?;
        let mut frame = Canvas::new(size.width, size.height).ok_or("frame allocation")?;
        frame.fill(INK);
        let s = layout.scale;
        frame.image_rgba(
            &self.brand.rgba,
            self.brand.width,
            self.brand.height,
            Rect {
                x: 20. * s,
                y: 12. * s,
                width: 48. * s,
                height: 48. * s,
            },
        );
        frame.text(
            &self.heading,
            "Dịch Trận",
            [80. * s, 36. * s],
            27. * s,
            IVORY,
            false,
        );
        frame.text(
            &self.font,
            "Sở Hà · Hán Giới",
            [265. * s, 36. * s],
            14. * s,
            GOLD,
            false,
        );
        frame.line(
            [20. * s, 66. * s],
            [size.width as f32 - 20. * s, 66. * s],
            1.,
            [100, 69, 39, 255],
        );
        self.hits.clear();
        if self.model.home {
            self.draw_home(&mut frame, &layout, size);
        } else {
            self.draw_game(&mut frame, &layout);
        }
        Ok(frame)
    }
    fn redraw(&mut self) -> Result<(), String> {
        let window = self.window.as_ref().ok_or("window missing")?;
        let size = window.inner_size();
        let dpi = window.scale_factor();
        if size.width == 0 || size.height == 0 || self.occluded {
            return Ok(());
        }
        let start = Instant::now();
        let dragging = self.drag_preview().is_some();
        let frame = self.render_canvas(size, dpi)?;
        let gpu = self.gpu.as_mut().ok_or("GPU missing")?;
        gpu.resize(size.width, size.height);
        let presented = gpu.present(&frame)?;
        self.retry_frame = !presented;
        if let Some(metrics) = self.metrics.as_mut() {
            use std::io::Write;
            writeln!(
                metrics,
                "{},{},{},{},{},{}",
                self.started.elapsed().as_micros(),
                start.elapsed().as_micros(),
                u8::from(dragging),
                u8::from(presented),
                size.width,
                size.height
            )
            .map_err(|e| e.to_string())?;
            metrics.flush().map_err(|e| e.to_string())?;
        }
        Ok(())
    }
    fn button(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        label: &str,
        action: Click,
        primary: bool,
        s: f32,
    ) {
        let pressed = self.pressed == Some(action);
        let key_focus = self.focus_button == Some(self.hits.len());
        self.faces.draw(
            c,
            r,
            MaterialPart::Key,
            7. * s,
            primary,
            pressed.then_some((self.pointer[0] - r.x, self.pointer[1] - r.y)),
        );
        c.text(
            &self.font,
            label,
            r.center(),
            14. * s,
            if primary { INK } else { IVORY },
            true,
        );
        if key_focus {
            let x = r.x;
            let y = r.y;
            let w = r.width;
            let h = r.height;
            for (a, b) in [
                ([x, y], [x + w, y]),
                ([x + w, y], [x + w, y + h]),
                ([x + w, y + h], [x, y + h]),
                ([x, y + h], [x, y]),
            ] {
                c.line(a, b, 2. * s, GOLD);
            }
        }
        self.hits.push(Hit { rect: r, action });
    }
    fn choice(
        &mut self,
        c: &mut Canvas,
        r: Rect,
        label: &str,
        action: Click,
        chosen: bool,
        s: f32,
    ) {
        self.button(c, r, label, action, false, s);
        if chosen {
            let x = r.x + 11. * s;
            let y = r.y + r.height / 2.;
            c.line([x, y], [x + 4. * s, y + 4. * s], 1.8 * s, GOLD);
            c.line(
                [x + 4. * s, y + 4. * s],
                [x + 10. * s, y - 4. * s],
                1.8 * s,
                GOLD,
            );
        }
    }
    fn draw_home(&mut self, c: &mut Canvas, l: &Layout, size: PhysicalSize<u32>) {
        let s = l.scale;
        let w = size.width as f32;
        let r = Rect {
            x: 20. * s,
            y: 82. * s,
            width: w - 40. * s,
            height: size.height as f32 - 102. * s,
        };
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let center = [r.x + r.width * 0.26, r.y + r.height * 0.43];
        let icon = r.height.min(r.width * 0.36) * 0.55;
        c.image_rgba(
            &self.brand.rgba,
            self.brand.width,
            self.brand.height,
            Rect {
                x: center[0] - icon / 2.,
                y: center[1] - icon / 2.,
                width: icon,
                height: icon,
            },
        );
        c.text(
            &self.font,
            "Một bàn cờ, một cõi sơn hà.",
            [center[0], center[1] + icon / 2. + 40. * s],
            18. * s,
            IVORY,
            true,
        );
        let x = r.x + r.width * 0.52;
        let rw = r.x + r.width - 30. * s - x;
        let mut y = r.y + 35. * s;
        c.text(
            &self.font,
            "Hai người cùng máy",
            [x, y],
            26. * s,
            IVORY,
            false,
        );
        y += 40. * s;
        if let Some(live) = self.model.snapshot() {
            let label = format!("Tiếp tục {}", live.match_id.as_str());
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width: rw,
                    height: 43. * s,
                },
                &label,
                Click::Continue,
                false,
                s,
            );
            y += 64. * s;
        }
        c.text(&self.font, "Thời gian", [x, y], 15. * s, MUTED, false);
        y += 18. * s;
        for (action, label, control) in [
            (
                Click::Standard,
                "Tiêu chuẩn · 60 + 30",
                TimeControl::STANDARD,
            ),
            (Click::Rapid, "Nhanh · 10 + 5", TimeControl::RAPID),
            (Click::Blitz, "Chớp · 5 + 3", TimeControl::BLITZ),
        ] {
            self.choice(
                c,
                Rect {
                    x,
                    y,
                    width: rw,
                    height: 38. * s,
                },
                label,
                action,
                self.model.time == control,
                s,
            );
            y += 44. * s;
        }
        c.text(
            &self.font,
            "Bộ luật",
            [x, y + 8. * s],
            15. * s,
            MUTED,
            false,
        );
        y += 24. * s;
        let bw = (rw - 12. * s) / 3.;
        for (i, (action, label, rule)) in [
            (Click::Casual, "Phổ thông", Ruleset::CasualV1),
            (Click::Wxf, "WXF 2018", Ruleset::Wxf2018),
            (Click::Cxa, "CXA 2020", Ruleset::Cxa2020),
        ]
        .into_iter()
        .enumerate()
        {
            self.choice(
                c,
                Rect {
                    x: x + i as f32 * (bw + 6. * s),
                    y,
                    width: bw,
                    height: 38. * s,
                },
                label,
                action,
                self.model.ruleset == rule,
                s,
            );
        }
        y += 61. * s;
        if self.model.ruleset == Ruleset::Cxa2020 {
            c.text(
                &self.font,
                "CXA: cờ tiêu chuẩn.",
                [x, y - 12. * s],
                13. * s,
                MUTED,
                false,
            );
        }
        self.button(
            c,
            Rect {
                x,
                y,
                width: rw,
                height: 44. * s,
            },
            "Bắt đầu ván",
            Click::New,
            true,
            s,
        );
        if !self.model.message.is_empty() {
            c.text(
                &self.font,
                &self.model.message,
                [x, y + 64. * s],
                13. * s,
                GOLD,
                false,
            );
        }
    }
    fn draw_game(&mut self, c: &mut Canvas, l: &Layout) {
        let Some(live) = self.model.live.clone() else {
            return;
        };
        let snapshot = &live.snapshot;
        let Some(board) = self.model.board() else {
            return;
        };
        let s = l.scale;
        let legal = if self.model.review.is_none() {
            snapshot.legal.as_slice()
        } else {
            &[]
        };
        let drag = self.drag_preview();
        self.board.paint(
            c,
            l.geo,
            &self.font,
            &BoardView {
                board: &board,
                legal,
                selected: self.model.selected,
                focus: self.focus,
                last_move: if let Some(n) = self.model.review {
                    snapshot
                        .history
                        .get(n.saturating_sub(1))
                        .copied()
                        .filter(|_| n > 0)
                } else {
                    snapshot.history.last().copied()
                },
                drag,
            },
        );
        let r = l.panel;
        self.faces
            .draw(c, r, MaterialPart::Card, 12. * s, false, None);
        let x = r.x + 17. * s;
        let width = r.width - 34. * s;
        let mut y = r.y + 24. * s;
        c.text(
            &self.font,
            &format!(
                "Ván {} · {}",
                snapshot.match_id.as_str(),
                match snapshot.ruleset {
                    Ruleset::CasualV1 => "Phổ thông",
                    Ruleset::Wxf2018 => "WXF 2018",
                    Ruleset::Cxa2020 => "CXA 2020",
                }
            ),
            [x, y],
            14. * s,
            GOLD,
            false,
        );
        y += 32. * s;
        let status = if let Some(p) = self.model.review {
            format!("Đang xem {p}/{}", snapshot.ply)
        } else {
            match snapshot.status {
                Status::Active => match snapshot.turn {
                    Side::Red => "Đỏ đến lượt".into(),
                    Side::Black => "Đen đến lượt".into(),
                },
                Status::Paused => "Đã tạm dừng".into(),
                Status::Finished => match snapshot.winner {
                    Some(Winner::Red) => "Đỏ thắng".into(),
                    Some(Winner::Black) => "Đen thắng".into(),
                    _ => "Hòa".into(),
                },
            }
        };
        c.text(&self.heading, &status, [x, y], 23. * s, IVORY, false);
        y += 25. * s;
        if self.model.review.is_some() {
            c.text(
                &self.font,
                &format!(
                    "Trực tiếp: {} · rev {}",
                    if snapshot.turn == Side::Red {
                        "Đỏ"
                    } else {
                        "Đen"
                    },
                    snapshot.rev
                ),
                [x, y + 6. * s],
                13. * s,
                MUTED,
                false,
            );
            y += 18. * s;
        }
        if let Some((red, black)) = clock_seconds(&live) {
            for (side, label, time) in [(Side::Black, "Đen", black), (Side::Red, "Đỏ", red)] {
                self.faces.draw(
                    c,
                    Rect {
                        x,
                        y,
                        width,
                        height: 47. * s,
                    },
                    MaterialPart::Well,
                    7. * s,
                    false,
                    None,
                );
                let active = snapshot.status == Status::Active && snapshot.turn == side;
                c.text(
                    &self.font,
                    &format!("{label} · {}", if active { "Đến lượt" } else { "Chờ" }),
                    [x + 10. * s, y + 24. * s],
                    13. * s,
                    if active { JADE } else { IVORY },
                    false,
                );
                c.text(
                    &self.numbers,
                    &format!("{:02}:{:02}", time / 60, time % 60),
                    [x + width - 47. * s, y + 24. * s],
                    22. * s,
                    IVORY,
                    true,
                );
                y += 53. * s;
            }
        }
        if snapshot.check {
            c.text(
                &self.font,
                "Đang bị chiếu",
                [x, y + 9. * s],
                13. * s,
                GOLD,
                false,
            );
            y += 18. * s;
        }
        if snapshot.status == Status::Finished {
            let reason = match snapshot.reason.as_deref() {
                Some("resign") => "Xin thua",
                Some("timeout") => "Hết giờ",
                Some("checkmate") => "Chiếu hết",
                Some("no_moves") => "Hết nước đi",
                Some("perpetual_check") => "Chiếu dai",
                Some("perpetual_chase") => "Đuổi dai",
                Some("no_capture") => "Không bắt quân",
                Some("repetition") => "Lặp thế",
                _ => "Ván kết thúc",
            };
            c.text(&self.font, reason, [x, y + 10. * s], 13. * s, GOLD, false);
            y += 22. * s;
        }
        c.text(
            &self.font,
            "Kỳ phổ",
            [x, y + 10. * s],
            16. * s,
            IVORY,
            false,
        );
        y += 24. * s;
        c.line([x, y], [x + width, y], 1., [105, 72, 39, 255]);
        y += 15. * s;
        let bottom = r.y + r.height - 188. * s;
        let max_rows = (((bottom - y) / (28. * s)).floor().max(1.)) as usize;
        let rows = snapshot.history.chunks(2).collect::<Vec<_>>();
        let begin = rows.len().saturating_sub(max_rows);
        for (i, row) in rows.iter().enumerate().skip(begin) {
            let line = format!(
                "{:02}    {}     {}",
                i + 1,
                String::from(row[0]),
                row.get(1).map(|m| String::from(*m)).unwrap_or_default()
            );
            c.text(&self.font, &line, [x, y], 14. * s, MUTED, false);
            y += 28. * s;
        }
        let bw = (width - 12. * s) / 3.;
        let y = r.y + r.height - 158. * s;
        for (i, (a, label)) in [
            (Click::Previous, "Trước"),
            (Click::Next, "Sau"),
            (Click::Live, "Trực tiếp"),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                c,
                Rect {
                    x: x + i as f32 * (bw + 6. * s),
                    y,
                    width: bw,
                    height: 40. * s,
                },
                label,
                a,
                a == Click::Live && self.model.review.is_some(),
                s,
            );
        }
        let y = y + 45. * s;
        for (i, (a, label)) in [
            (Click::Flip, "Đảo bàn"),
            (Click::Glaze, "Đổi men"),
            (Click::Home, "Trang chủ"),
        ]
        .into_iter()
        .enumerate()
        {
            self.button(
                c,
                Rect {
                    x: x + i as f32 * (bw + 6. * s),
                    y,
                    width: bw,
                    height: 40. * s,
                },
                label,
                a,
                false,
                s,
            );
        }
        let y = y + 45. * s;
        if self.confirm_resign {
            let w = (width - 6. * s) / 2.;
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width: w,
                    height: 40. * s,
                },
                "Xác nhận thua",
                Click::ConfirmResign,
                true,
                s,
            );
            self.button(
                c,
                Rect {
                    x: x + w + 6. * s,
                    y,
                    width: w,
                    height: 40. * s,
                },
                "Hủy",
                Click::CancelResign,
                false,
                s,
            );
        } else if snapshot.status != Status::Finished && self.model.review.is_none() {
            for (i, (a, label)) in [
                (
                    Click::Pause,
                    if snapshot.status == Status::Paused {
                        "Tiếp tục"
                    } else {
                        "Tạm dừng"
                    },
                ),
                (Click::Undo, "Đi lại"),
                (Click::Resign, "Xin thua"),
            ]
            .into_iter()
            .enumerate()
            {
                self.button(
                    c,
                    Rect {
                        x: x + i as f32 * (bw + 6. * s),
                        y,
                        width: bw,
                        height: 40. * s,
                    },
                    label,
                    a,
                    a == Click::Pause && snapshot.status == Status::Paused,
                    s,
                );
            }
        } else if snapshot.status == Status::Finished {
            self.button(
                c,
                Rect {
                    x,
                    y,
                    width,
                    height: 40. * s,
                },
                "Ván mới",
                Click::New,
                true,
                s,
            );
        }
        if !self.model.message.is_empty() {
            c.text(
                &self.font,
                &self.model.message.chars().take(42).collect::<String>(),
                [x, r.y + r.height - 10. * s],
                11. * s,
                GOLD,
                false,
            );
        }
    }
}
impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let icon =
            Icon::from_rgba(self.brand.rgba.clone(), self.brand.width, self.brand.height).ok();
        let attrs = Window::default_attributes()
            .with_title("Dịch Trận - Sở Hà · Hán Giới")
            .with_inner_size(LogicalSize::new(1100., 720.))
            .with_min_inner_size(LogicalSize::new(760., 520.))
            .with_window_icon(icon);
        match event_loop.create_window(attrs) {
            Ok(window) => {
                let window = Arc::new(window);
                match pollster::block_on(Gpu::new(window.clone())) {
                    Ok(gpu) => {
                        eprintln!("GPU: {}", gpu.adapter);
                        self.gpu = Some(gpu);
                        self.window = Some(window);
                        self.request();
                    }
                    Err(e) => {
                        eprintln!("Không mở được GPU: {e}");
                        self.fatal = Some(e.to_string());
                        event_loop.exit();
                    }
                }
            }
            Err(e) => {
                eprintln!("Không mở được cửa sổ: {e}");
                self.fatal = Some(e.to_string());
                event_loop.exit();
            }
        }
    }
    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.window.as_ref().is_none_or(|w| w.id() != id) {
            return;
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = self.gpu.as_mut() {
                    gpu.resize(size.width, size.height);
                }
                self.faces.cache.clear();
                self.request();
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                self.faces.cache.clear();
                self.request();
            }
            WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                self.request();
            }
            WindowEvent::CursorMoved {
                position: PhysicalPosition { x, y },
                ..
            } => {
                self.pointer = [x as f32, y as f32];
                if self.drag_origin.is_some() {
                    self.request();
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => match state {
                ElementState::Pressed => self.begin_pointer(),
                ElementState::Released => self.release_pointer(),
            },
            WindowEvent::KeyboardInput { event, .. }
                if event.state == ElementState::Pressed && !event.repeat =>
            {
                if let PhysicalKey::Code(key) = event.physical_key {
                    self.keyboard(key);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(e) = self.redraw() {
                    eprintln!("{e}");
                    self.fatal = Some(e);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        if now >= self.tick {
            self.tick = now + Duration::from_millis(if self.occluded { 1000 } else { 200 });
            if self.retry_frame {
                self.request();
            }
            match self.model.refresh() {
                Ok(true) => self.request(),
                Err(e) => {
                    self.model.message = e.to_string();
                    self.request();
                }
                Ok(false) => {}
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.tick));
    }
}
fn font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Inter-Regular.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn heading_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Inter-SemiBold.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn number_font() -> Result<Font, Box<dyn std::error::Error>> {
    Ok(Font::from_bytes(
        include_bytes!("../../../assets/brand/fonts/Inter-Medium.ttf").as_slice(),
        FontSettings::default(),
    )?)
}
fn database() -> Result<PathBuf, Box<dyn std::error::Error>> {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    if let [flag, path] = args.as_slice() {
        if flag == "--db" {
            return Ok(PathBuf::from(path));
        }
    }
    if !args.is_empty() {
        return Err("Dich-Tran [--db <path>]".into());
    }
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("XDG_DATA_HOME"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
        .ok_or("missing data folder")?;
    let dir = base.join("Dich-Tran");
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("games.sqlite3"))
}
impl App {
    fn new(
        model: GameModel,
        metrics: Option<std::io::BufWriter<std::fs::File>>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(App {
            model,
            font: font()?,
            heading: heading_font()?,
            numbers: number_font()?,
            brand: Brand::load()?,
            window: None,
            gpu: None,
            board: BoardPainter::default(),
            faces: Faces::default(),
            orientation: Orientation::RedBelow,
            dark_glaze: false,
            pointer: [0., 0.],
            pointer_down: None,
            pressed: None,
            drag_origin: None,
            focus: None,
            focus_button: None,
            hits: Vec::new(),
            occluded: false,
            confirm_resign: false,
            tick: Instant::now(),
            fatal: None,
            retry_frame: false,
            metrics,
            started: Instant::now(),
        })
    }
}
fn run() -> Result<(), Box<dyn std::error::Error>> {
    use std::io::Write;
    let metrics = std::env::var_os("DT_FRAME_LOG")
        .map(|path| -> Result<_, std::io::Error> {
            let mut file = std::io::BufWriter::new(std::fs::File::create(path)?);
            writeln!(
                file,
                "elapsed_us,cpu_submit_us,dragging,presented,width,height"
            )?;
            Ok(file)
        })
        .transpose()?;
    let model = GameModel::open(&database()?)?;
    let event_loop = EventLoop::new()?;
    let mut app = App::new(model, metrics)?;
    event_loop.run_app(&mut app)?;
    if let Some(fatal) = app.fatal {
        return Err(fatal.into());
    }
    Ok(())
}
fn main() {
    if let Err(e) = run() {
        eprintln!("Dịch Trận: {e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;
    #[test]
    fn real_app_renderer_home_live_review_small_window() {
        let temp = std::env::temp_dir().join(format!(
            "dt-view-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&temp).unwrap();
        let mut app =
            App::new(GameModel::open(&temp.join("games.sqlite3")).unwrap(), None).unwrap();
        let size = PhysicalSize::new(1100, 720);
        let out = std::env::var_os("DT_RENDER_EVIDENCE_DIR").map(PathBuf::from);
        if let Some(path) = &out {
            std::fs::create_dir_all(path).unwrap();
        }
        let save = |frame: &Canvas, name: &str| {
            if let Some(path) = &out {
                frame.save_png(path.join(format!("{name}.png"))).unwrap();
            }
        };
        let home = app.render_canvas(size, 1.).unwrap();
        save(&home, "home");
        assert!(app.hits.iter().any(|b| b.action == Click::New));
        app.action(Click::New);
        for mv in ["h2e2", "h7e7", "b0c2", "b9c7"] {
            let mv: dt_protocol::Move = mv.parse().unwrap();
            app.model.choose(mv.from()).unwrap();
            app.model.choose(mv.to()).unwrap();
        }
        assert_eq!(app.model.snapshot().unwrap().rev, 4);
        let live = app.render_canvas(size, 1.).unwrap();
        save(&live, "live");
        app.action(Click::Previous);
        app.action(Click::Previous);
        assert_eq!(app.model.review, Some(2));
        let review = app.render_canvas(size, 1.).unwrap();
        save(&review, "review");
        assert_eq!(app.model.snapshot().unwrap().rev, 4);
        app.action(Click::Live);
        app.action(Click::Pause);
        let small = app.render_canvas(PhysicalSize::new(760, 520), 1.).unwrap();
        save(&small, "small-paused");
        assert!(app.hits.iter().all(|h| h.rect.x >= 0.
            && h.rect.y >= 0.
            && h.rect.x + h.rect.width <= 760.
            && h.rect.y + h.rect.height <= 520.));
        drop(app);
        std::fs::remove_dir_all(temp).unwrap();
    }
}
