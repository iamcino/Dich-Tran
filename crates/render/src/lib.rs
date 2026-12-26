//! Native board drawing and physical coordinate mapping. Neither legality nor revisions
//! live here. Winit's desktop shell uploads this RGBA surface to its wgpu swapchain.
#![forbid(unsafe_code)]

use cino_ui::draw::{
    material::{self, Kind, Part, Surface, PAD},
    Pixels,
};
use dt_protocol::{Board, Move, Square};
use fontdue::{Font, FontSettings};
use std::sync::OnceLock;
use tiny_skia::{Paint, PathBuilder, Pixmap, PixmapPaint, Rect as SkRect, Stroke, Transform};

pub const INK: [u8; 4] = [22, 16, 9, 255];
pub const IVORY: [u8; 4] = [244, 232, 207, 255];
pub const GOLD: [u8; 4] = [230, 180, 85, 255];
pub const JADE: [u8; 4] = [63, 174, 140, 255];
pub const MUTED: [u8; 4] = [190, 168, 134, 255];
pub const PANEL: [u8; 4] = [37, 26, 15, 255];
pub const RED: [u8; 4] = [195, 47, 29, 255];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
impl Rect {
    pub fn contains(self, p: [f32; 2]) -> bool {
        p[0] >= self.x
            && p[0] < self.x + self.width
            && p[1] >= self.y
            && p[1] < self.y + self.height
    }
    pub fn center(self) -> [f32; 2] {
        [self.x + self.width / 2., self.y + self.height / 2.]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Orientation {
    RedBelow,
    BlackBelow,
}

/// Uses physical pixels: callers convert the logical area using the window's actual
/// scale factor once. Board points never depend on the side to move.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoardGeometry {
    area: Rect,
    pitch: f32,
    origin: [f32; 2],
    orientation: Orientation,
}
impl BoardGeometry {
    pub fn fit(area: Rect, orientation: Orientation) -> Option<Self> {
        if ![area.x, area.y, area.width, area.height]
            .into_iter()
            .all(f32::is_finite)
        {
            return None;
        }
        let pitch = (area.width / 9.6).min(area.height / 10.6);
        if pitch < 4. {
            return None;
        }
        let center = area.center();
        Some(Self {
            area,
            pitch,
            origin: [center[0] - 4. * pitch, center[1] - 4.5 * pitch],
            orientation,
        })
    }
    pub fn pitch(self) -> f32 {
        self.pitch
    }
    pub fn area(self) -> Rect {
        self.area
    }
    pub fn point(self, square: Square) -> [f32; 2] {
        let ix = match self.orientation {
            Orientation::RedBelow => square.index(),
            Orientation::BlackBelow => 89 - square.index(),
        };
        [
            self.origin[0] + (ix % 9) as f32 * self.pitch,
            self.origin[1] + (ix / 9) as f32 * self.pitch,
        ]
    }
    pub fn square_at(self, point: [f32; 2]) -> Option<Square> {
        if !point.into_iter().all(f32::is_finite) {
            return None;
        }
        let col = (point[0] - self.origin[0]) / self.pitch;
        let row = (point[1] - self.origin[1]) / self.pitch;
        let (c, r) = (col.round(), row.round());
        if !(0. ..=8.).contains(&c) || !(0. ..=9.).contains(&r) || (col - c).hypot(row - r) > 0.48 {
            return None;
        }
        let ix = (r as u8) * 9 + c as u8;
        Square::from_index(match self.orientation {
            Orientation::RedBelow => ix,
            Orientation::BlackBelow => 89 - ix,
        })
    }
    pub fn bounds(self) -> Rect {
        Rect {
            x: self.origin[0] - self.pitch * 0.67,
            y: self.origin[1] - self.pitch * 0.67,
            width: self.pitch * 9.34,
            height: self.pitch * 10.34,
        }
    }
}

pub struct Canvas {
    pixmap: Pixmap,
}
impl Canvas {
    pub fn new(w: u32, h: u32) -> Option<Self> {
        Some(Self {
            pixmap: Pixmap::new(w, h)?,
        })
    }
    pub fn width(&self) -> u32 {
        self.pixmap.width()
    }
    pub fn height(&self) -> u32 {
        self.pixmap.height()
    }
    pub fn rgba(&self) -> &[u8] {
        self.pixmap.data()
    }
    pub fn save_png(
        &self,
        path: impl AsRef<std::path::Path>,
    ) -> Result<(), Box<dyn std::error::Error>> {
        self.pixmap.save_png(path)?;
        Ok(())
    }
    pub fn fill(&mut self, color: [u8; 4]) {
        self.pixmap.fill(tiny_skia::Color::from_rgba8(
            color[0], color[1], color[2], color[3],
        ));
    }
    fn paint(color: [u8; 4]) -> Paint<'static> {
        let mut paint = Paint::default();
        paint.set_color_rgba8(color[0], color[1], color[2], color[3]);
        paint.anti_alias = true;
        paint
    }
    pub fn rect(&mut self, r: Rect, c: [u8; 4]) {
        if let Some(rect) = SkRect::from_xywh(r.x, r.y, r.width, r.height) {
            self.pixmap
                .fill_rect(rect, &Self::paint(c), Transform::identity(), None);
        }
    }
    pub fn rounded(&mut self, r: Rect, radius: f32, c: [u8; 4]) {
        let d = radius.min(r.width / 2.).min(r.height / 2.).max(0.);
        if d == 0. {
            self.rect(r, c);
            return;
        }
        let (x, y, w, h) = (r.x, r.y, r.width, r.height);
        let mut b = PathBuilder::new();
        let k = 0.552_284_8;
        b.move_to(x + d, y);
        b.line_to(x + w - d, y);
        b.cubic_to(x + w - d + d * k, y, x + w, y + d - d * k, x + w, y + d);
        b.line_to(x + w, y + h - d);
        b.cubic_to(
            x + w,
            y + h - d + d * k,
            x + w - d + d * k,
            y + h,
            x + w - d,
            y + h,
        );
        b.line_to(x + d, y + h);
        b.cubic_to(x + d - d * k, y + h, x, y + h - d + d * k, x, y + h - d);
        b.line_to(x, y + d);
        b.cubic_to(x, y + d - d * k, x + d - d * k, y, x + d, y);
        b.close();
        if let Some(path) = b.finish() {
            self.pixmap.fill_path(
                &path,
                &Self::paint(c),
                tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    pub fn circle(&mut self, center: [f32; 2], radius: f32, color: [u8; 4]) {
        if let Some(path) = PathBuilder::from_circle(center[0], center[1], radius) {
            self.pixmap.fill_path(
                &path,
                &Self::paint(color),
                tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    pub fn ring(&mut self, center: [f32; 2], radius: f32, width: f32, color: [u8; 4]) {
        if let Some(path) = PathBuilder::from_circle(center[0], center[1], radius) {
            self.pixmap.stroke_path(
                &path,
                &Self::paint(color),
                &Stroke {
                    width,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    pub fn line(&mut self, from: [f32; 2], to: [f32; 2], width: f32, c: [u8; 4]) {
        let mut b = PathBuilder::new();
        b.move_to(from[0], from[1]);
        b.line_to(to[0], to[1]);
        if let Some(p) = b.finish() {
            self.pixmap.stroke_path(
                &p,
                &Self::paint(c),
                &Stroke {
                    width,
                    ..Stroke::default()
                },
                Transform::identity(),
                None,
            );
        }
    }
    pub fn text(
        &mut self,
        font: &Font,
        text: &str,
        at: [f32; 2],
        size: f32,
        color: [u8; 4],
        center: bool,
    ) {
        let total = text
            .chars()
            .map(|ch| font.metrics(ch, size).advance_width)
            .sum::<f32>();
        let mut x = at[0] - if center { total / 2. } else { 0. };
        // at.y is the vertical center. Fontdue metrics use the glyph baseline.
        let baseline = at[1] + size * 0.31;
        for ch in text.chars() {
            let (m, coverage) = font.rasterize(ch, size);
            let dx = (x + m.xmin as f32).round() as i32;
            let dy = (baseline - m.ymin as f32 - m.height as f32).round() as i32;
            for row in 0..m.height {
                for col in 0..m.width {
                    let a = coverage[row * m.width + col];
                    if a > 0 {
                        self.blend_pixel(dx + col as i32, dy + row as i32, color, a);
                    }
                }
            }
            x += m.advance_width;
        }
    }
    pub fn glyph(&mut self, font: &Font, ch: char, center: [f32; 2], size: f32, color: [u8; 4]) {
        let (m, coverage) = font.rasterize(ch, size);
        let x = (center[0] - m.width as f32 / 2.).round() as i32;
        let y = (center[1] - m.height as f32 / 2.).round() as i32;
        for row in 0..m.height {
            for col in 0..m.width {
                let a = coverage[row * m.width + col];
                if a > 0 {
                    self.blend_pixel(x + col as i32, y + row as i32, color, a);
                }
            }
        }
    }
    fn blend_pixel(&mut self, x: i32, y: i32, c: [u8; 4], coverage: u8) {
        if x < 0 || y < 0 || x >= self.width() as i32 || y >= self.height() as i32 {
            return;
        }
        let i = (y as usize * self.width() as usize + x as usize) * 4;
        let d = &mut self.pixmap.data_mut()[i..i + 4];
        let a = u32::from(c[3]) * u32::from(coverage) / 255;
        let inv = 255 - a;
        for j in 0..3 {
            d[j] = ((u32::from(c[j]) * a + u32::from(d[j]) * inv + 127) / 255) as u8;
        }
        d[3] = (a + u32::from(d[3]) * inv / 255) as u8;
    }
    /// Blend an RGBA icon into a rectangle, independent of the GPU backend.
    pub fn image_rgba(&mut self, rgba: &[u8], width: u32, height: u32, dest: Rect) {
        if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
            return;
        }
        let w = dest.width.round().max(1.) as u32;
        let h = dest.height.round().max(1.) as u32;
        for y in 0..h {
            for x in 0..w {
                let sx = (u64::from(x) * u64::from(width) / u64::from(w)) as usize;
                let sy = (u64::from(y) * u64::from(height) / u64::from(h)) as usize;
                let i = (sy * width as usize + sx) * 4;
                let color = [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]];
                self.blend_pixel(
                    dest.x.round() as i32 + x as i32,
                    dest.y.round() as i32 + y as i32,
                    color,
                    255,
                );
            }
        }
    }
    pub fn blit(&mut self, other: &Canvas, x: i32, y: i32) {
        self.pixmap.draw_pixmap(
            x,
            y,
            other.pixmap.as_ref(),
            &PixmapPaint::default(),
            Transform::identity(),
            None,
        );
    }
    /// Draw actual Cino UI core material. The surface includes its light direction,
    /// contact shadow, rounded edge, and touch response; never paint a flat fill
    /// over it. Cache rest surfaces outside the frame loop.
    pub fn material_face(&mut self, rect: Rect, style: MaterialFace) {
        if rect.width < 1. || rect.height < 1. {
            return;
        }
        let surface = Surface {
            kind: match style.kind {
                MaterialKind::Porcelain => Kind::Porcelain,
                MaterialKind::Lacquer => Kind::Tet,
            },
            part: match style.part {
                MaterialPart::Key => Part::Key,
                MaterialPart::Card => Part::Card,
                MaterialPart::Well => Part::Well,
            },
            width: rect.width,
            height: rect.height,
            radius: style.radius.min(rect.width.min(rect.height) / 2.),
            dark: style.dark,
            accent: style.accent,
            on: style.on.clamp(0., 1.),
            press: style.press.clamp(0., 1.),
            glow: 0.,
            touch: style.touch.unwrap_or((rect.width / 2., rect.height / 2.)),
            seed: style.seed,
        };
        let picture: Pixels = material::surface(&surface, 1.);
        for y in 0..picture.height as usize {
            for x in 0..picture.width as usize {
                let px = picture.data[y * picture.width as usize + x];
                if px[3] > 0 {
                    self.blend_pixel(
                        (rect.x - PAD).round() as i32 + x as i32,
                        (rect.y - PAD).round() as i32 + y as i32,
                        px,
                        255,
                    );
                }
            }
        }
    }
    /// Polished natural wood face for the game board itself. Grain runs along the
    /// board, not as a repeated decorative stripe. Three low-frequency bands and
    /// fine fibres model light and dark fibres under a single clear coat.
    fn wood(&mut self, rect: Rect, radius: f32, light: bool) {
        let x0 = rect.x.round() as i32;
        let y0 = rect.y.round() as i32;
        let w = rect.width.round().max(1.) as i32;
        let h = rect.height.round().max(1.) as i32;
        for y in 0..h {
            for x in 0..w {
                let dx = (radius - x as f32)
                    .max(0.)
                    .max(x as f32 - (w as f32 - radius - 1.));
                let dy = (radius - y as f32)
                    .max(0.)
                    .max(y as f32 - (h as f32 - radius - 1.));
                if dx.hypot(dy) > radius {
                    continue;
                }
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let grain = (v * 111. + 2.6 * (u * 4.8).sin() + 1.5 * (u * 10. + v * 2.).sin())
                    .sin()
                    * 0.42
                    + (v * 238. + 3.1 * (u * 7.3 + v * 1.7).sin()).sin() * 0.18
                    + (v * 26. + 1.4 * (u * 4. + v * 5.).sin()).sin() * 0.4;
                let illum = (1. - u * 0.42 - v * 0.58) * 11. - 4.;
                let grain = grain * 8. + illum;
                let base = if light {
                    [216., 176., 111.]
                } else {
                    [196., 151., 92.]
                };
                self.blend_pixel(
                    x0 + x,
                    y0 + y,
                    [
                        (base[0] + grain).clamp(0., 255.) as u8,
                        (base[1] + grain).clamp(0., 255.) as u8,
                        (base[2] + grain * 0.75).clamp(0., 255.) as u8,
                        255,
                    ],
                    255,
                );
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialKind {
    Porcelain,
    Lacquer,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialPart {
    Card,
    Key,
    Well,
}
#[derive(Clone, Copy, Debug)]
pub struct MaterialFace {
    pub kind: MaterialKind,
    pub part: MaterialPart,
    pub dark: bool,
    pub accent: [u8; 3],
    pub radius: f32,
    pub on: f32,
    pub press: f32,
    pub touch: Option<(f32, f32)>,
    pub seed: u32,
}
impl MaterialFace {
    pub fn lacquer(part: MaterialPart, dark: bool, radius: f32, on: bool) -> Self {
        Self {
            kind: MaterialKind::Lacquer,
            part,
            dark,
            accent: [226, 167, 69],
            radius,
            on: if on { 1. } else { 0. },
            press: 0.,
            touch: None,
            seed: 23,
        }
    }
}

/// Traditional side-specific inscriptions (not simplified aliases). Cell signs
/// and piece codes remain unchanged on the wire.
pub fn piece_glyph(cell: i8) -> Option<char> {
    let n = usize::from(cell.unsigned_abs());
    if !(1..=7).contains(&n) {
        return None;
    }
    let red = ['帥', '仕', '相', '傌', '俥', '炮', '兵'];
    let black = ['將', '士', '象', '馬', '車', '砲', '卒'];
    Some(if cell > 0 { red[n - 1] } else { black[n - 1] })
}

/// Bundled OFL traditional Chinese serif subset, independent of system font
/// availability (including clean offline Windows).
pub fn han_font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(
            include_bytes!("../assets/DichTranHanPieces-Bold.otf").as_slice(),
            FontSettings::default(),
        )
        .expect("bundled Han font verified")
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetMark {
    Empty(Square),
    Capture(Square),
}
/// Only Host-provided legal moves can become target markers, one kind per square.
pub fn targets(board: &Board, legal: &[Move], from: Square) -> Vec<TargetMark> {
    legal
        .iter()
        .filter(|m| m.from() == from)
        .map(|m| {
            if board.cells()[m.to().index()] == 0 {
                TargetMark::Empty(m.to())
            } else {
                TargetMark::Capture(m.to())
            }
        })
        .collect()
}

pub struct BoardView<'a> {
    pub board: &'a Board,
    pub legal: &'a [Move],
    pub selected: Option<Square>,
    pub focus: Option<Square>,
    pub last_move: Option<Move>,
    pub drag: Option<(Square, [f32; 2])>,
    /// Final (already committed) piece shown between squares during a short animation.
    pub animation: Option<(Square, [f32; 2])>,
    pub drag_lift: f32,
    pub checked: Option<Square>,
}

/// Cached static wooden board and 14 porcelain sprites. During a drag the renderer
/// only copies the background and sprites, then paints the changing highlights.
#[derive(Default)]
pub struct BoardPainter {
    cached: Option<(u32, u32, Canvas)>,
    pieces: Vec<Canvas>,
    piece_size: u32,
    dark_glaze: bool,
    selected_piece: Option<(i8, Canvas)>,
}
impl BoardPainter {
    /// Traditional ivory on both sides by default, alternate dark glazed Black
    /// without changing its inscription or the game. Changing finish resets cache.
    pub fn dark_glaze(&mut self, enabled: bool) {
        if self.dark_glaze != enabled {
            self.dark_glaze = enabled;
            self.pieces.clear();
            self.selected_piece = None;
        }
    }
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        _font: &Font,
        view: &BoardView<'_>,
    ) {
        let bounds = geometry.bounds();
        let w = bounds.width.ceil() as u32;
        let h = bounds.height.ceil() as u32;
        let pitch = geometry.pitch;
        if self
            .cached
            .as_ref()
            .is_none_or(|(cw, ch, _)| *cw != w || *ch != h)
        {
            self.cached = Canvas::new(w, h).map(|mut base| {
                make_base(&mut base, pitch);
                (w, h, base)
            });
        }
        if let Some((_, _, base)) = &self.cached {
            canvas.blit(base, bounds.x.round() as i32, bounds.y.round() as i32);
        }
        let desired = (pitch * 0.88).round() as u32;
        if self.piece_size != desired || self.pieces.len() != 14 {
            self.piece_size = desired;
            self.pieces.clear();
            self.selected_piece = None;
            for side in [false, true] {
                for piece in 1..=7 {
                    self.pieces
                        .push(piece_sprite(desired, side, piece, self.dark_glaze, false));
                }
            }
        }
        if let Some(m) = view.last_move {
            for sq in [m.from(), m.to()] {
                let [x, y] = geometry.point(sq);
                let r = pitch * 0.42;
                let k = pitch * 0.17;
                let color = [145, 89, 28, 220];
                let width = (pitch * 0.025).max(1.);
                for (sx, sy) in [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)] {
                    let corner = [x + sx * r, y + sy * r];
                    canvas.line(corner, [corner[0] - sx * k, corner[1]], width, color);
                    canvas.line(corner, [corner[0], corner[1] - sy * k], width, color);
                }
            }
        }
        let mut capture_targets = Vec::new();
        if let Some(sq) = view.selected {
            let cell = view.board.cells()[sq.index()];
            if cell != 0
                && self
                    .selected_piece
                    .as_ref()
                    .is_none_or(|(old, _)| *old != cell)
            {
                self.selected_piece = Some((
                    cell,
                    piece_sprite(
                        desired,
                        cell > 0,
                        cell.unsigned_abs(),
                        self.dark_glaze,
                        true,
                    ),
                ));
            }
            for target in targets(view.board, view.legal, sq) {
                match target {
                    TargetMark::Empty(s) => canvas.circle(geometry.point(s), pitch * 0.115, JADE),
                    TargetMark::Capture(s) => capture_targets.push(s),
                }
            }
        }
        if let Some(sq) = view.focus {
            let [x, y] = geometry.point(sq);
            let r = pitch * 0.48;
            for (a, b) in [
                ([x - r, y - r], [x + r, y - r]),
                ([x + r, y - r], [x + r, y + r]),
                ([x + r, y + r], [x - r, y + r]),
                ([x - r, y + r], [x - r, y - r]),
            ] {
                canvas.line(a, b, 2., GOLD);
            }
        }
        for (i, &cell) in view.board.cells().iter().enumerate() {
            if cell == 0 {
                continue;
            }
            let sq = Square::from_index(i as u8).expect("90 board cells");
            if view.drag.is_some_and(|(origin, _)| origin == sq)
                || view.animation.is_some_and(|(dest, _)| dest == sq)
            {
                continue;
            }
            self.piece(canvas, cell, geometry.point(sq), view.selected == Some(sq));
        }
        // The capture ring must remain visible OUTSIDE the destination piece;
        // no dot is drawn on an occupied destination.
        for sq in capture_targets {
            canvas.ring(
                geometry.point(sq),
                pitch * 0.46,
                (pitch * 0.042).max(2.),
                JADE,
            );
        }
        if let Some(sq) = view.selected {
            let p = geometry.point(sq);
            let r = pitch * 0.46;
            canvas.ring(p, r, (pitch * 0.027).max(1.5), JADE);
            corners(canvas, p, r, pitch * 0.13, JADE, (pitch * 0.03).max(1.5));
        }
        if let Some(sq) = view.checked {
            let p = geometry.point(sq);
            canvas.ring(p, pitch * 0.47, (pitch * 0.045).max(2.), [212, 58, 38, 255]);
            corners(
                canvas,
                p,
                pitch * 0.49,
                pitch * 0.15,
                [212, 58, 38, 255],
                2.,
            );
        }
        if let Some((sq, p)) = view.animation {
            let cell = view.board.cells()[sq.index()];
            if cell != 0 {
                self.piece(canvas, cell, p, false);
            }
        }
        if let Some((sq, p)) = view.drag {
            let cell = view.board.cells()[sq.index()];
            if cell != 0 {
                let lift = view.drag_lift.clamp(0., 1.);
                canvas.circle(
                    [p[0], p[1] + pitch * 0.06],
                    pitch * (0.35 + lift * 0.03),
                    [54, 31, 13, 70],
                );
                self.piece(canvas, cell, [p[0], p[1] - pitch * lift * 0.13], true);
            }
        }
    }
    fn piece(&self, canvas: &mut Canvas, cell: i8, p: [f32; 2], selected: bool) {
        let ix = usize::from(cell.unsigned_abs() - 1) + if cell > 0 { 7 } else { 0 };
        let candidate = if selected {
            self.selected_piece
                .as_ref()
                .filter(|(c, _)| *c == cell)
                .map(|(_, pic)| pic)
                .or_else(|| self.pieces.get(ix))
        } else {
            self.pieces.get(ix)
        };
        let Some(pic) = candidate else {
            return;
        };
        canvas.blit(
            pic,
            (p[0] - pic.width() as f32 / 2.).round() as i32,
            (p[1] - pic.height() as f32 / 2.).round() as i32,
        );
    }
}

fn corners(canvas: &mut Canvas, p: [f32; 2], r: f32, k: f32, c: [u8; 4], width: f32) {
    for (sx, sy) in [(-1., -1.), (-1., 1.), (1., -1.), (1., 1.)] {
        let corner = [p[0] + sx * r, p[1] + sy * r];
        canvas.line(corner, [corner[0] - sx * k, corner[1]], width, c);
        canvas.line(corner, [corner[0], corner[1] - sy * k], width, c);
    }
}

fn make_base(c: &mut Canvas, p: f32) {
    c.fill([0, 0, 0, 0]);
    let w = c.width() as f32;
    let h = c.height() as f32;
    // A solid sơn mài frame, polished top coat and thin embedded gold at the
    // edge. Its shadow and glint are supplied by the Cino lacquer painter.
    let outer = Rect {
        x: 2.,
        y: 2.,
        width: w - 4.,
        height: h - 4.,
    };
    c.material_face(
        outer,
        MaterialFace::lacquer(MaterialPart::Card, true, p * 0.25, false),
    );
    let inset = (p * 0.19).max(3.);
    let inner = Rect {
        x: inset,
        y: inset,
        width: w - 2. * inset,
        height: h - 2. * inset,
    };
    c.rounded(
        Rect {
            x: inner.x - 1.,
            y: inner.y - 1.,
            width: inner.width + 2.,
            height: inner.height + 2.,
        },
        p * 0.17,
        [169, 115, 45, 255],
    );
    c.wood(inner, p * 0.15, true);
    // Light touches the top left of the inset; the opposite edge is the
    // shallow groove's shadow, not a second light source.
    c.line(
        [inner.x + p * 0.20, inner.y + 1.],
        [inner.x + inner.width - p * 0.20, inner.y + 1.],
        1.,
        [251, 218, 150, 180],
    );
    c.line(
        [inner.x + p * 0.20, inner.y + inner.height - 1.],
        [
            inner.x + inner.width - p * 0.20,
            inner.y + inner.height - 1.,
        ],
        1.,
        [88, 49, 24, 150],
    );
    let x = p * 0.67;
    let y = p * 0.67;
    let line = [108, 65, 34, 255];
    let thick = (p * 0.023).max(1.);
    for row in 0..10 {
        let py = y + row as f32 * p;
        c.line([x, py], [x + 8. * p, py], thick, line);
    }
    for col in 0..9 {
        let px = x + col as f32 * p;
        if col == 0 || col == 8 {
            c.line([px, y], [px, y + 9. * p], thick, line);
        } else {
            c.line([px, y], [px, y + 4. * p], thick, line);
            c.line([px, y + 5. * p], [px, y + 9. * p], thick, line);
        }
    }
    for base in [0., 7.] {
        let a = y + base * p;
        c.line([x + 3. * p, a], [x + 5. * p, a + 2. * p], thick, line);
        c.line([x + 5. * p, a], [x + 3. * p, a + 2. * p], thick, line);
    }
    let han = han_font();
    for (col, ch) in [(1.65, '楚'), (2.35, '河'), (5.65, '漢'), (6.35, '界')] {
        c.glyph(
            han,
            ch,
            [x + col * p, y + 4.5 * p],
            p * 0.56,
            [103, 61, 32, 255],
        );
    }
}
fn piece_sprite(size: u32, red: bool, piece: u8, dark_glaze: bool, selected: bool) -> Canvas {
    let extra = (size as f32 * 0.18).ceil() as u32;
    let w = size + extra * 2;
    let mut c = Canvas::new(w, w).expect("bounded piece dimensions");
    let center = [w as f32 / 2., w as f32 / 2.];
    let r = size as f32 * 0.46;
    let rect = Rect {
        x: center[0] - r,
        y: center[1] - r,
        width: r * 2.,
        height: r * 2.,
    };
    // The full physical surface remains visible. Do not cover the glaze with
    // a flat painted circle. Red uses ivory ware; Black uses its dark glaze.
    c.material_face(
        rect,
        MaterialFace {
            kind: MaterialKind::Porcelain,
            part: MaterialPart::Key,
            dark: !red && dark_glaze,
            accent: if selected {
                [16, 78, 66]
            } else if red {
                [166, 32, 22]
            } else {
                [45, 58, 80]
            },
            radius: r,
            on: if selected { 1. } else { 0. },
            press: 0.,
            touch: None,
            seed: u32::from(piece),
        },
    );
    let cell = if red { piece as i8 } else { -(piece as i8) };
    let glyph = piece_glyph(cell).expect("piece index");
    c.glyph(
        han_font(),
        glyph,
        center,
        size as f32 * 0.58,
        if selected || (!red && dark_glaze) {
            IVORY
        } else if red {
            [149, 27, 17, 255]
        } else {
            [16, 26, 43, 255]
        },
    );
    c
}
