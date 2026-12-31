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
    touch_view: bool,
}
const BOARD_MARGIN: f32 = 0.85;
const FLAT_BOARD_WIDTH: f32 = 8. + 2. * BOARD_MARGIN;
const FLAT_BOARD_HEIGHT: f32 = 9. + 2. * BOARD_MARGIN;
const BOARD_WIDTH: f32 = 10.36;
impl BoardGeometry {
    // A low table seen from the Red side: row depth recedes, the near edge
    // is wider and the face is foreshortened. Protocol coordinates do not change.
    const VERTICAL: f32 = 0.79;
    pub fn fit(area: Rect, orientation: Orientation) -> Option<Self> {
        Self::fit_for_touch(area, orientation, false)
    }
    /// On a compact touch viewport, reduce the foreshortening so the far
    /// intersections are easier to target. The same geometry drives hit-testing.
    pub fn fit_for_touch(area: Rect, orientation: Orientation, touch_view: bool) -> Option<Self> {
        if ![area.x, area.y, area.width, area.height]
            .into_iter()
            .all(f32::is_finite)
        {
            return None;
        }
        let vertical = if touch_view { 0.91 } else { Self::VERTICAL };
        let pitch = (area.width / 10.4).min(area.height / if touch_view { 10.55 } else { 9.35 });
        if pitch < 4. {
            return None;
        }
        let center = area.center();
        Some(Self {
            area,
            pitch,
            origin: [center[0], center[1] - pitch * (9. * vertical + 0.65) / 2.],
            orientation,
            touch_view,
        })
    }
    fn row_scale(self, row: f32) -> f32 {
        if self.touch_view {
            0.91 + (row + 0.67) * 0.009
        } else {
            0.76 + (row + 0.67) * 0.025
        }
    }
    pub fn pitch(self) -> f32 {
        self.pitch
    }
    pub fn area(self) -> Rect {
        self.area
    }
    pub fn vertical_pitch(self) -> f32 {
        self.pitch
            * if self.touch_view {
                0.91
            } else {
                Self::VERTICAL
            }
    }
    pub fn scale_at(self, point: [f32; 2]) -> f32 {
        let row = (point[1] - self.origin[1]) / self.vertical_pitch();
        self.row_scale(row.clamp(-BOARD_MARGIN, 9. + BOARD_MARGIN))
    }
    pub fn project(self, col: f32, row: f32) -> [f32; 2] {
        [
            self.origin[0] + (col - 4.) * self.pitch * self.row_scale(row),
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
        let col = 4. + (point[0] - self.origin[0]) / (self.pitch * self.row_scale(row));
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
            x: self.origin[0] - self.pitch * BOARD_WIDTH / 2.,
            y: self.origin[1] - self.vertical_pitch() * BOARD_MARGIN,
            width: self.pitch * BOARD_WIDTH,
            height: self.vertical_pitch() * FLAT_BOARD_HEIGHT + self.pitch * 0.65,
        }
    }
}

/// A legible glyph mask tinted by a sampled pigment, independent of the
/// physical material underneath. Texture coordinates follow the text, not
/// the window, and its contrast remains anchored to the chosen foreground.
pub struct InkPaint<'a> {
    pub pigment: &'a [u8; 104 * 68],
    pub midpoint: u8,
    pub foreground: [u8; 4],
}
impl InkPaint<'_> {
    fn color(&self, x: i32, y: i32) -> [u8; 4] {
        let i = y.rem_euclid(68) as usize * 104 + x.rem_euclid(104) as usize;
        let variation = (i16::from(self.pigment[i]) - i16::from(self.midpoint)) * 2;
        let mut color = self.foreground;
        for channel in &mut color[..3] {
            *channel = (i16::from(*channel) + variation).clamp(0, 255) as u8;
        }
        color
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
    /// Replace every pixel with an already rendered same-size layer.
    /// Unlike blit this does not perform source-over alpha composition.
    pub fn copy_pixels_from(&mut self, other: &Canvas) -> bool {
        if (self.width(), self.height()) != (other.width(), other.height()) {
            return false;
        }
        self.pixmap.data_mut().copy_from_slice(other.rgba());
        true
    }
    // The native frame already contains the room and chrome. Trim only fully
    // transparent margins of the stationary layer before source-over; the
    // exact integer origin preserves every visible pixel and shadow.
    fn trim_transparent(self) -> (Self, [i32; 2]) {
        let (w, h) = (self.width() as usize, self.height() as usize);
        let (mut left, mut top, mut right, mut bottom) = (w, h, 0, 0);
        for (y, row) in self.rgba().chunks_exact(w * 4).enumerate() {
            let mut alpha = row[3..].iter().step_by(4);
            let Some(first) = alpha.position(|&a| a != 0) else {
                continue;
            };
            let last = row[3..]
                .iter()
                .step_by(4)
                .rposition(|&a| a != 0)
                .unwrap_or(first);
            left = left.min(first);
            right = right.max(last + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
        if left >= right || top >= bottom || (left == 0 && top == 0 && right == w && bottom == h) {
            return (self, [0, 0]);
        }
        let Some(rect) = tiny_skia::IntRect::from_xywh(
            left as i32,
            top as i32,
            (right - left) as u32,
            (bottom - top) as u32,
        ) else {
            return (self, [0, 0]);
        };
        match self.pixmap.clone_rect(rect) {
            Some(pixmap) => (Self { pixmap }, [left as i32, top as i32]),
            None => (self, [0, 0]),
        }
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
        self.table_light_mode(false);
    }
    /// Two lamps on the same warm wood room; no color inversion.
    pub fn table_light_mode(&mut self, daylight: bool) {
        let w = self.width() as usize;
        let h = self.height() as usize;
        for (y, row) in self.pixmap.data_mut().chunks_exact_mut(w * 4).enumerate() {
            let ny = y as f32 / h as f32 - 0.40;
            for (x, p) in row.chunks_exact_mut(4).enumerate() {
                let nx = x as f32 / w as f32 - 0.43;
                let light = (1. - (nx * nx * 2.9 + ny * ny * 2.1)).clamp(0., 1.).powi(2);
                let grain =
                    ((x.wrapping_mul(1103515245) ^ y.wrapping_mul(2654435761)) & 7) as f32 / 7.;
                let base = if daylight {
                    [206., 190., 164.]
                } else {
                    [16., 12., 8.]
                };
                let lamp = if daylight {
                    [38., 37., 38.]
                } else {
                    [15., 10., 5.]
                };
                p.copy_from_slice(&[
                    (base[0] + lamp[0] * light + grain) as u8,
                    (base[1] + lamp[1] * light + grain) as u8,
                    (base[2] + lamp[2] * light + grain) as u8,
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
        self.text_color(font, text, at, size, center, |_, _| color);
    }
    pub fn ink_text(
        &mut self,
        font: &Font,
        text: &str,
        at: [f32; 2],
        size: f32,
        ink: InkPaint<'_>,
        center: bool,
    ) {
        let ratio = (size / 24.).max(0.75);
        self.text_color(font, text, at, size, center, |x, y| {
            ink.color(
                ((x as f32 - at[0]) / ratio).floor() as i32,
                ((y as f32 - at[1]) / ratio).floor() as i32,
            )
        });
    }
    fn text_color(
        &mut self,
        font: &Font,
        text: &str,
        at: [f32; 2],
        size: f32,
        center: bool,
        color: impl Fn(i32, i32) -> [u8; 4],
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
                        let (px, py) = (dx + col as i32, dy + row as i32);
                        self.blend_pixel(px, py, color(px, py), a);
                    }
                }
            }
            x += m.advance_width;
        }
    }
    pub fn glyph(&mut self, font: &Font, ch: char, center: [f32; 2], size: f32, color: [u8; 4]) {
        let (m, coverage) = font.rasterize(ch, size);
        self.glyph_mask(&m, &coverage, center, color);
    }
    fn glyph_mask(
        &mut self,
        m: &fontdue::Metrics,
        coverage: &[u8],
        center: [f32; 2],
        color: [u8; 4],
    ) {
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
                let color = if width > w || height > h {
                    let sx1 = ((u64::from(x + 1) * u64::from(width)).div_ceil(u64::from(w)))
                        .min(u64::from(width)) as usize;
                    let sy1 = ((u64::from(y + 1) * u64::from(height)).div_ceil(u64::from(h)))
                        .min(u64::from(height)) as usize;
                    let mut sums = [0_u64; 4];
                    let mut n = 0_u64;
                    for yy in sy..sy1.max(sy + 1) {
                        for xx in sx..sx1.max(sx + 1) {
                            let k = (yy * width as usize + xx) * 4;
                            let a = u64::from(rgba[k + 3]);
                            for j in 0..3 {
                                sums[j] += u64::from(rgba[k + j]) * a;
                            }
                            sums[3] += a;
                            n += 1;
                        }
                    }
                    std::array::from_fn(|j| {
                        if j == 3 {
                            (sums[3] / n.max(1)) as u8
                        } else {
                            (sums[j] / sums[3].max(1)) as u8
                        }
                    })
                } else {
                    [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
                };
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
                MaterialKind::Paper => Kind::Paper,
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
    /// Polished natural wood face. Long fibres have uneven spacing, a
    /// cathedral figure, broken pores and occasional curl; no tiled or
    /// periodic stripe texture. The same deterministic grain sits beneath
    /// the one upper-left lamp and a thin satin finish.
    fn wood(&mut self, rect: Rect, radius: f32, light: bool) {
        let base = if light {
            [213., 164., 97.]
        } else {
            [175., 119., 66.]
        };
        self.wood_tone(rect, radius, base);
    }
    fn wood_tone(&mut self, rect: Rect, radius: f32, base: [f32; 3]) {
        let x0 = rect.x.round() as i32;
        let y0 = rect.y.round() as i32;
        let w = rect.width.round().max(1.) as i32;
        let h = rect.height.round().max(1.) as i32;
        // Continuous, seeded value noise. Distinct frequencies model
        // growth, ribbon fibres and pores rather than a repeating sine.
        let noise = |x: f32, seed: u32| {
            let hash = |n: i32| {
                let mut k = (n as u32).wrapping_mul(0x9e37_79b9) ^ seed;
                k ^= k >> 16;
                k = k.wrapping_mul(0x7feb_352d);
                k ^= k >> 15;
                k = k.wrapping_mul(0x846c_a68b);
                k ^= k >> 16;
                (k >> 8) as f32 / 16_777_215. * 2. - 1.
            };
            let n = x.floor() as i32;
            let t = x - n as f32;
            let t = t * t * (3. - 2. * t);
            hash(n) * (1. - t) + hash(n + 1) * t
        };
        let fine_scale = (h as f32 / 125.).min(1.);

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
                // Growth lines run lengthwise. An asymmetrical cathedral
                // figure bends gently rather than repeating every few rows.
                // Local curl diverts fibres around one small dark inclusion.
                let du = u - 0.23;
                let dv = v - 0.73;
                let knot = (-du * du * 46. - dv * dv * 95.).exp();
                let cathedral = (u - 0.40).powi(2) * (0.12 - 0.08 * v);
                let warp = 0.035 * noise(u * 2.5 + v * 0.47, 71)
                    + 0.012 * noise(u * 9.1 + v * 1.6, 93)
                    + 0.024 * knot * (dv * 15.).clamp(-1., 1.);
                let fibre = v + cathedral + warp;
                let broad = noise(fibre * 14., 103);
                let ribbon = noise(fibre * 47. + 0.17 * noise(u * 4., 17), 159);
                let late = noise(fibre * 93. + 0.30 * noise(u * 6., 23), 331);
                let filament = noise(fibre * 238. + 0.20 * noise(u * 11., 43), 517);
                let pore = ((noise(fibre * 341., 619) - 0.33).max(0.)
                    * (noise(u * 28. + fibre * 17., 727) + 0.2).max(0.))
                    * fine_scale;
                let grain = broad * 9. + ribbon * 8. - (late - 0.28).max(0.) * 15.
                    + filament * 4.5 * fine_scale
                    - pore * 15.
                    - knot * (1. + 2. * (noise(fibre * 66., 811) + 1.));
                // The finish brightens the tops of fibres but doesn't
                // replace the grain with a broad white plastic highlight.
                let sheen = 7. * (-((u - 0.12) * 1.9 + (v - 0.18) * 1.4).powi(2) * 2.7).exp()
                    + 3.5 * (1. - u) * (1. - v);
                let edge = (u.min(1. - u).min(v.min(1. - v)) * 36.).clamp(0., 1.);
                let illumination = sheen - 3. - 7. * (1. - edge).powi(2) - 3. * v;
                // Wood colour varies as the fibre pigments change; light
                // is added separately, not baked into a monochrome stripe.
                let amber = broad * 1.8 + ribbon * 1.3;
                self.blend_pixel(
                    x0 + x,
                    y0 + y,
                    [
                        (base[0] + grain * 1.10 + illumination + amber).clamp(0., 255.) as u8,
                        (base[1] + grain * 0.88 + illumination + amber * 0.43).clamp(0., 255.)
                            as u8,
                        (base[2] + grain * 0.63 + illumination * 0.87).clamp(0., 255.) as u8,
                        255,
                    ],
                    255,
                );
            }
        }
    }
    /// Solid mother-of-pearl inlay, a cut mosaic of shell lamellae, not
    /// liquid water or animated rainbow. The same lamp lights every shard.
    fn nacre_patch(&mut self, r: Rect) {
        let x0 = r.x.round() as i32;
        let y0 = r.y.round() as i32;
        let w = r.width.round().max(1.) as i32;
        let h = r.height.round().max(1.) as i32;
        for y in 0..h {
            for x in 0..w {
                let u = x as f32 / w as f32;
                let v = y as f32 / h as f32;
                let cut_u = u + 0.012 * (v * 4.7).sin();
                let cuts = [0.12, 0.27, 0.43, 0.61, 0.79, 0.93];
                let shard = cuts.iter().filter(|&&t| cut_u > t).count() as f32;
                let lamella = (v * 9.5 + u * 13. + shard * 0.6 + (u * 19.).sin() * 0.3).sin();
                let hue = (u * 12. + v * 5. + shard * 0.48).cos();
                let glint = 8. * (1. - u) * (1. - v) + 3. * lamella;
                let seam = if cuts.iter().any(|&t| (cut_u - t).abs() < 0.0015) {
                    5.
                } else {
                    0.
                };
                let edge = (u.min(1. - u).min(v.min(1. - v)) * 30.).clamp(0., 1.);
                let light = glint - seam - 14. * (1. - edge);
                let rgba = [
                    (195. + light + 13. * hue).clamp(0., 255.) as u8,
                    (213. + light + 5. * lamella).clamp(0., 255.) as u8,
                    (205. + light - 9. * hue).clamp(0., 255.) as u8,
                    255,
                ];
                self.blend_pixel(x0 + x, y0 + y, rgba, 255);
            }
        }
    }
    /// Color variation within a solid polished stone/alloy. The underlying
    /// Cino surface contributes light/press; this translucent pigment is
    /// not a repeated image or a fake glass transparency.
    fn mineral_wash(
        &mut self,
        rect: Rect,
        material: PieceMaterial,
        red: bool,
        response: MaterialResponse,
    ) {
        let center = rect.center();
        let r = rect.width.min(rect.height) * 0.48;
        for y in rect.y.floor() as i32..(rect.y + rect.height).ceil() as i32 {
            for x in rect.x.floor() as i32..(rect.x + rect.width).ceil() as i32 {
                let u = (x as f32 - center[0]) / r;
                let v = (y as f32 - center[1]) / r;
                let d = u * u + v * v;
                if d > 1. {
                    continue;
                }
                let z = (1. - d).sqrt();
                let light = (0.58 * z - 0.37 * u - 0.35 * v).clamp(0., 1.);
                let vein = ((u * 3.8 + v * 1.7 + 0.48 * (u * 6.5 - v * 4.).sin())
                    .sin()
                    .abs()
                    .powf(8.))
                    * 0.55
                    + (u * 12. + v * 8. + (v * 7.).sin()).sin().abs().powf(5.) * 0.14;
                let (base, alpha): ([f32; 3], f32) = match material {
                    PieceMaterial::Jade => {
                        let a = if red {
                            [180., 209., 163.]
                        } else {
                            [135., 182., 155.]
                        };
                        (a.map(|x| x + light * 24. - vein * 39.), 145.)
                    }
                    PieceMaterial::Bronze => {
                        let patina = vein * 0.4;
                        (
                            [
                                204. + light * 42. - patina * 38.,
                                151. + light * 50. - patina * 20.,
                                85. + light * 37. - patina * 9.,
                            ],
                            205.,
                        )
                    }
                    _ => continue,
                };
                let selected = response.on * (0.25 + 0.75 * d);
                let accent = material.selection();
                let color = std::array::from_fn(|i| {
                    if i == 3 {
                        alpha as u8
                    } else {
                        (base[i] * (1. - selected * 0.26) + accent[i] as f32 * selected * 0.26)
                            .clamp(0., 255.) as u8
                    }
                });
                self.blend_pixel(x, y, color, 255);
            }
        }
    }
}

/// Historical tabletop choices, independent of piece material and game state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum BoardMaterial {
    #[default]
    Wood,
    Lacquer,
    Paper,
    Inlaid,
}
impl BoardMaterial {
    pub const ALL: [Self; 4] = [Self::Wood, Self::Lacquer, Self::Paper, Self::Inlaid];
    pub fn label(self) -> &'static str {
        match self {
            Self::Wood => "Gỗ mật",
            Self::Lacquer => "Sơn mài",
            Self::Paper => "Giấy mực",
            Self::Inlaid => "Khảm trai",
        }
    }
    fn depth(self) -> f32 {
        match self {
            Self::Wood => 0.42,
            Self::Lacquer => 0.38,
            Self::Paper => 0.035,
            Self::Inlaid => 0.48,
        }
    }
    fn contact_reflection(self) -> f32 {
        match self {
            Self::Wood => 0.55,
            Self::Lacquer => 1.,
            Self::Paper => 0.12,
            Self::Inlaid => 0.86,
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PieceMaterial {
    #[default]
    Porcelain,
    CarvedWood,
    Jade,
    Bronze,
}
impl PieceMaterial {
    pub const ALL: [Self; 4] = [Self::Porcelain, Self::CarvedWood, Self::Jade, Self::Bronze];
    pub fn label(self) -> &'static str {
        match self {
            Self::Porcelain => "Sứ men",
            Self::CarvedWood => "Gỗ khắc",
            Self::Jade => "Ngọc",
            Self::Bronze => "Đồng",
        }
    }
    /// Distinct motion in milliseconds and raised height from pitch.
    pub fn motion(self) -> (u64, u64, u64, f32) {
        match self {
            Self::Porcelain => (60, 140, 60, 0.34),
            Self::CarvedWood => (50, 130, 50, 0.38),
            Self::Jade => (65, 140, 65, 0.30),
            Self::Bronze => (70, 145, 70, 0.25),
        }
    }
    pub fn touch_timings(self) -> (u64, u64, u64) {
        match self {
            Self::Porcelain => (60, 190, 170),
            Self::CarvedWood => (60, 420, 170),
            Self::Jade => (65, 160, 180),
            Self::Bronze => (45, 140, 210),
        }
    }
    fn selection(self) -> [u8; 3] {
        match self {
            Self::Porcelain => [34, 81, 145],
            Self::CarvedWood => [184, 120, 45],
            Self::Jade => [20, 109, 78],
            Self::Bronze => [171, 111, 28],
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct MaterialPair {
    pub board: BoardMaterial,
    pub piece: PieceMaterial,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialKind {
    Porcelain,
    Lacquer,
    Paper,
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
    /// Hover only changes glaze reflection; it does not press or select.
    pub hover: f32,
    pub touch: [f32; 2],
}
impl Default for MaterialResponse {
    fn default() -> Self {
        Self {
            on: 0.,
            press: 0.,
            hover: 0.,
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
    fn key(self) -> [u8; 5] {
        [
            self.on,
            self.press,
            self.hover,
            self.touch[0],
            self.touch[1],
        ]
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

/// Public, non-moving composition. Positions are keyed exactly in physical
/// pixels; no hidden co-up data or transient moving piece is ever stored.
#[derive(PartialEq)]
struct StaticBoardKey {
    geometry: BoardGeometry,
    dimensions: (u32, u32),
    replace: bool,
    cells: Vec<i8>,
    legal: Vec<Move>,
    selected: Option<Square>,
    focus: Option<Square>,
    checked: Option<Square>,
    last_move: Option<Move>,
    drag_origin: Option<Square>,
    animation_dest: Option<Square>,
    selected_response: MaterialResponse,
    pressed_response: Option<(Square, MaterialResponse)>,
}
/// The board and stationary pieces can be composited once, with only the
/// moving disc, its contact shadow, and receiving square changing during drag.
#[derive(Default)]
pub struct BoardPainter {
    cached: Option<(u32, u32, f32, bool, Canvas)>,
    static_board: Option<(StaticBoardKey, Canvas, [i32; 2])>,
    // Cache the expensive board + penumbra on a transparent layer,
    // independently of which pieces/markers changed.
    frame_base: Option<(BoardGeometry, Canvas)>,
    materials: MaterialPair,
    pieces: Vec<Canvas>,
    hidden_pieces: Option<[Canvas; 2]>,
    piece_size: u32,
    layers: Option<PieceLayers>,
    dark_glaze: bool,
    selected_piece: Option<(i8, [u8; 5], Canvas)>,
    pressed_piece: Option<(i8, [u8; 5], Canvas)>,
}
impl BoardPainter {
    pub fn materials(&self) -> MaterialPair {
        self.materials
    }
    pub fn set_materials(&mut self, new: MaterialPair) {
        if self.materials.board != new.board {
            self.cached = None;
            self.frame_base = None;
        }
        if self.materials != new {
            self.static_board = None;
            self.layers = None;
            self.pieces.clear();
            self.hidden_pieces = None;
            self.selected_piece = None;
            self.pressed_piece = None;
        }
        self.materials = new;
    }
    pub fn dark_glaze(&mut self, enabled: bool) {
        if self.dark_glaze != enabled {
            self.dark_glaze = enabled;
            self.static_board = None;
            self.pieces.clear();
            self.hidden_pieces = None;
            self.selected_piece = None;
            self.pressed_piece = None;
            self.layers = None;
        }
    }
    /// The exact stationary board material, frame and cast shadow, without
    /// any game position, markers, capture or private information. The caller
    /// supplies the physical viewport geometry and can add empty drawers
    /// with paint_capture_drawer. Existing paint_frame behavior is unchanged.
    pub fn paint_material_frame(&self, canvas: &mut Canvas, geometry: BoardGeometry) -> bool {
        let bounds = geometry.bounds();
        let Some(mut base) = Canvas::new(bounds.width.ceil() as u32, bounds.height.ceil() as u32)
        else {
            return false;
        };
        make_projected_board(&mut base, geometry, self.materials.board);
        canvas.fill([0, 0, 0, 0]);
        paint_board_shadow(canvas, geometry, self.materials.board, base.width() as f32);
        canvas.blit(&base, bounds.x.round() as i32, bounds.y.round() as i32);
        true
    }
    /// Low pull-out wooden drawer with a deep well and a solid front lip.
    /// Board material colors carry into the frame; labels remain on the well.
    pub fn paint_capture_drawer(&self, c: &mut Canvas, r: Rect, scale: f32) {
        let lip = (5. * scale).max(3.);
        c.rounded(r, 4. * scale, [32, 17, 10, 255]);
        let tone = match self.materials.board {
            BoardMaterial::Wood => [150., 90., 44.],
            BoardMaterial::Paper => [128., 91., 61.],
            BoardMaterial::Lacquer => [68., 30., 18.],
            BoardMaterial::Inlaid => [99., 45., 29.],
        };
        // Bounded thin frame: a solid wooden rim and matte interior. The
        // small vessel is drawn every frame, so use a few shaped highlights
        // rather than regenerating per-pixel grain on each clock tick.
        let finish = |gain: f32| {
            [
                (tone[0] * gain) as u8,
                (tone[1] * gain) as u8,
                (tone[2] * gain) as u8,
                255,
            ]
        };
        c.rounded(r, 4. * scale, finish(1.0));
        c.line(
            [r.x + lip, r.y + scale],
            [r.x + r.width - lip, r.y + scale],
            scale.max(1.),
            finish(1.35),
        );
        c.line(
            [r.x + scale, r.y + lip],
            [r.x + scale, r.y + r.height - lip],
            scale.max(1.),
            finish(1.22),
        );
        let well = Rect {
            x: r.x + lip,
            y: r.y + lip * 0.6,
            width: r.width - 2. * lip,
            height: r.height - lip * 2.0,
        };
        c.rounded(well, 2. * scale, [37, 21, 14, 255]);
        c.line(
            [well.x, well.y],
            [well.x + well.width, well.y],
            scale.max(1.),
            [12, 7, 4, 255],
        );
        c.line(
            [r.x + lip, r.y + r.height - lip * 0.9],
            [r.x + r.width - lip, r.y + r.height - lip * 0.9],
            scale.max(1.),
            [177, 117, 59, 190],
        );
        let pull_y = r.y + r.height - lip * 0.45;
        c.ellipse(
            [r.center()[0], pull_y],
            5. * scale,
            1.6 * scale,
            [20, 13, 9, 255],
        );
        c.ellipse(
            [r.center()[0] - scale * 0.4, pull_y - scale * 0.3],
            4. * scale,
            1.3 * scale,
            [174, 132, 65, 245],
        );
    }
    /// A slot is computed from the full committed capture count, including
    /// a token in transit. The other tokens must not jump when it settles.
    pub fn capture_slot(r: Rect, count: usize, index: usize) -> Option<([f32; 2], f32)> {
        if index >= count {
            return None;
        }
        let columns = count.div_ceil(2).clamp(4, 8);
        let rows = count.div_ceil(columns).max(1);
        let slot = ((r.width - 4.) / columns as f32)
            .min(r.height / rows as f32)
            .min(30.);
        if slot < 4. {
            return None;
        }
        Some((
            [
                r.x + 2. + (index % columns) as f32 * slot + slot / 2.,
                r.y + (index / columns) as f32 * slot + slot / 2.,
            ],
            slot,
        ))
    }
    /// Draw public capture tokens, omitting only the one in transit. A
    /// sealed token is material code 8, never the concealed identity.
    pub fn paint_capture_discs(
        &mut self,
        canvas: &mut Canvas,
        r: Rect,
        cells: &[i8],
        omit_last: bool,
    ) {
        for (i, &cell) in cells.iter().enumerate() {
            if omit_last && i + 1 == cells.len() {
                continue;
            }
            if let Some((point, slot)) = Self::capture_slot(r, cells.len(), i) {
                self.paint_capture_token(canvas, cell, point, slot, 0.);
            }
        }
    }
    /// A single public material token in flight or at rest. The shadow
    /// stays on its reference plane while the solid disc is lifted.
    pub fn paint_capture_token(
        &mut self,
        canvas: &mut Canvas,
        cell: i8,
        point: [f32; 2],
        slot: f32,
        lift: f32,
    ) {
        let code = cell.unsigned_abs();
        if !(1..=8).contains(&code) || slot < 4. {
            return;
        }
        let size = self.piece_size.max(slot.round() as u32).max(8);
        let fallback;
        let sprite = if code == 8 {
            if self.hidden_pieces.is_none() {
                self.hidden_pieces = Some([false, true].map(|red| {
                    piece_sprite(
                        size,
                        red,
                        8,
                        self.dark_glaze,
                        self.materials.piece,
                        MaterialResponse::default(),
                    )
                }));
            }
            &self.hidden_pieces.as_ref().unwrap()[usize::from(cell > 0)]
        } else {
            let ix = usize::from(code - 1) + if cell > 0 { 7 } else { 0 };
            if let Some(sprite) = self.pieces.get(ix) {
                sprite
            } else {
                fallback = piece_sprite(
                    size,
                    cell > 0,
                    code,
                    self.dark_glaze,
                    self.materials.piece,
                    MaterialResponse::default(),
                );
                &fallback
            }
        };
        canvas.ellipse(
            [
                point[0] + slot * 0.06 + lift * 0.12,
                point[1] + slot * 0.15 + lift * 0.15,
            ],
            slot * (0.41 + (lift / slot).min(1.) * 0.09),
            slot * 0.23,
            [17, 9, 5, (150. - (lift / slot * 50.).min(80.)) as u8],
        );
        canvas.blit_scaled(
            sprite,
            Rect {
                x: point[0] - slot * 0.58,
                y: point[1] - slot * 0.44 - lift,
                width: slot * 1.16,
                height: slot * 0.88,
            },
        );
    }
    pub fn paint(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        _font: &Font,
        view: &BoardView<'_>,
    ) {
        self.paint_cells(canvas, geometry, view, view.board.cells(), None, false);
    }

    /// Paint an independent transparent board frame (e.g. browser canvas).
    /// Replaces the previous frame, so the cached stationary pixels can be
    /// copied directly instead of alpha-compositing the entire canvas.
    pub fn paint_frame(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_>,
    ) {
        self.paint_cells(canvas, geometry, view, view.board.cells(), None, true);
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
        self.paint_co_up_impl(canvas, geometry, view, flip, false);
    }

    /// Independent transparent frame, only using the public projection.
    pub fn paint_co_up_frame(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, CoUpBoard>,
        flip: Option<CoUpFlip>,
    ) {
        self.paint_co_up_impl(canvas, geometry, view, flip, true);
    }

    fn paint_co_up_impl(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, CoUpBoard>,
        flip: Option<CoUpFlip>,
        replace: bool,
    ) {
        let flip = flip.filter(|f| {
            f.progress.is_finite()
                // Finished flip is the normal public face; share the exact
                // stationary composition path (during transit it stays sealed).
                && (f.progress < 1. || view.animation.is_some())
                && view.last_move.is_some_and(|m| m.to() == f.square)
                && view.board.cells()[f.square.index()] == f.revealed
                && view.drag.is_none()
        });
        self.paint_cells(canvas, geometry, view, view.board.cells(), flip, replace);
    }

    fn paint_cells<B>(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, B>,
        cells: &[i8],
        flip: Option<CoUpFlip>,
        replace: bool,
    ) {
        let drag_origin = view.drag.map(|(sq, _)| sq);
        let animation_dest = view.animation.map(|(sq, _, _)| sq);
        let stationary = |sq| Some(sq) != drag_origin && Some(sq) != animation_dest;
        // During a stationary co-up flip the public face changes. In transit
        // the flipping disc is omitted from the stationary composition, so
        // the same cache is safe; paint_moving still uses the sealed face.
        let stationary_flip = flip.is_some_and(|f| Some(f.square) != animation_dest);
        if !stationary_flip && u64::from(canvas.width()) * u64::from(canvas.height()) <= 8_300_000 {
            let key = StaticBoardKey {
                geometry,
                dimensions: (canvas.width(), canvas.height()),
                replace,
                cells: cells.to_vec(),
                legal: if view.selected.is_some() || drag_origin.is_some() {
                    view.legal.to_vec()
                } else {
                    Vec::new()
                },
                selected: view.selected,
                focus: view.focus,
                checked: view.checked,
                last_move: view.last_move,
                drag_origin,
                animation_dest,
                selected_response: if view.selected.is_some_and(stationary) {
                    view.selected_response
                } else {
                    MaterialResponse::default()
                },
                pressed_response: view.pressed_response.filter(|(sq, _)| stationary(*sq)),
            };
            if self
                .static_board
                .as_ref()
                .is_none_or(|(prev, _, _)| prev != &key)
            {
                let old = self
                    .static_board
                    .take()
                    .map(|(_, layer, _)| layer)
                    .filter(|layer| (layer.width(), layer.height()) == key.dimensions);
                if let Some(mut layer) =
                    old.or_else(|| Canvas::new(key.dimensions.0, key.dimensions.1))
                {
                    layer.fill([0, 0, 0, 0]);
                    // The cache layer is transparent even on the native desk.
                    self.paint_stationary(&mut layer, geometry, view, cells, flip, true);
                    let (layer, offset) = if replace {
                        (layer, [0, 0])
                    } else {
                        layer.trim_transparent()
                    };
                    self.static_board = Some((key, layer, offset));
                }
            }
            if let Some((_, layer, offset)) = &self.static_board {
                if replace {
                    assert!(canvas.copy_pixels_from(layer));
                } else {
                    canvas.blit(layer, offset[0], offset[1]);
                }
            } else {
                if replace {
                    canvas.fill([0, 0, 0, 0]);
                }
                self.paint_stationary(canvas, geometry, view, cells, flip, replace);
            }
        } else {
            self.static_board = None;
            if replace {
                canvas.fill([0, 0, 0, 0]);
            }
            self.paint_stationary(canvas, geometry, view, cells, flip, replace);
        }
        // A reveal can arrive on a cache hit after the last sealed token
        // has disappeared from the public cells. Keep its transit sprite
        // available without putting its committed face in the static layer.
        if flip.is_some() && self.hidden_pieces.is_none() {
            self.hidden_pieces = Some([false, true].map(|red| {
                piece_sprite(
                    self.piece_size,
                    red,
                    8,
                    self.dark_glaze,
                    self.materials.piece,
                    MaterialResponse::default(),
                )
            }));
        }
        self.paint_moving(canvas, geometry, view, cells, flip);
    }

    fn paint_stationary<B>(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, B>,
        cells: &[i8],
        flip: Option<CoUpFlip>,
        replace: bool,
    ) {
        let bounds = geometry.bounds();
        let w = bounds.width.ceil() as u32;
        let h = bounds.height.ceil() as u32;
        let pitch = geometry.pitch();
        if self.cached.as_ref().is_none_or(|(cw, ch, cp, ct, _)| {
            *cw != w || *ch != h || *cp != pitch || *ct != geometry.touch_view
        }) {
            self.cached = Canvas::new(w, h).map(|mut base| {
                make_projected_board(&mut base, geometry, self.materials.board);
                (w, h, pitch, geometry.touch_view, base)
            });
        }
        if let Some((_, _, _, _, base)) = &self.cached {
            let paint = |target: &mut Canvas| {
                // The same projected footprint generates contact and cast
                // shadow; no detached corner ellipse or second light source.
                paint_board_shadow(target, geometry, self.materials.board, base.width() as f32);
                target.blit(base, bounds.x.round() as i32, bounds.y.round() as i32);
            };
            if replace {
                let (w, h) = (canvas.width(), canvas.height());
                if self
                    .frame_base
                    .as_ref()
                    .is_none_or(|(g, b)| *g != geometry || b.width() != w || b.height() != h)
                {
                    let old = self
                        .frame_base
                        .take()
                        .map(|(_, b)| b)
                        .filter(|b| b.width() == w && b.height() == h);
                    if let Some(mut background) = old.or_else(|| Canvas::new(w, h)) {
                        background.fill([0, 0, 0, 0]);
                        paint(&mut background);
                        self.frame_base = Some((geometry, background));
                    }
                }
                if let Some((_, background)) = &self.frame_base {
                    assert!(canvas.copy_pixels_from(background));
                } else {
                    paint(canvas);
                }
            } else {
                paint(canvas);
            }
        }
        let desired = (pitch * 0.94).round() as u32;
        if self.piece_size != desired || self.pieces.len() != 14 {
            self.piece_size = desired;
            self.pieces.clear();
            self.hidden_pieces = None;
            self.selected_piece = None;
            self.pressed_piece = None;
            self.layers = Some(PieceLayers::new(desired, self.dark_glaze, self.materials));
            for side in [false, true] {
                for piece in 1..=7 {
                    self.pieces.push(piece_sprite(
                        desired,
                        side,
                        piece,
                        self.dark_glaze,
                        self.materials.piece,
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
                    self.materials.piece,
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
                        // A readable target even for low vision: a dark
                        // jade rim and light center, not color alone.
                        canvas.ellipse(
                            p,
                            pitch * geometry.scale_at(p) * 0.16,
                            geometry.vertical_pitch() * 0.15,
                            [23, 81, 65, 255],
                        );
                        canvas.ellipse(
                            p,
                            pitch * geometry.scale_at(p) * 0.085,
                            geometry.vertical_pitch() * 0.08,
                            [252, 223, 158, 255],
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
                pitch * scale * 0.49,
                pitch * 0.16,
                [249, 220, 153, 255],
                (pitch * 0.038).max(1.8),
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
    }
    fn paint_moving<B>(
        &mut self,
        canvas: &mut Canvas,
        geometry: BoardGeometry,
        view: &BoardView<'_, B>,
        cells: &[i8],
        flip: Option<CoUpFlip>,
    ) {
        // Draw the receiving well independently of the stationary board.
        // For a capture, place a thin accent around the occupied disc
        // rather than painting a wooden well over its material face.
        if let Some((origin, position)) = view.drag {
            if let Some(dest) = geometry.square_at(position).filter(|sq| {
                view.legal
                    .iter()
                    .any(|mv| mv.from() == origin && mv.to() == *sq)
            }) {
                let p = geometry.point(dest);
                let q = geometry.pitch() * geometry.scale_at(p);
                if cells[dest.index()] == 0 {
                    canvas.oval_ring(
                        p,
                        q * 0.40,
                        q * 0.29,
                        (q * 0.034).max(1.),
                        [73, 43, 23, 180],
                    );
                    canvas.oval_ring(
                        [p[0] - q * 0.015, p[1] - q * 0.015],
                        q * 0.38,
                        q * 0.27,
                        (q * 0.018).max(0.6),
                        [255, 215, 151, 210],
                    );
                } else {
                    canvas.oval_ring(
                        [p[0], p[1] - q * 0.11],
                        q * 0.50,
                        q * 0.40,
                        (q * 0.025).max(1.),
                        [255, 215, 151, 210],
                    );
                }
            }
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
                    view.drag_lift.clamp(0., 1.) * self.materials.piece.motion().3,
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
        let lift = lift.clamp(0., 0.5);
        let press = response.map_or(0., |(r, _)| r.press.clamp(0., 1.));
        let center = [
            p[0],
            p[1] - unit * lift + unit * press * 0.035 - unit * PIECE_CENTER_LIFT_FACTOR,
        ];
        if lift <= 0.005 && press <= 0.005 && width_factor == 1. {
            if let Some(layers) = &self.layers {
                layers.draw_shadow(canvas, p, unit);
            } else {
                paint_contact(canvas, p, unit, [rx, ry], lift, press, self.materials.board);
            }
        } else {
            paint_contact(canvas, p, unit, [rx, ry], lift, press, self.materials.board);
        }
        if let Some(layers) = &self.layers {
            layers.draw_wall(canvas, center, unit, width_factor, cell > 0);
        } else {
            paint_ceramic_wall(
                canvas,
                center,
                unit,
                [rx, ry],
                cell > 0,
                self.dark_glaze,
                self.materials.piece,
            );
        }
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
                        self.materials.piece,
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

/// Rest geometry is rasterized once per pitch/glaze. Only lifted/pressed
/// contact shadows are recomputed per frame; no repeated wood/material work.
struct PieceLayers {
    unit: f32,
    shadow: Canvas,
    walls: [Canvas; 2],
}
impl PieceLayers {
    fn new(size: u32, dark: bool, pair: MaterialPair) -> Self {
        let unit = size as f32 / 0.94;
        let d = (unit * 1.75).ceil().max(4.) as u32;
        let center = [d as f32 / 2., d as f32 / 2.];
        let rx = unit * PIECE_RADIUS_FACTOR;
        let ry = unit * PIECE_RADIUS_FACTOR * 0.78;
        let mut shadow = Canvas::new(d, d).expect("bounded shadow");
        paint_contact(&mut shadow, center, unit, [rx, ry], 0., 0., pair.board);
        let walls = [false, true].map(|red| {
            let mut c = Canvas::new(d, d).expect("bounded ceramic wall");
            paint_ceramic_wall(&mut c, center, unit, [rx, ry], red, dark, pair.piece);
            c
        });
        Self {
            unit,
            shadow,
            walls,
        }
    }
    fn draw(canvas: &mut Canvas, pic: &Canvas, center: [f32; 2], ratio: f32, width_factor: f32) {
        let w = pic.width() as f32 * ratio * width_factor;
        let h = pic.height() as f32 * ratio;
        canvas.blit_scaled(
            pic,
            Rect {
                x: center[0] - w / 2.,
                y: center[1] - h / 2.,
                width: w,
                height: h,
            },
        );
    }
    fn draw_shadow(&self, canvas: &mut Canvas, p: [f32; 2], unit: f32) {
        Self::draw(canvas, &self.shadow, p, unit / self.unit, 1.);
    }
    fn draw_wall(
        &self,
        canvas: &mut Canvas,
        center: [f32; 2],
        unit: f32,
        width_factor: f32,
        red: bool,
    ) {
        Self::draw(
            canvas,
            &self.walls[usize::from(red)],
            center,
            unit / self.unit,
            width_factor,
        );
    }
}
fn paint_contact(
    canvas: &mut Canvas,
    p: [f32; 2],
    unit: f32,
    [rx, ry]: [f32; 2],
    lift: f32,
    press: f32,
    board: BoardMaterial,
) {
    let reflect = board.contact_reflection();
    let light = if board == BoardMaterial::Inlaid {
        [209, 232, 222]
    } else {
        [251, 211, 145]
    };
    let lifted_light = if board == BoardMaterial::Inlaid {
        [221, 235, 231]
    } else {
        [248, 218, 162]
    };
    let contact = (1. - lift / 0.32).clamp(0., 1.);
    let shadow_center = [
        p[0] + unit * (0.07 + lift * 0.57),
        p[1] + unit * (0.095 + lift * 0.31),
    ];
    for layer in (0..7).rev() {
        let spread = unit * (layer as f32 * (0.012 + lift * 0.033) + lift * 0.13);
        let alpha = (12. + contact * 9.) * (1. - layer as f32 / 9.);
        canvas.ellipse(
            shadow_center,
            rx * 0.97 + spread,
            ry * 0.91 + spread,
            [27, 14, 7, alpha as u8],
        );
    }
    if contact > 0. {
        canvas.ellipse(
            [p[0] + unit * 0.014, p[1] + unit * 0.037],
            rx * 0.91,
            ry * 0.69,
            [23, 11, 5, (105. * contact + 22. * press) as u8],
        );
        // Diffuse warm light bounced from the porcelain foot onto wood;
        // never a neon/expanding ripple or a fictional dent in hard wood.
        canvas.ellipse(
            [p[0] - unit * 0.065, p[1] - unit * 0.01],
            rx * 0.99,
            ry * 0.76,
            [
                light[0],
                light[1],
                light[2],
                ((22. * contact + 10. * press) * reflect) as u8,
            ],
        );
    }
    if lift > 0.005 {
        // Larger, softer reflected pool as the disc moves away from the
        // board. Color and opacity decay with distance; no self-emission.
        let reflection = (lift * 3.).min(1.);
        canvas.ellipse(
            [p[0] - unit * (0.09 + lift * 0.19), p[1] + unit * 0.02],
            rx * (1. + lift * 0.75),
            ry * (0.72 + lift * 0.35),
            [
                lifted_light[0],
                lifted_light[1],
                lifted_light[2],
                (12. * reflection * reflect) as u8,
            ],
        );
    }
}
fn paint_ceramic_wall(
    canvas: &mut Canvas,
    center: [f32; 2],
    unit: f32,
    [rx, ry]: [f32; 2],
    red: bool,
    dark_glaze: bool,
    material: PieceMaterial,
) {
    let depth = unit
        * match material {
            PieceMaterial::CarvedWood => 0.17,
            PieceMaterial::Bronze => 0.15,
            _ => 0.19,
        };
    let dark = !red && dark_glaze;
    let mut base = if dark {
        [18., 29., 49.]
    } else if red {
        [116., 115., 112.]
    } else {
        [75., 97., 121.]
    };
    let mut lip = if dark {
        [81., 102., 147.]
    } else if red {
        [250., 235., 208.]
    } else {
        [225., 241., 252.]
    };
    match material {
        PieceMaterial::CarvedWood => {
            base = [83., 43., 23.];
            lip = if red {
                [196., 133., 69.]
            } else {
                [170., 112., 56.]
            };
        }
        PieceMaterial::Jade => {
            base = [63., 101., 83.];
            lip = if red {
                [211., 229., 187.]
            } else {
                [181., 212., 198.]
            };
        }
        PieceMaterial::Bronze => {
            base = [79., 48., 29.];
            lip = [226., 169., 93.];
        }
        PieceMaterial::Porcelain => {}
    }
    // Lathed hard ceramic wall: curved foot, glazed shoulder, shaded
    // vertical thickness. No change to radius/hit geometry or bounce.
    for i in (0..11).rev() {
        let t = i as f32 / 10.;
        let round = if t < 0.22 {
            0.96 + t * 0.18
        } else {
            1. - (t - 0.22) * 0.065
        };
        let light = (1. - t).powf(0.75);
        let rgba = std::array::from_fn(|k| {
            if k == 3 {
                255
            } else {
                (base[k] + (lip[k] - base[k]) * light).clamp(0., 255.) as u8
            }
        });
        canvas.ellipse(
            [center[0], center[1] + depth * t],
            rx * round,
            ry * round,
            rgba,
        );
    }
    // Fine reflection along the left shoulder comes from the same lamp.
    canvas.ellipse(
        [center[0] - rx * 0.20, center[1] + depth * 0.45],
        rx * 0.74,
        ry * 0.72,
        [255, 232, 190, if dark { 48 } else { 34 }],
    );
}
fn rounded_surface_outline(geometry: BoardGeometry, fw: f32, fh: f32, cx: f32) -> Vec<[f32; 2]> {
    let p = geometry.pitch();
    let vertical = geometry.vertical_pitch() / p;
    let radius = (p * 0.26).max(2.);
    let inset = 2_f32;
    let mut outline = Vec::with_capacity(100);
    for (x, y, start) in [
        (fw - inset - radius, inset + radius, -90_f32),
        (fw - inset - radius, fh - inset - radius, 0.),
        (inset + radius, fh - inset - radius, 90.),
        (inset + radius, inset + radius, 180.),
    ] {
        for k in 0..=24 {
            let a = (start + 90. * k as f32 / 24.).to_radians();
            let (x, y) = (x + radius * a.cos(), y + radius * a.sin());
            outline.push([
                cx + (x - fw / 2.) * geometry.row_scale(y / p - BOARD_MARGIN),
                y * vertical,
            ]);
        }
    }
    outline
}
fn paint_board_shadow(
    c: &mut Canvas,
    geometry: BoardGeometry,
    material: BoardMaterial,
    width: f32,
) {
    let bounds = geometry.bounds();
    let p = geometry.pitch();
    let fw = (FLAT_BOARD_WIDTH * p).ceil();
    let fh = (FLAT_BOARD_HEIGHT * p).ceil();
    let outline = rounded_surface_outline(geometry, fw, fh, width / 2.);
    let center = [width / 2., fh * geometry.vertical_pitch() / p / 2.];
    let depth = p * material.depth();
    // One light from upper left, one contact footprint. Outer penumbra
    // spreads softly to bottom-right, inner shadow stays under the body.
    for layer in (0..12).rev() {
        let t = layer as f32 / 11.;
        let spread = p * (0.018 + 0.13 * t);
        let dx = p * 0.045 + depth * 0.16 + t * p * 0.045;
        let dy = depth + p * 0.035 + t * p * 0.035;
        let points = outline
            .iter()
            .map(|point| {
                let v = [point[0] - center[0], point[1] - center[1]];
                let length = v[0].hypot(v[1]).max(1.);
                [
                    bounds.x.round() + point[0] + dx + spread * v[0] / length,
                    bounds.y.round() + point[1] + dy + spread * v[1] / length,
                ]
            })
            .collect::<Vec<_>>();
        let alpha = (4. + (1. - t) * 6.) as u8;
        c.polygon(&points, [25, 15, 8, alpha]);
    }
}

fn near_outline_edge(outline: &[[f32; 2]], x: f32) -> Option<(f32, f32)> {
    let mut best: Option<(f32, f32)> = None;
    for i in 0..outline.len() {
        let a = outline[i];
        let b = outline[(i + 1) % outline.len()];
        let dx = b[0] - a[0];
        if dx.abs() < 0.0001 || x < a[0].min(b[0]) || x > a[0].max(b[0]) {
            continue;
        }
        let dy = b[1] - a[1];
        let y = a[1] + (x - a[0]) * dy / dx;
        let front = dx.abs() / dx.hypot(dy).max(0.001);
        if best.is_none_or(|v| y > v.0) {
            best = Some((y, front));
        }
    }
    best
}
/// Warp a real lacquer/wood material face into the board's trapezoid. The rim
/// and side wall use the same lamp; no unprojected bitmap grid is left on top.
fn make_projected_board(c: &mut Canvas, geometry: BoardGeometry, material: BoardMaterial) {
    let p = geometry.pitch();
    let vertical = geometry.vertical_pitch() / p;
    c.fill([0, 0, 0, 0]);
    let flat_w = (FLAT_BOARD_WIDTH * p).ceil() as u32;
    let flat_h = (FLAT_BOARD_HEIGHT * p).ceil() as u32;
    let mut flat = Canvas::new(flat_w, flat_h).expect("board face");
    make_base(&mut flat, p, material);
    let cx = c.width() as f32 / 2.;
    let fw = flat_w as f32;
    let fh = flat_h as f32;
    let depth = p * material.depth();
    // Use the same rounded contour for the top, thickness and shadow.
    // Project a real radius through perspective, not a sharp trapezoid
    // behind a rounded texture (which used to expose black corner spikes).
    let inset = 2_f32;
    let radius = (p * 0.26).max(2.);
    let project = |x: f32, y: f32| {
        [
            cx + (x - fw / 2.) * geometry.row_scale(y / p - BOARD_MARGIN),
            y * vertical,
        ]
    };
    let outline = rounded_surface_outline(geometry, fw, fh, cx);
    let bottom = (fh - inset) * vertical;
    let fl = project(inset + radius, fh - inset);
    let fr = project(fw - inset - radius, fh - inset);
    let bl = [fl[0], bottom];
    let br = [fr[0], bottom];
    let near = (br[0] - bl[0]) / 2.;
    if material == BoardMaterial::Inlaid {
        // The board is a low case on four short carved feet; the two near
        // feet are visible below the apron, far feet hidden by the tabletop.
        for sx in [-1., 1.] {
            let x = cx + sx * (near - p * 0.62);
            let y = bottom + depth * 0.82;
            c.polygon(
                &[
                    [x - p * 0.25, y],
                    [x + p * 0.25, y],
                    [x + p * 0.17, y + p * 0.21],
                    [x + p * 0.10, y + p * 0.23],
                    [x - p * 0.17, y + p * 0.23],
                    [x - p * 0.20, y + p * 0.12],
                ],
                [32, 20, 17, 255],
            );
            c.line(
                [x - p * 0.23, y + p * 0.015],
                [x - p * 0.17, y + p * 0.17],
                (p * 0.023).max(0.65),
                [145, 99, 54, 200],
            );
        }
    }
    // Raster the entire visible sidewall as one continuous solid. At a
    // screen x, the near intersection of the rounded surface is the top
    // of the extrusion. The curved edge normal controls light continuously.
    // No mesh of transparent longitudinal strips/arc quads and thus no
    // pixel cracks at the mitre when the board is magnified.
    let depth = depth.max(0.5);
    // Two horizontal subpixel samples plus an analytic vertical coverage.
    // The antialiased top is then composited over a subpixel overlap so
    // there is never a dark hairline between the top and the edge.
    for x in 0..c.width() {
        let edges = [0.25, 0.75].map(|o| near_outline_edge(&outline, x as f32 + o));
        if edges.iter().all(Option::is_none) {
            continue;
        }
        let y0 = edges
            .iter()
            .flatten()
            .map(|v| v.0)
            .fold(f32::INFINITY, f32::min)
            - 1.5;
        let y1 = edges.iter().flatten().map(|v| v.0).fold(0_f32, f32::max) + depth + 1.;
        for y in y0.floor().max(0.) as u32..(y1.ceil() as u32).min(c.height()) {
            let mut rgba = [0_f32; 4];
            for (sample, edge) in edges.iter().enumerate() {
                let Some((edge_y, front)) = edge else {
                    continue;
                };
                let py = y as f32 + 0.5;
                let top = edge_y - 1.0;
                let base = edge_y + depth;
                let alpha = (py - top + 0.5).clamp(0., 1.) * (base - py + 0.5).clamp(0., 1.);
                if alpha <= 0. {
                    continue;
                }
                let t = ((py - edge_y) / depth).clamp(0., 1.);
                let u = (x as f32 + 0.25 + sample as f32 * 0.5 - cx) / p;
                let side = 0.76 + 0.10 * (-u.signum()) * (1. - front);
                let shade = side + (1. - side) * front;
                // Rounded shoulder and foot catch broad, soft highlights.
                let shoulder = 0.13 * (-((t - 0.08) / 0.13).powi(2)).exp();
                let bottom_round = 0.16 * ((t - 0.78) / 0.22).clamp(0., 1.).powf(1.4);
                let material_color: [f32; 3] = match material {
                    BoardMaterial::Wood => [139., 83., 42.],
                    BoardMaterial::Inlaid => [74., 41., 25.],
                    BoardMaterial::Lacquer => [112., 42., 25.],
                    BoardMaterial::Paper => [194., 179., 152.],
                };
                let grain = if matches!(material, BoardMaterial::Wood | BoardMaterial::Inlaid) {
                    let fibre = (t * 49. + (u * 0.7).sin() * 0.54 + (u * 1.8).sin() * 0.12).sin();
                    let irregular = (t * 73. + u * 0.33 + (u * 1.1).cos() * 0.24).sin();
                    2.8 * fibre + 1.5 * irregular
                } else {
                    0.
                };
                let exposure = (1.04 - 0.13 * t + shoulder - bottom_round) * shade;
                for k in 0..3 {
                    rgba[k] +=
                        ((material_color[k] * exposure + grain).clamp(0., 255.)) * alpha / 2.;
                }
                rgba[3] += 255. * alpha / 2.;
            }
            c.premultiplied_pixel(x, y, rgba.map(|v| v.round().clamp(0., 255.) as u8));
        }
    }
    for (t, color, width) in [
        (0.10, [207, 151, 79, 235], 0.030),
        (0.23, [85, 33, 17, 255], 0.022),
        (0.42, [156, 77, 39, 235], 0.025),
        (0.68, [126, 60, 29, 235], 0.020),
        (0.89, [39, 16, 8, 255], 0.033),
    ] {
        if matches!(material, BoardMaterial::Paper | BoardMaterial::Wood) {
            continue;
        }
        c.line(
            [bl[0] + p * 0.12, bottom + depth * t],
            [br[0] - p * 0.12, bottom + depth * t],
            p * width,
            color,
        );
    }
    if material == BoardMaterial::Inlaid {
        c.line(
            [bl[0] + p * 0.22, bottom + depth * 0.27],
            [br[0] - p * 0.22, bottom + depth * 0.27],
            (p * 0.045).max(1.),
            [185, 213, 201, 255],
        );
        c.line(
            [bl[0] + p * 0.22, bottom + depth * 0.32],
            [br[0] - p * 0.22, bottom + depth * 0.32],
            (p * 0.012).max(0.7),
            [235, 238, 218, 200],
        );
        // An original sparse inlay vine on the apron, outside play.
        let py = bottom + depth * 0.61;
        for k in -4..=4 {
            let x = cx + k as f32 * p * 0.47;
            let dy = if k % 2 == 0 { -1. } else { 1. } * p * 0.038;
            c.polygon(
                &[
                    [x - p * 0.15, py],
                    [x, py + dy - p * 0.033],
                    [x + p * 0.15, py],
                    [x, py + dy + p * 0.033],
                ],
                [173, 207, 182, 240],
            );
        }
    }
    for y in 0..((fh * vertical).ceil() as u32).min(c.height()) {
        let sy = (y as f32 / vertical).min(flat_h as f32 - 1.);
        let row = sy / p - BOARD_MARGIN;
        let scale = geometry.row_scale(row);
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
            let qx = (sx - fw / 2.).abs() - (fw / 2. - inset - radius);
            let qy = (sy - fh / 2.).abs() - (fh / 2. - inset - radius);
            let distance = qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.) - radius;
            let coverage = (0.5 - distance).clamp(0., 1.);
            if coverage == 0. {
                continue;
            }
            let color = std::array::from_fn(|k| {
                let top = rgba[a + k] as f32 * (1. - fx) + rgba[b + k] as f32 * fx;
                let bottom = rgba[d + k] as f32 * (1. - fx) + rgba[e + k] as f32 * fx;
                ((top * (1. - fy) + bottom * fy) * coverage).round() as u8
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

fn make_base(c: &mut Canvas, p: f32, material: BoardMaterial) {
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
        if material == BoardMaterial::Paper {
            MaterialFace {
                kind: MaterialKind::Paper,
                part: MaterialPart::Card,
                dark: false,
                accent: [134, 47, 29],
                radius: p * 0.08,
                on: 0.,
                press: 0.,
                glow: 0.,
                touch: None,
                seed: 23,
            }
        } else {
            MaterialFace::lacquer(MaterialPart::Card, true, p * 0.25, false)
        },
    );
    match material {
        BoardMaterial::Wood => c.wood_tone(outer, p * 0.21, [132., 77., 37.]),
        BoardMaterial::Inlaid => c.wood_tone(outer, p * 0.21, [83., 39., 23.]),
        _ => {}
    }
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
    match material {
        BoardMaterial::Wood => c.wood(inner, p * 0.15, true),
        BoardMaterial::Lacquer => c.material_face(
            inner,
            MaterialFace::lacquer(MaterialPart::Well, true, p * 0.12, false),
        ),
        // Deep reddish-brown polished hardwood beneath the inlays, not a
        // uniform black lacquer panel. Keep shell and pale discs legible.
        BoardMaterial::Inlaid => c.wood_tone(inner, p * 0.12, [116., 62., 35.]),
        BoardMaterial::Paper => c.material_face(
            inner,
            MaterialFace {
                kind: MaterialKind::Paper,
                part: MaterialPart::Well,
                dark: false,
                accent: [134, 47, 29],
                radius: p * 0.05,
                on: 0.,
                press: 0.,
                glow: 0.,
                touch: None,
                seed: 25,
            },
        ),
    }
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
    let x = p * BOARD_MARGIN;
    let y = p * BOARD_MARGIN;
    if material == BoardMaterial::Inlaid {
        // Like a carved Vietnamese hardwood board, the river continues
        // the natural grain. Two fine flush shell fillets mark its edges;
        // neither a luminous strip nor a new playing intersection.
        for row in [4.11, 4.87] {
            c.nacre_patch(Rect {
                x: x + p * 0.19,
                y: y + p * row,
                width: p * 7.62,
                height: (p * 0.026).max(1.),
            });
        }
        // One original mountain-and-water vignette between the two
        // inscriptions. Separate small shell shards lie flush in hardwood.
        // Leave the glyph grounds clear; no bridge or fake intersections.
        let scene_y = y + p * 4.5;
        let scene_x = x + p * 4.0;
        let mountain = [
            [scene_x - p * 0.85, scene_y + p * 0.20],
            [scene_x - p * 0.58, scene_y - p * 0.06],
            [scene_x - p * 0.36, scene_y + p * 0.05],
            [scene_x - p * 0.10, scene_y - p * 0.25],
            [scene_x + p * 0.18, scene_y + p * 0.04],
            [scene_x + p * 0.38, scene_y - p * 0.12],
            [scene_x + p * 0.80, scene_y + p * 0.20],
        ];
        c.polygon(&mountain, [183, 207, 185, 230]);
        for edge in mountain.windows(2) {
            c.line(
                edge[0],
                edge[1],
                (p * 0.018).max(0.65),
                [235, 238, 212, 210],
            );
        }
        c.line(
            [scene_x - p * 0.68, scene_y + p * 0.25],
            [scene_x + p * 0.67, scene_y + p * 0.25],
            (p * 0.012).max(0.6),
            [182, 211, 194, 205],
        );
        // Fine shell hairlines follow the outer frame, outside all 90
        // playing intersections. The grooves remain visible in the light.
        let a = [p * 0.38, p * 0.23];
        let b = [w - p * 0.38, p * 0.23];
        let cc = [w - p * 0.38, h - p * 0.23];
        let d = [p * 0.38, h - p * 0.23];
        for (from, to) in [(a, b), (b, cc), (cc, d), (d, a)] {
            c.line(from, to, (p * 0.014).max(0.65), [176, 204, 190, 180]);
        }
        // Four small shell-cut corner flowers live on the frame, not on
        // playing intersections; original geometry, inspired by inlay craft.
        for center in [
            [p * 0.36, p * 0.37],
            [w - p * 0.36, p * 0.37],
            [p * 0.36, h - p * 0.37],
            [w - p * 0.36, h - p * 0.37],
        ] {
            for k in 0..4 {
                let ang = k as f32 * std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_4;
                let radial = [ang.cos(), ang.sin()];
                let tangent = [-radial[1], radial[0]];
                let pt = |a: f32, b: f32| {
                    [
                        center[0] + (radial[0] * a + tangent[0] * b) * p,
                        center[1] + (radial[1] * a + tangent[1] * b) * p,
                    ]
                };
                c.polygon(
                    &[
                        pt(0.025, 0.),
                        pt(0.13, -0.050),
                        pt(0.19, 0.),
                        pt(0.13, 0.050),
                    ],
                    [200, 220, 205, 245],
                );
            }
            c.ellipse(center, p * 0.035, p * 0.035, [236, 194, 113, 255]);
        }
    }
    let line = match material {
        BoardMaterial::Wood => [92, 53, 27, 255],
        BoardMaterial::Lacquer => [225, 186, 108, 255],
        BoardMaterial::Paper => [119, 42, 28, 255],
        BoardMaterial::Inlaid => [207, 225, 214, 255],
    };
    let thick = (p * 0.023).max(1.);
    let groove = |canvas: &mut Canvas, a: [f32; 2], b: [f32; 2]| {
        if material == BoardMaterial::Paper {
            canvas.line(a, b, thick, line);
            return;
        }
        // Light catches the upper-left lip of a shallow engraved groove.
        let offset = (p * 0.018).max(0.65);
        canvas.line(
            [a[0] - offset, a[1] - offset],
            [b[0] - offset, b[1] - offset],
            thick,
            if material == BoardMaterial::Inlaid {
                [239, 245, 229, 205]
            } else {
                [248, 207, 137, 180]
            },
        );
        canvas.line(
            [a[0] + offset * 0.5, a[1] + offset * 0.5],
            [b[0] + offset * 0.5, b[1] + offset * 0.5],
            thick * 1.15,
            if material == BoardMaterial::Inlaid {
                [43, 66, 61, 180]
            } else {
                [111, 65, 33, 180]
            },
        );
        canvas.line(a, b, thick, line);
    };
    for row in 0..10 {
        let py = y + row as f32 * p;
        groove(c, [x, py], [x + 8. * p, py]);
    }
    for col in 0..9 {
        let px = x + col as f32 * p;
        if col == 0 || col == 8 {
            groove(c, [px, y], [px, y + 9. * p]);
        } else {
            groove(c, [px, y], [px, y + 4. * p]);
            groove(c, [px, y + 5. * p], [px, y + 9. * p]);
        }
    }
    for base in [0., 7.] {
        let a = y + base * p;
        groove(c, [x + 3. * p, a], [x + 5. * p, a + 2. * p]);
        groove(c, [x + 5. * p, a], [x + 3. * p, a + 2. * p]);
    }
    // Traditional artillery and pawn placement guides, cut into the same
    // wood as the grid. The marks do not change canonical intersections or
    // represent legal targets. Omit the outside bracket on edge files.
    for (row, cols) in [
        (2, &[1, 7][..]),
        (7, &[1, 7][..]),
        (3, &[0, 2, 4, 6, 8][..]),
        (6, &[0, 2, 4, 6, 8][..]),
    ] {
        for &col in cols {
            let center = [x + col as f32 * p, y + row as f32 * p];
            for sx in [-1., 1.] {
                if (col == 0 && sx < 0.) || (col == 8 && sx > 0.) {
                    continue;
                }
                for sy in [-1., 1.] {
                    let corner = [center[0] + sx * p * 0.115, center[1] + sy * p * 0.115];
                    groove(c, corner, [corner[0] + sx * p * 0.14, corner[1]]);
                    groove(c, corner, [corner[0], corner[1] + sy * p * 0.14]);
                }
            }
        }
    }
    let han = han_font();
    for (col, ch) in [(1.65, '楚'), (2.35, '河'), (5.65, '漢'), (6.35, '界')] {
        c.glyph(
            han,
            ch,
            [x + col * p, y + 4.5 * p],
            p * 0.64,
            if material == BoardMaterial::Inlaid {
                [237, 232, 204, 255]
            } else {
                line
            },
        );
    }
}
// Move the ornamental lines towards the shoulder so the carved face can
// carry a larger character, while preserving a real gap to the inner ring.
const PIECE_INNER_RING: f32 = 0.865;

fn piece_inner_ring_width(r: f32) -> f32 {
    (r * 0.022).max(0.5)
}

// Canvas::glyph rounds the bitmap origin to whole pixels. Measure the
// furthest painted pixel corner of all three engraving passes, not just
// the nominal em or glyph bounding box. The sprite center shares the pixel
// parity of size / 2 because its extra padding is integral.
fn piece_ink_extent(m: &fontdue::Metrics, px: &[u8], size: f32, relief: f32) -> f32 {
    let center = size / 2.;
    let origins = [0., relief, -relief * 0.5].map(|offset| {
        [
            (center + offset - m.width as f32 / 2.).round() - center,
            (center + offset - m.height as f32 / 2.).round() - center,
        ]
    });
    let mut extent_squared = 0_f32;
    for (y, row) in px.chunks(m.width.max(1)).enumerate() {
        let Some(first) = row.iter().position(|&a| a != 0) else {
            continue;
        };
        let last = row.iter().rposition(|&a| a != 0).unwrap_or(first);
        // For a given row the farthest x of any painted pixel is at
        // one of the two ink extremes. One square root for the mask.
        for origin in origins {
            let dx = (origin[0] + first as f32 + 0.5)
                .abs()
                .max((origin[0] + last as f32 + 0.5).abs())
                + 0.5;
            let dy = (origin[1] + y as f32 + 0.5).abs() + 0.5;
            extent_squared = extent_squared.max(dx * dx + dy * dy);
        }
    }
    extent_squared.sqrt()
}

fn piece_ink_limit(r: f32) -> f32 {
    (r * PIECE_INNER_RING - piece_inner_ring_width(r) / 2. - (r * 0.025).max(0.7)).max(0.)
}

fn fitted_piece_glyph(glyph: char, size: f32, r: f32, relief: f32) -> (fontdue::Metrics, Vec<u8>) {
    let allowed = piece_ink_limit(r);
    let mut em = size * 0.78;
    // Hinting and rounded origins can shift individual pixels, so
    // recheck until the actual painted shape fits. Return that mask for
    // all three engraving passes rather than rasterizing it again.
    loop {
        let (m, px) = han_font().rasterize(glyph, em);
        let extent = piece_ink_extent(&m, &px, size, relief);
        if extent <= allowed || em <= 0.5 {
            return (m, px);
        }
        em *= (allowed / extent).clamp(0.5, 0.97);
    }
}
fn piece_sprite(
    size: u32,
    red: bool,
    piece: u8,
    dark_glaze: bool,
    material: PieceMaterial,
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
            kind: if material == PieceMaterial::CarvedWood || material == PieceMaterial::Bronze {
                MaterialKind::Lacquer
            } else {
                MaterialKind::Porcelain
            },
            part: MaterialPart::Key,
            dark: material == PieceMaterial::Bronze
                || (material == PieceMaterial::Porcelain && !red && dark_glaze),
            accent: if response.on > 0. {
                material.selection()
            } else if red {
                [166, 32, 22]
            } else {
                [45, 58, 80]
            },
            radius: r,
            on: response.on,
            press: response.press,
            glow: if material == PieceMaterial::CarvedWood {
                response.press * 0.6
            } else {
                0.
            }, // no self-emission
            touch: Some((
                response.touch[0] * rect.width,
                response.touch[1] * rect.height,
            )),
            seed: u32::from(piece),
        },
    );
    match material {
        PieceMaterial::CarvedWood => {
            let inner = Rect {
                x: center[0] - r * 0.87,
                y: center[1] - r * 0.87,
                width: r * 1.74,
                height: r * 1.74,
            };
            c.wood(inner, r * 0.87, red);
            if response.on > 0. {
                // A polished/inlaid edge catches the lamp; the grain remains.
                c.oval_ring(
                    center,
                    r * 0.885,
                    r * 0.885,
                    (r * 0.035).max(0.6),
                    [242, 209, 141, (response.on * 240.) as u8],
                );
            }
        }
        PieceMaterial::Jade | PieceMaterial::Bronze => {
            c.mineral_wash(rect, material, red, response)
        }
        PieceMaterial::Porcelain => {}
    }
    // The single lamp's small reflection on the glazed upper-left
    // shoulder. Hover brightens the existing reflection without pressing;
    // a finger at the surface slightly occludes it. The color is below glaze.
    let gloss = ((0.75 + response.hover * 0.25) * (1. - response.press * 0.55)).clamp(0., 1.);
    c.ellipse(
        [center[0] - r * 0.36, center[1] - r * 0.48],
        r * 0.23,
        r * 0.085,
        [255, 250, 229, (90. * gloss) as u8],
    );
    c.ellipse(
        [center[0] - r * 0.36, center[1] - r * 0.48],
        r * 0.15,
        r * 0.042,
        [255, 255, 244, (125. * gloss) as u8],
    );
    // Fired colored rim and fine gold inlay; the Cino glaze and contact
    // light remain intact inside the rings. Two offset bands give the rim
    // an actual relief rather than a flat tinted face.
    let mut outline = if response.on > 0. {
        let a = material.selection();
        [a[0], a[1], a[2], 255]
    } else if red {
        [127, 32, 21, 255]
    } else if dark_glaze {
        [91, 133, 171, 255]
    } else {
        [36, 55, 82, 255]
    };
    if response.hover > 0. {
        for (k, value) in outline.iter_mut().take(3).enumerate() {
            let reflected = [235., 217., 183.][k];
            *value = (*value as f32 + (reflected - *value as f32) * response.hover * 0.24) as u8;
        }
    }
    c.oval_ring(center, r * 0.95, r * 0.95, (r * 0.10).max(1.), outline);
    c.oval_ring(
        [center[0] - r * 0.012, center[1] - r * 0.018],
        r * 0.92,
        r * 0.92,
        (r * 0.028).max(0.7),
        [248, 223, 179, 220],
    );
    c.oval_ring(
        center,
        r * PIECE_INNER_RING,
        r * PIECE_INNER_RING,
        piece_inner_ring_width(r),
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
    let relief = (size as f32 * 0.018).max(0.6);
    let (metrics, ink) = fitted_piece_glyph(glyph, size as f32, r, relief);
    c.glyph_mask(
        &metrics,
        &ink,
        [center[0] + relief, center[1] + relief],
        if dark_surface {
            [3, 13, 23, 220]
        } else {
            [91, 57, 35, 120]
        },
    );
    c.glyph_mask(
        &metrics,
        &ink,
        [center[0] - relief * 0.5, center[1] - relief * 0.5],
        if dark_surface {
            [198, 224, 244, 180]
        } else {
            [255, 249, 220, 230]
        },
    );
    c.glyph_mask(
        &metrics,
        &ink,
        center,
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

#[cfg(test)]
mod solid_edge_tests {
    use super::*;
    #[test]
    fn trimmed_stationary_layer_preserves_alpha_and_origin() {
        let mut layer = Canvas::new(91, 63).unwrap();
        layer.ellipse([31., 37.], 14., 10., [130, 75, 25, 79]);
        layer.ellipse([44., 20.], 8., 12., [240, 215, 170, 255]);
        let mut full = Canvas::new(91, 63).unwrap();
        full.fill([27, 18, 11, 255]);
        full.blit(&layer, 0, 0);
        let (trimmed, offset) = layer.trim_transparent();
        assert!(trimmed.width() < 91 && trimmed.height() < 63);
        let mut cropped = Canvas::new(91, 63).unwrap();
        cropped.fill([27, 18, 11, 255]);
        cropped.blit(&trimmed, offset[0], offset[1]);
        assert!(cropped.rgba() == full.rgba());
    }

    #[test]
    fn material_frame_is_exact_empty_legacy_projection() {
        let board = Board::try_from(vec![0; 90]).unwrap();
        let view = BoardView {
            board: &board,
            legal: &[],
            selected: None,
            focus: None,
            last_move: None,
            drag: None,
            animation: None,
            drag_lift: 0.,
            checked: None,
            selected_response: MaterialResponse::default(),
            pressed_response: None,
        };
        for material in BoardMaterial::ALL {
            for (w, h, touch) in [(374, 396, true), (638, 677, false), (1292, 1370, false)] {
                let scale = (w as f32 / 760.).clamp(0.5, 1.5);
                let margin = 10. * scale;
                let tray_h = 60. * scale;
                let geo = BoardGeometry::fit_for_touch(
                    Rect {
                        x: margin,
                        y: margin,
                        width: w as f32 - 2. * margin,
                        height: h as f32 - tray_h - 3. * margin,
                    },
                    Orientation::RedBelow,
                    touch,
                )
                .unwrap();
                let mut painter = BoardPainter::default();
                painter.set_materials(MaterialPair {
                    board: material,
                    piece: PieceMaterial::Porcelain,
                });
                let mut old = Canvas::new(w, h).unwrap();
                let mut static_only = Canvas::new(w, h).unwrap();
                painter.paint_frame(&mut old, geo, &view);
                assert!(painter.paint_material_frame(&mut static_only, geo));
                assert!(old.rgba() == static_only.rgba(), "{material:?} {w}x{h}");
            }
        }
    }
    #[test]
    fn engraved_glyphs_leave_clearance_inside_rim() {
        // Both pixel parities, compact mobile boards and high-DPI desktop.
        for size in [
            17., 24., 31., 32., 47., 48., 59., 60., 80., 127., 128., 180.,
        ] {
            let radius = size * 0.46;
            let relief = (size * 0.018_f32).max(0.6);
            for cell in (-7_i8..=-1).chain(1..=7) {
                let glyph = piece_glyph(cell).unwrap();
                let (m, ink) = fitted_piece_glyph(glyph, size, radius, relief);
                let extent = piece_ink_extent(&m, &ink, size, relief);
                assert!(
                    extent > 0. && extent <= piece_ink_limit(radius),
                    "glyph {glyph} size {size}, extent {extent}"
                );
                if size >= 32. {
                    assert!(
                        m.width.min(m.height) as f32 >= size * 0.45,
                        "glyph {glyph} size {size}: face too small"
                    );
                }
            }
        }
    }
    #[test]
    fn rounded_sidewall_has_no_internal_alpha_cracks() {
        for touch in [false, true] {
            let geometry = BoardGeometry::fit_for_touch(
                Rect {
                    x: 0.,
                    y: 0.,
                    width: 920.,
                    height: 740.,
                },
                Orientation::RedBelow,
                touch,
            )
            .unwrap();
            let bounds = geometry.bounds();
            let mut c =
                Canvas::new(bounds.width.ceil() as u32, bounds.height.ceil() as u32).unwrap();
            let p = geometry.pitch();
            let fw = (FLAT_BOARD_WIDTH * p).ceil();
            let fh = (FLAT_BOARD_HEIGHT * p).ceil();
            let v = geometry.vertical_pitch() / p;
            let cx = c.width() as f32 / 2.;
            let radius = (p * 0.26).max(2.);
            let mut outline = Vec::new();
            for (x, y, start) in [
                (fw - 2. - radius, 2. + radius, -90_f32),
                (fw - 2. - radius, fh - 2. - radius, 0.),
                (2. + radius, fh - 2. - radius, 90.),
                (2. + radius, 2. + radius, 180.),
            ] {
                for k in 0..=24 {
                    let a = (start + 90. * k as f32 / 24.).to_radians();
                    let (x, y) = (x + radius * a.cos(), y + radius * a.sin());
                    outline.push([
                        cx + (x - fw / 2.) * geometry.row_scale(y / p - BOARD_MARGIN),
                        y * v,
                    ]);
                }
            }
            let bottom = (fh - 2.) * v;
            for material in BoardMaterial::ALL {
                c.fill([0, 0, 0, 0]);
                make_projected_board(&mut c, geometry, material);
                let d = p * material.depth();
                let w = c.width() as usize;
                let mut curved_cols = 0;
                for x in 0..w {
                    let Some((a, _)) = near_outline_edge(&outline, x as f32 + 0.25) else {
                        continue;
                    };
                    let Some((b, _)) = near_outline_edge(&outline, x as f32 + 0.75) else {
                        continue;
                    };
                    let y0 = (a.max(b) + 1.).ceil() as usize;
                    let y1 = (a.min(b) + d - 1.).floor() as usize;
                    if y0 > y1 {
                        continue;
                    }
                    if a.min(b) < bottom - 0.8 {
                        curved_cols += 1;
                    }
                    for y in y0..=y1 {
                        assert_eq!(
                            c.rgba()[(y * w + x) * 4 + 3],
                            255,
                            "sidewall gap at {x},{y}, {material:?}, touch={touch}"
                        );
                    }
                }
                if d > 3. {
                    assert!(
                        curved_cols > 5,
                        "the curved corner shoulder must actually be sampled"
                    );
                }
            }
        }
    }
}
