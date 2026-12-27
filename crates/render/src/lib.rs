//! Native board drawing and physical coordinate mapping. Neither legality nor revisions
//! live here. Winit's desktop shell uploads this RGBA surface to its wgpu swapchain.
#![forbid(unsafe_code)]

use cino_ui::draw::{
    material::{self, Kind, Part, Surface, PAD},
    Pixels,
};
use dt_protocol::{
    co_up::{CoUpBoard, CoUpPly},
    Board, Move, Square,
};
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
    // A low table seen from the Red side: row depth recedes, the near edge
    // is wider and the face is foreshortened. Protocol coordinates do not change.
    const VERTICAL: f32 = 0.79;
    pub fn fit(area: Rect, orientation: Orientation) -> Option<Self> {
        if ![area.x, area.y, area.width, area.height]
            .into_iter()
            .all(f32::is_finite)
        {
            return None;
        }
        let pitch = (area.width / 9.95).min(area.height / 9.0);
        if pitch < 4. {
            return None;
        }
        let center = area.center();
        Some(Self {
            area,
            pitch,
            origin: [
                center[0],
                center[1] - pitch * (9. * Self::VERTICAL + 0.65) / 2.,
            ],
            orientation,
        })
    }
    fn row_scale(row: f32) -> f32 {
        0.76 + (row + 0.67) * 0.025
    }
    pub fn pitch(self) -> f32 {
        self.pitch
    }
    pub fn area(self) -> Rect {
        self.area
    }
    pub fn vertical_pitch(self) -> f32 {
        self.pitch * Self::VERTICAL
    }
    pub fn scale_at(self, point: [f32; 2]) -> f32 {
        let row = (point[1] - self.origin[1]) / self.vertical_pitch();
        Self::row_scale(row.clamp(-0.67, 9.67))
    }
    pub fn project(self, col: f32, row: f32) -> [f32; 2] {
        [
            self.origin[0] + (col - 4.) * self.pitch * Self::row_scale(row),
            self.origin[1] + row * self.vertical_pitch(),
        ]
    }
    pub fn point(self, square: Square) -> [f32; 2] {
        let ix = match self.orientation {
            Orientation::RedBelow => square.index(),
            Orientation::BlackBelow => 89 - square.index(),
        };
        self.project((ix % 9) as f32, (ix / 9) as f32)
    }
    /// Move one intersection in screen direction, independent of projection.
    pub fn neighbor(self, square: Square, dx: i8, dy: i8) -> Option<Square> {
        let ix = if self.orientation == Orientation::RedBelow {
            square.index()
        } else {
            89 - square.index()
        };
        let col = (ix % 9) as i8 + dx;
        let row = (ix / 9) as i8 + dy;
        if !(0..9).contains(&col) || !(0..10).contains(&row) {
            return None;
        }
        let ix = (row * 9 + col) as u8;
        Square::from_index(if self.orientation == Orientation::RedBelow {
            ix
        } else {
            89 - ix
        })
    }
    pub fn square_at(self, point: [f32; 2]) -> Option<Square> {
        if !point.into_iter().all(f32::is_finite) {
            return None;
        }
        let row = (point[1] - self.origin[1]) / self.vertical_pitch();
        if !(-0.48..=9.48).contains(&row) {
            return None;
        }
        let col = 4. + (point[0] - self.origin[0]) / (self.pitch * Self::row_scale(row));
        let (c, r) = (col.round(), row.round());
        if !(0. ..=8.).contains(&c) || !(0. ..=9.).contains(&r) || (col - c).hypot(row - r) > 0.48 {
            return None;
        }
        let ix = r as u8 * 9 + c as u8;
        Square::from_index(match self.orientation {
            Orientation::RedBelow => ix,
            Orientation::BlackBelow => 89 - ix,
        })
    }
    pub fn bounds(self) -> Rect {
        Rect {
            x: self.origin[0] - self.pitch * 4.97,
            y: self.origin[1] - self.vertical_pitch() * 0.67,
            width: self.pitch * 9.94,
            height: self.vertical_pitch() * 10.34 + self.pitch * 0.65,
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
    /// Low-key room illumination, cached by the desktop. The brightest
    /// patch is the same upper-left lamp used by lacquer and porcelain.
    pub fn table_light(&mut self) {
        let w = self.width() as usize;
        let h = self.height() as usize;
        for (y, row) in self.pixmap.data_mut().chunks_exact_mut(w * 4).enumerate() {
            let ny = y as f32 / h as f32 - 0.40;
            for (x, p) in row.chunks_exact_mut(4).enumerate() {
                let nx = x as f32 / w as f32 - 0.43;
                let light = (1. - (nx * nx * 2.9 + ny * ny * 2.1)).clamp(0., 1.).powi(2);
                let grain =
                    ((x.wrapping_mul(1103515245) ^ y.wrapping_mul(2654435761)) & 7) as f32 / 7.;
                p.copy_from_slice(&[
                    (16. + 15. * light + grain) as u8,
                    (12. + 10. * light + grain) as u8,
                    (8. + 5. * light + grain) as u8,
                    255,
                ]);
            }
        }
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
    pub fn polygon(&mut self, points: &[[f32; 2]], color: [u8; 4]) {
        let Some(first) = points.first() else {
            return;
        };
        let mut path = PathBuilder::new();
        path.move_to(first[0], first[1]);
        for p in &points[1..] {
            path.line_to(p[0], p[1]);
        }
        path.close();
        if let Some(path) = path.finish() {
            self.pixmap.fill_path(
                &path,
                &Self::paint(color),
                tiny_skia::FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }
    pub fn ellipse(&mut self, center: [f32; 2], rx: f32, ry: f32, color: [u8; 4]) {
        if let Some(rect) = SkRect::from_xywh(center[0] - rx, center[1] - ry, 2. * rx, 2. * ry) {
            if let Some(path) = PathBuilder::from_oval(rect) {
                self.pixmap.fill_path(
                    &path,
                    &Self::paint(color),
                    tiny_skia::FillRule::Winding,
                    Transform::identity(),
                    None,
                );
            }
        }
    }
    pub fn oval_ring(&mut self, center: [f32; 2], rx: f32, ry: f32, width: f32, color: [u8; 4]) {
        if let Some(rect) = SkRect::from_xywh(center[0] - rx, center[1] - ry, 2. * rx, 2. * ry) {
            if let Some(path) = PathBuilder::from_oval(rect) {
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
    }
    pub fn blit_scaled(&mut self, other: &Canvas, rect: Rect) {
        let transform = Transform::from_row(
            rect.width / other.width() as f32,
            0.,
            0.,
            rect.height / other.height() as f32,
            rect.x,
            rect.y,
        );
        self.pixmap.draw_pixmap(
            0,
            0,
            other.pixmap.as_ref(),
            &PixmapPaint {
                quality: tiny_skia::FilterQuality::Bilinear,
                ..PixmapPaint::default()
            },
            transform,
            None,
        );
    }
    fn premultiplied_pixel(&mut self, x: u32, y: u32, color: [u8; 4]) {
        if x >= self.width() || y >= self.height() {
            return;
        }
        let i = (y as usize * self.width() as usize + x as usize) * 4;
        let dest = &mut self.pixmap.data_mut()[i..i + 4];
        let inv = 255 - u32::from(color[3]);
        for j in 0..4 {
            dest[j] = (u32::from(color[j]) + u32::from(dest[j]) * inv / 255).min(255) as u8;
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
            glow: style.glow.clamp(0., 1.),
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
    pub glow: f32,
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
            glow: 0.,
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

/// Bundled OFL traditional Chinese Kai-style subset, independent of system font
/// availability (including clean offline Windows).
pub fn han_font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        Font::from_bytes(
            include_bytes!("../assets/DichTranHanKai-Bold.ttf").as_slice(),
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
    targets_cells(board.cells(), legal, from)
}

fn targets_cells(cells: &[i8], legal: &[Move], from: Square) -> Vec<TargetMark> {
    legal
        .iter()
        .filter(|m| m.from() == from)
        .map(|m| {
            if cells[m.to().index()] == 0 {
                TargetMark::Empty(m.to())
            } else {
                TargetMark::Capture(m.to())
            }
        })
        .collect()
}

pub struct BoardView<'a, B = Board> {
    pub board: &'a B,
    pub legal: &'a [Move],
    pub selected: Option<Square>,
    pub focus: Option<Square>,
    pub last_move: Option<Move>,
    pub drag: Option<(Square, [f32; 2])>,
    /// Final (already committed) piece shown between squares during a short animation.
    pub animation: Option<(Square, [f32; 2], f32)>,
    pub drag_lift: f32,
    pub checked: Option<Square>,
    pub selected_response: MaterialResponse,
    pub pressed_response: Option<(Square, MaterialResponse)>,
}
/// Normalized touch on the piece surface. Cino porcelain's actual on/press
/// painter takes this pose; it is not an opacity fade on a finished sprite.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialResponse {
    pub on: f32,
    pub press: f32,
    pub touch: [f32; 2],
}
impl Default for MaterialResponse {
    fn default() -> Self {
        Self {
            on: 0.,
            press: 0.,
            touch: [0.5, 0.5],
        }
    }
}
impl MaterialResponse {
    pub fn selected() -> Self {
        Self {
            on: 1.,
            ..Self::default()
        }
    }
    fn key(self) -> [u8; 4] {
        [self.on, self.press, self.touch[0], self.touch[1]]
            .map(|v| (v.clamp(0., 1.) * 24.).round() as u8)
    }
}

/// Match projected ceramic pixels and desktop hit geometry.
pub const PIECE_RADIUS_FACTOR: f32 = 0.44;
pub const PIECE_CENTER_LIFT_FACTOR: f32 = 0.112;
pub const PIECE_HIT_Y_FACTOR: f32 = 0.37;

/// Flip pose for an already committed public reveal. No private piece code is
/// accepted: the face is always read from the projected board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoUpFlip {
    square: Square,
    revealed: i8,
    progress: f32,
}
impl CoUpFlip {
    pub fn from_committed_ply(ply: &CoUpPly, progress: f32) -> Option<Self> {
        let revealed = ply.revealed?;
        if !(2..=7).contains(&revealed.unsigned_abs()) || !progress.is_finite() {
            return None;
        }
        Some(Self {
            square: ply.mv.to(),
            revealed,
            progress,
        })
    }
    fn pose(self, cell: i8) -> (i8, f32, f32) {
        let progress = self.progress.clamp(0., 1.);
        let angle = progress * std::f32::consts::PI;
        let face = if progress < 0.5 {
            8 * cell.signum()
        } else {
            cell
        };
        (
            face,
            angle.cos().abs().max(0.045),
            angle.sin().max(0.) * 0.30,
        )
    }
}

/// Cached static wooden board and 14 porcelain sprites. During a drag the renderer
/// only copies the background and sprites, then paints the changing highlights.
#[derive(Default)]
pub struct BoardPainter {
    cached: Option<(u32, u32, Canvas)>,
    pieces: Vec<Canvas>,
    hidden_pieces: Option<[Canvas; 2]>,
    piece_size: u32,
    dark_glaze: bool,
    selected_piece: Option<(i8, [u8; 4], Canvas)>,
    pressed_piece: Option<(i8, [u8; 4], Canvas)>,
}
impl BoardPainter {
    pub fn dark_glaze(&mut self, enabled: bool) {
        if self.dark_glaze != enabled {
            self.dark_glaze = enabled;
            self.pieces.clear();
            self.hidden_pieces = None;
            self.selected_piece = None;
            self.pressed_piece = None;
        }
    }
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        _font: &Font,
        view: &BoardView<'_>,
    ) {
        self.paint_cells(canvas, geometry, view, view.board.cells(), None);
    }

    /// A separate v2 entry point; it accepts only viewer-projected board cells.
    /// The Host determines legality and reveals before this render starts.
    pub fn paint_co_up(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, CoUpBoard>,
        flip: Option<CoUpFlip>,
    ) {
        let flip = flip.filter(|f| {
            f.progress.is_finite()
                && view.last_move.is_some_and(|m| m.to() == f.square)
                && view.board.cells()[f.square.index()] == f.revealed
                && view.drag.is_none()
        });
        self.paint_cells(canvas, geometry, view, view.board.cells(), flip);
    }

    fn paint_cells<B>(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, B>,
        cells: &[i8],
        flip: Option<CoUpFlip>,
    ) {
        let bounds = geometry.bounds();
        let w = bounds.width.ceil() as u32;
        let h = bounds.height.ceil() as u32;
        let pitch = geometry.pitch();
        if self
            .cached
            .as_ref()
            .is_none_or(|(cw, ch, _)| *cw != w || *ch != h)
        {
            self.cached = Canvas::new(w, h).map(|mut base| {
                make_projected_board(&mut base, pitch);
                (w, h, base)
            });
        }
        if let Some((_, _, base)) = &self.cached {
            canvas.blit(base, bounds.x.round() as i32, bounds.y.round() as i32);
        }
        let desired = (pitch * 0.94).round() as u32;
        if self.piece_size != desired || self.pieces.len() != 14 {
            self.piece_size = desired;
            self.pieces.clear();
            self.hidden_pieces = None;
            self.selected_piece = None;
            self.pressed_piece = None;
            for side in [false, true] {
                for piece in 1..=7 {
                    self.pieces.push(piece_sprite(
                        desired,
                        side,
                        piece,
                        self.dark_glaze,
                        MaterialResponse::default(),
                    ));
                }
            }
        }
        if (cells.iter().any(|c| c.unsigned_abs() == 8) || flip.is_some())
            && self.hidden_pieces.is_none()
        {
            self.hidden_pieces = Some([false, true].map(|red| {
                piece_sprite(
                    desired,
                    red,
                    8,
                    self.dark_glaze,
                    MaterialResponse::default(),
                )
            }));
        }
        let at = |sq| geometry.point(sq);
        if let Some(m) = view.last_move {
            for sq in [m.from(), m.to()] {
                corners(
                    canvas,
                    at(sq),
                    pitch * 0.36,
                    pitch * 0.12,
                    [145, 89, 28, 220],
                    1.4,
                );
            }
        }
        let mut captures = Vec::new();
        if let Some(sq) = view.selected {
            for mark in targets_cells(cells, view.legal, sq) {
                match mark {
                    TargetMark::Empty(s) => {
                        let p = at(s);
                        canvas.ellipse(
                            p,
                            pitch * geometry.scale_at(p) * 0.10,
                            geometry.vertical_pitch() * 0.10,
                            [25, 114, 91, 255],
                        );
                    }
                    TargetMark::Capture(s) => captures.push(s),
                }
            }
        }
        // Paint from far to near so foreground bodies occlude their neighbours
        // consistently with viewing direction, not with protocol side.
        let indices: Vec<usize> = if geometry.orientation == Orientation::RedBelow {
            (0..90).collect()
        } else {
            (0..90).rev().collect()
        };
        for i in indices {
            let cell = cells[i];
            if cell == 0 {
                continue;
            }
            let sq = Square::from_index(i as u8).expect("board cell");
            if view.drag.is_some_and(|(origin, _)| origin == sq)
                || view.animation.is_some_and(|(dest, _, _)| dest == sq)
            {
                continue;
            }
            let response = if let Some((press, r)) = view.pressed_response.filter(|(s, _)| *s == sq)
            {
                let _ = press;
                Some((r, true))
            } else if view.selected == Some(sq) {
                Some((view.selected_response, false))
            } else {
                None
            };
            if let Some(f) = flip.filter(|f| f.square == sq) {
                let (face, width, lift) = f.pose(cell);
                self.piece_pose(canvas, face, at(sq), geometry, lift, response, width);
            } else {
                self.piece(canvas, cell, at(sq), geometry, 0., response);
            }
        }
        for sq in captures {
            let p = at(sq);
            let scale = geometry.scale_at(p);
            canvas.oval_ring(
                [p[0], p[1] - pitch * scale * 0.11],
                pitch * scale * 0.48,
                pitch * scale * 0.385,
                (pitch * 0.035).max(1.6),
                JADE,
            );
        }
        if let Some(sq) = view.selected {
            let p = at(sq);
            let scale = geometry.scale_at(p);
            corners(
                canvas,
                p,
                pitch * scale * 0.47,
                pitch * 0.145,
                JADE,
                (pitch * 0.026).max(1.4),
            );
        }
        if let Some(sq) = view.focus {
            // Board is a light wood surface even in the dark app: dark outer
            // focus corners plus a light inner stroke remain visible on both.
            corners(canvas, at(sq), pitch * 0.45, pitch * 0.13, INK, 4.);
            corners(canvas, at(sq), pitch * 0.45, pitch * 0.13, IVORY, 1.5);
        }
        if let Some(sq) = view.checked {
            let p = at(sq);
            let scale = geometry.scale_at(p);
            canvas.oval_ring(
                [p[0], p[1] - pitch * scale * 0.11],
                pitch * scale * 0.465,
                pitch * scale * 0.37,
                2.5,
                [212, 58, 38, 255],
            );
        }
        if let Some((sq, p, lift)) = view.animation {
            let cell = cells[sq.index()];
            if cell != 0 {
                let moving_face = if flip.is_some_and(|f| f.square == sq) {
                    cell.signum() * 8
                } else {
                    cell
                };
                self.piece(canvas, moving_face, p, geometry, lift, None);
            }
        }
        if let Some((sq, p)) = view.drag {
            let cell = cells[sq.index()];
            if cell != 0 {
                self.piece(
                    canvas,
                    cell,
                    p,
                    geometry,
                    view.drag_lift.clamp(0., 1.) * 0.34,
                    Some((
                        view.pressed_response
                            .filter(|(s, _)| *s == sq)
                            .map_or(view.selected_response, |(_, r)| r),
                        true,
                    )),
                );
            }
        }
    }
    fn piece(
        &mut self,
        canvas: &mut Canvas,
        cell: i8,
        p: [f32; 2],
        geometry: BoardGeometry,
        lift: f32,
        response: Option<(MaterialResponse, bool)>,
    ) {
        self.piece_pose(canvas, cell, p, geometry, lift, response, 1.);
    }
    #[allow(clippy::too_many_arguments)]
    fn piece_pose(
        &mut self,
        canvas: &mut Canvas,
        cell: i8,
        p: [f32; 2],
        geometry: BoardGeometry,
        lift: f32,
        response: Option<(MaterialResponse, bool)>,
        width_factor: f32,
    ) {
        let scale = geometry.scale_at(p);
        let unit = geometry.pitch() * scale;
        let rx = unit * PIECE_RADIUS_FACTOR * width_factor;
        let ry = unit * PIECE_RADIUS_FACTOR * 0.78;
        // Contact shadow is on the board, not attached to the lifted piece.
        canvas.ellipse(
            [p[0] + unit * 0.035, p[1] + unit * 0.075],
            rx * (1. + lift * 0.3),
            ry * (0.94 + lift * 0.12),
            [35, 18, 10, (70. - lift * 60.).max(12.) as u8],
        );
        for layer in (0..4).rev() {
            let spread = layer as f32 * unit * 0.012 + lift * unit * 0.11;
            canvas.ellipse(
                [
                    p[0] + unit * (0.02 + lift * 0.25),
                    p[1] + unit * (0.045 + lift * 0.12),
                ],
                rx * 0.97 + spread,
                ry * 0.90 + spread,
                [33, 17, 9, (24. - lift * 35.).max(4.) as u8],
            );
        }
        let compression = response.map_or(0., |(r, _)| r.press * 0.025);
        let raised = unit * lift - unit * compression;
        let depth = unit * 0.16;
        let center = [p[0], p[1] - raised - unit * PIECE_CENTER_LIFT_FACTOR];
        let side = if cell < 0 && self.dark_glaze {
            [24, 36, 62, 255]
        } else if cell > 0 {
            [121, 58, 37, 255]
        } else {
            [57, 69, 86, 255]
        };
        // Extruded hard ceramic wall and bright upper lip. The face above is
        // a real porcelain render warped into the viewing plane.
        canvas.ellipse([center[0], center[1] + depth], rx, ry, side);
        canvas.ellipse(
            [center[0], center[1] + depth * 0.52],
            rx,
            ry,
            if cell < 0 && self.dark_glaze {
                [68, 81, 117, 255]
            } else if cell > 0 {
                [198, 147, 103, 255]
            } else {
                [154, 170, 184, 255]
            },
        );
        let ix = usize::from(cell.unsigned_abs() - 1) + if cell > 0 { 7 } else { 0 };
        let sprite = if let Some((response, pressed)) = response {
            let cache = if pressed {
                &mut self.pressed_piece
            } else {
                &mut self.selected_piece
            };
            let key = response.key();
            if cache
                .as_ref()
                .is_none_or(|(old, k, _)| *old != cell || *k != key)
            {
                *cache = Some((
                    cell,
                    key,
                    piece_sprite(
                        self.piece_size,
                        cell > 0,
                        cell.unsigned_abs(),
                        self.dark_glaze,
                        response,
                    ),
                ));
            }
            cache.as_ref().map(|(_, _, pic)| pic)
        } else if cell.unsigned_abs() == 8 {
            self.hidden_pieces
                .as_ref()
                .map(|p| &p[usize::from(cell > 0)])
        } else {
            self.pieces.get(ix)
        };
        if let Some(pic) = sprite {
            let width = pic.width() as f32 * scale * width_factor;
            let height = pic.height() as f32 * scale * 0.78;
            canvas.blit_scaled(
                pic,
                Rect {
                    x: center[0] - width / 2.,
                    y: center[1] - height / 2.,
                    width,
                    height,
                },
            );
        }
    }
}

/// Warp a real lacquer/wood material face into the board's trapezoid. The rim
/// and side wall use the same lamp; no unprojected bitmap grid is left on top.
fn make_projected_board(c: &mut Canvas, p: f32) {
    c.fill([0, 0, 0, 0]);
    let flat_w = (9.34 * p).ceil() as u32;
    let flat_h = (10.34 * p).ceil() as u32;
    let mut flat = Canvas::new(flat_w, flat_h).expect("board face");
    make_base(&mut flat, p);
    let cx = c.width() as f32 / 2.;
    let top = 0.;
    let bottom = flat_h as f32 * BoardGeometry::VERTICAL;
    let far = flat_w as f32 * BoardGeometry::row_scale(-0.67) / 2.;
    let near = flat_w as f32 * BoardGeometry::row_scale(9.67) / 2.;
    let depth = p * 0.38;
    // Layered soft contact shadow below the board. Only one light direction.
    for i in (0..6).rev() {
        let spread = i as f32 * p * 0.022;
        let dy = depth + p * 0.10 + spread;
        c.polygon(
            &[
                [cx - far - spread, top + dy],
                [cx + far + spread, top + dy],
                [cx + near + spread, bottom + dy],
                [cx - near - spread, bottom + dy],
            ],
            [14, 8, 4, 12],
        );
    }
    let tl = [cx - far, top];
    let tr = [cx + far, top];
    let bl = [cx - near, bottom];
    let br = [cx + near, bottom];
    c.polygon(
        &[tr, br, [br[0], br[1] + depth], [tr[0], tr[1] + depth]],
        [45, 21, 12, 255],
    );
    c.polygon(
        &[tl, bl, [bl[0], bl[1] + depth], [tl[0], tl[1] + depth]],
        [72, 35, 15, 255],
    );
    c.polygon(
        &[
            bl,
            br,
            [br[0] - p * 0.05, br[1] + depth],
            [bl[0] + p * 0.05, bl[1] + depth],
        ],
        [94, 45, 20, 255],
    );
    c.line(
        [bl[0] + p * 0.13, bottom + depth * 0.28],
        [br[0] - p * 0.13, bottom + depth * 0.28],
        p * 0.024,
        [180, 115, 50, 225],
    );
    c.line(
        [bl[0] + p * 0.10, bottom + depth * 0.86],
        [br[0] - p * 0.10, bottom + depth * 0.86],
        p * 0.027,
        [42, 18, 9, 255],
    );
    for y in 0..(bottom.ceil() as u32).min(c.height()) {
        let sy = (y as f32 / BoardGeometry::VERTICAL).min(flat_h as f32 - 1.);
        let row = sy / p - 0.67;
        let scale = BoardGeometry::row_scale(row);
        let half = flat_w as f32 * scale / 2.;
        let start = (cx - half).ceil().max(0.) as u32;
        let end = (cx + half).floor().min(c.width() as f32) as u32;
        for x in start..end {
            let sx = ((x as f32 - cx) / scale + flat_w as f32 / 2.).clamp(0., flat_w as f32 - 1.);
            let x0 = sx.floor() as usize;
            let y0 = sy.floor() as usize;
            let x1 = (x0 + 1).min(flat_w as usize - 1);
            let y1 = (y0 + 1).min(flat_h as usize - 1);
            let fx = sx - x0 as f32;
            let fy = sy - y0 as f32;
            let rgba = flat.rgba();
            let a = (y0 * flat_w as usize + x0) * 4;
            let b = (y0 * flat_w as usize + x1) * 4;
            let d = (y1 * flat_w as usize + x0) * 4;
            let e = (y1 * flat_w as usize + x1) * 4;
            let color = std::array::from_fn(|k| {
                let top = rgba[a + k] as f32 * (1. - fx) + rgba[b + k] as f32 * fx;
                let bottom = rgba[d + k] as f32 * (1. - fx) + rgba[e + k] as f32 * fx;
                (top * (1. - fy) + bottom * fy).round() as u8
            });
            c.premultiplied_pixel(x, y, color);
        }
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
fn piece_sprite(
    size: u32,
    red: bool,
    piece: u8,
    dark_glaze: bool,
    response: MaterialResponse,
) -> Canvas {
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
            accent: if response.on > 0. {
                [16, 78, 66]
            } else if red {
                [166, 32, 22]
            } else {
                [45, 58, 80]
            },
            radius: r,
            on: response.on,
            press: response.press,
            glow: response.press * 0.45,
            touch: Some((
                response.touch[0] * rect.width,
                response.touch[1] * rect.height,
            )),
            seed: u32::from(piece),
        },
    );
    // Fired colored rim and fine gold inlay; the Cino glaze and contact
    // light remain intact inside the rings. Two offset bands give the rim
    // an actual relief rather than a flat tinted face.
    let outline = if response.on > 0. {
        [12, 94, 75, 255]
    } else if red {
        [127, 32, 21, 255]
    } else if dark_glaze {
        [91, 133, 171, 255]
    } else {
        [36, 55, 82, 255]
    };
    c.oval_ring(center, r * 0.93, r * 0.93, (r * 0.13).max(1.), outline);
    c.oval_ring(
        [center[0] - r * 0.012, center[1] - r * 0.018],
        r * 0.87,
        r * 0.87,
        (r * 0.04).max(0.7),
        [245, 204, 120, 235],
    );
    c.oval_ring(
        center,
        r * 0.80,
        r * 0.80,
        (r * 0.024).max(0.5),
        if !red && dark_glaze {
            [144, 180, 209, 180]
        } else {
            [120, 80, 49, 155]
        },
    );
    let cell = if red { piece as i8 } else { -(piece as i8) };
    let Some(glyph) = piece_glyph(cell) else {
        // The sealed porcelain back has one neutral engraved seal, common to
        // every hidden identity. Nothing in this sprite depends on the bag.
        c.oval_ring(center, r * 0.38, r * 0.38, (r * 0.035).max(0.65), outline);
        c.oval_ring(
            [center[0] - r * 0.012, center[1] - r * 0.02],
            r * 0.34,
            r * 0.34,
            (r * 0.025).max(0.55),
            [245, 204, 120, 185],
        );
        return c;
    };
    let i = ((center[1] as usize) * c.width() as usize + center[0] as usize) * 4;
    let rgb = &c.rgba()[i..i + 3];
    let dark_surface =
        (u32::from(rgb[0]) * 21 + u32::from(rgb[1]) * 72 + u32::from(rgb[2]) * 7) / 100 < 120;
    let glyph_size = size as f32 * 0.69;
    let relief = (size as f32 * 0.018).max(0.6);
    c.glyph(
        han_font(),
        glyph,
        [center[0] + relief, center[1] + relief],
        glyph_size,
        if dark_surface {
            [3, 13, 23, 220]
        } else {
            [91, 57, 35, 120]
        },
    );
    c.glyph(
        han_font(),
        glyph,
        [center[0] - relief * 0.5, center[1] - relief * 0.5],
        glyph_size,
        if dark_surface {
            [198, 224, 244, 180]
        } else {
            [255, 249, 220, 230]
        },
    );
    c.glyph(
        han_font(),
        glyph,
        center,
        glyph_size,
        if dark_surface {
            IVORY
        } else if red {
            [132, 20, 12, 255]
        } else {
            [14, 29, 49, 255]
        },
    );
    c
}
