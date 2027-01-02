//! Golden projection of the original raster BoardGeometry/Painter.
//! Presentation only: do not alter rules, input or authorized point mapping.
//! The original is a custom oblique drawing, not a pinhole perspective.
pub const FACE_RATIO: f32 = 0.78;
pub const FACE_LIFT: f32 = 0.112;
pub const BODY_RADIUS: f32 = 0.44;
pub const FACE_RADIUS: f32 = 0.416;
pub const FACE_PLANE_Y: f32 = 0.121;
pub const BODY_HALF_HEIGHT: f32 = 0.12;
// Continuous porcelain top joint uses the exact same local radius and
// world X/Z scale as the face; the rest of the wall retains familiar size.
pub const CERAMIC_NOMINAL_FACE_RADIUS: f32 = 0.432;
pub fn ceramic_wall_radius(t: f32) -> f32 {
    let source = if t < 0.22 {
        0.96 + t * 0.18
    } else {
        1. - (t - 0.22) * 0.065
    };
    let nominal = BODY_RADIUS * source * FACE_RADIUS / CERAMIC_NOMINAL_FACE_RADIUS;
    // The first 5% gently merges with the exact face radius at t=0.
    nominal
        + (FACE_RADIUS - BODY_RADIUS * 0.96 * FACE_RADIUS / CERAMIC_NOMINAL_FACE_RADIUS)
            * (1. - (t / 0.05).clamp(0., 1.))
}

/// Source paint_ceramic_wall: thickness in row-scaled intersection units.
pub fn wall_depth(piece: usize) -> f32 {
    [0.19, 0.17, 0.19, 0.15][piece]
}

/// Screen-space size of the original sprite face. The sprite is rounded to
/// an integer pixel size before rasterizing its .46 radius.
pub fn raster_face_radius(pitch: f32) -> f32 {
    (0.94 * pitch).round() * 0.46 / pitch
}

/// Scale axes of a real mesh to reproduce the source's independent screen
/// ellipse and side height under a fixed orthographic camera. The visible
/// foot is offset from the mathematical junction, as in the original.
pub fn board_piece(pitch: f32, vertical: f32, unit: f32, piece: usize) -> PiecePose {
    let height_projection = (1. - vertical * vertical).sqrt();
    let sy = wall_depth(piece) * unit / (2. * BODY_HALF_HEIGHT * height_projection);
    let z = unit * FACE_RATIO / vertical;
    let y = BODY_HALF_HEIGHT * sy + 0.002;
    let dz = ((y + FACE_PLANE_Y * sy) * height_projection - FACE_LIFT * unit) / vertical;
    PiecePose {
        sx: unit,
        sy,
        sz: z,
        y,
        dz,
        face_scale: raster_face_radius(pitch) / FACE_RADIUS,
    }
}
pub struct PiecePose {
    pub sx: f32,
    pub sy: f32,
    pub sz: f32,
    pub y: f32,
    pub dz: f32,
    pub face_scale: f32,
}
#[derive(Clone, Copy)]
pub struct TrayRect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub scale: f32,
}
pub fn tray_rect(w: f32, h: f32, side: usize) -> TrayRect {
    let s = (w / 760.).clamp(0.5, 1.5);
    let margin = 10. * s;
    let tray_h = 60. * s;
    TrayRect {
        x: margin + side as f32 * (w - margin) / 2.,
        y: h - tray_h - margin,
        w: (w - 3. * margin) / 2.,
        h: tray_h,
        scale: s,
    }
}
impl TrayRect {
    pub fn center(self) -> [f32; 2] {
        [self.x + self.w / 2., self.y + self.h / 2.]
    }
    pub fn capture_slot(self, count: usize, index: usize) -> Option<([f32; 2], f32)> {
        if index >= count {
            return None;
        }
        let columns = count.div_ceil(2).clamp(4, 8);
        let rows = count.div_ceil(columns).max(1);
        let slot = ((self.w - 10. * self.scale - 4.) / columns as f32)
            .min((self.h - 15. * self.scale) / rows as f32)
            .min(30.);
        if slot < 4. {
            return None;
        }
        Some((
            [
                self.x + 5. * self.scale + 2. + (index % columns) as f32 * slot + slot / 2.,
                self.y + 6. * self.scale + (index / columns) as f32 * slot + slot / 2.,
            ],
            slot,
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn golden_face_centers_axes_and_wall_all_rows() {
        for (w, h, touch) in [
            (374_f32, 396_f32, true),
            (638., 677., false),
            (320., 450., true),
            (1000., 750., false),
        ] {
            let vertical: f32 = if touch { 0.91 } else { 0.79 };
            let s = (w / 760.).clamp(0.5, 1.5);
            let pitch =
                ((w - 20. * s) / 10.4).min((h - 90. * s) / if touch { 10.55 } else { 9.35 });
            let hp = (1. - vertical * vertical).sqrt();
            for r in 0..10 {
                let unit = if touch {
                    0.91 + (r as f32 + 0.67) * 0.009
                } else {
                    0.76 + (r as f32 + 0.67) * 0.025
                };
                for kind in 0..4 {
                    let p = board_piece(pitch, vertical, unit, kind);
                    let center = (p.dz * vertical - (p.y + FACE_PLANE_Y * p.sy) * hp) * pitch;
                    assert!((center + pitch * unit * FACE_LIFT).abs() < 0.001);
                    let rx = FACE_RADIUS * p.face_scale * p.sx * pitch;
                    let ry = FACE_RADIUS * p.face_scale * p.sz * vertical * pitch;
                    assert!((rx - 0.46 * (0.94 * pitch).round() * unit).abs() < 0.001);
                    assert!((ry - rx * FACE_RATIO).abs() < 0.001);
                    let depth = 2. * BODY_HALF_HEIGHT * p.sy * hp * pitch;
                    assert!((depth - unit * wall_depth(kind) * pitch).abs() < 0.001);
                    assert!(p.y - BODY_HALF_HEIGHT * p.sy >= 0.0019);
                }
            }
        }
    }
    #[test]
    fn porcelain_top_wall_and_face_share_exact_radius() {
        assert!((ceramic_wall_radius(0.) - FACE_RADIUS).abs() < 0.000001);
        for pitch in [20., 36., 78., 122.] {
            let scale = raster_face_radius(pitch) / FACE_RADIUS;
            assert!((ceramic_wall_radius(0.) * scale - raster_face_radius(pitch)).abs() < 0.000001);
            assert!(ceramic_wall_radius(1.) * scale < raster_face_radius(pitch));
        }
    }
    #[test]
    fn golden_capture_slots_stay_in_original_drawer() {
        for (w, h) in [(374., 396.), (638., 677.), (320., 450.), (1000., 750.)] {
            for side in 0..2 {
                let r = tray_rect(w, h, side);
                for count in 1..=16 {
                    for i in 0..count {
                        let (p, slot) = r.capture_slot(count, i).unwrap();
                        assert!(p[0] - slot / 2. >= r.x && p[0] + slot / 2. <= r.x + r.w);
                        assert!(p[1] - slot / 2. >= r.y && p[1] + slot / 2. <= r.y + r.h);
                    }
                    assert!(r.capture_slot(count, count).is_none());
                }
            }
        }
    }
}
