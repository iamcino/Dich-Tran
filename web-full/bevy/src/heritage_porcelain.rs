//! The original ceramic look, specialized to a rested circular key under a
//! fixed upper-left studio window. Source: owner Cino's Cino-UI@cc66ceff,
//! src/draw/material.rs, porcelain Key branch and mirror(); and this repo's
//! crates/render/src/lib.rs, paint_ceramic_wall and piece_sprite. This is an
//! artist-authored, view-dependent shading texture (display RGB), NOT a PBR
//! albedo. Use it on real depth-tested meshes with unlit shading so the
//! original body/glaze isn't illuminated a second time. Raised glyph edges
//! retain the actual studio material response supplied by the mesh renderer.
use super::materials as mat;
pub const SIDE: usize = 192;
const R: f32 = 50.;
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t.clamp(0., 1.))
}
fn sm(a: f32, b: f32, x: f32) -> f32 {
    mat::smooth((x - a) / (b - a))
}
fn byte(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| (v.clamp(0., 1.) * 255.).round() as u8)
}
/// Inverse of this renderer's pinned Bevy 0.20.1 SomewhatBoringDisplayTransform.
/// The original artist pixels are display-referred. Storing them directly in
/// unlit HDR materials dimmed white 254 to 205 in real Chrome. Encode each
/// source pixel into bounded HDR input (stored compactly as scaled sRGB), so
/// the final display transform restores the intended color without altering
/// camera exposure or any other material. No light is emitted into the scene.
pub const HDR_SCALE: f32 = 6.0;
fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(v: f32) -> f32 {
    if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1. / 2.4) - 0.055
    }
}
fn curve(v: f32) -> f32 {
    1. - (-v).exp()
}
fn display_transform(c: [f32; 3]) -> [f32; 3] {
    let y = c[0] * 0.2126 + c[1] * 0.7152 + c[2] * 0.0722;
    let cb = c[0] * -0.1146 + c[1] * -0.3854 + c[2] * 0.5;
    let cr = c[0] * 0.5 + c[1] * -0.4542 + c[2] * -0.0458;
    let bt = curve(cb.hypot(cr) * 2.4);
    let desat = ((bt - 0.7) * 0.8).max(0.).powi(2);
    let c1 = mix(c, [y; 3], desat).map(curve);
    let lm = curve(y) / y.max(0.00001);
    mix(c.map(|v| v * lm), c1, bt * bt).map(|v| v * 0.97)
}
fn encode(display: [u8; 3]) -> [u8; 3] {
    let target = display.map(|v| linear(v as f32 / 255.).min(0.965));
    let mut input = target.map(|v| -(1. - v / 0.97).max(0.0001).ln());
    for _ in 0..10 {
        let measured = display_transform(input);
        for k in 0..3 {
            input[k] = (input[k]
                * (target[k] / measured[k].max(0.00001))
                    .clamp(0.5, 2.)
                    .powf(0.8))
            .clamp(0., HDR_SCALE);
        }
    }
    input.map(|v| (srgb(v / HDR_SCALE).clamp(0., 1.) * 255.).round() as u8)
}
fn ellipse(x: f32, y: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let d = ((x - cx) / rx).hypot((y - cy) / ry);
    1. - sm(0.985, 1.015, d)
}
pub fn face_pixel(x: f32, y: f32, red: bool) -> [u8; 3] {
    let r = x.hypot(y);
    // Rounded key distance and the original finite-difference normal.
    let d = (r - 1.) * R;
    let grad = |x: f32, y: f32| (x.hypot(y) - 1.) * R;
    let e = 0.5 / R;
    let g = [
        grad(x + e, y) - grad(x - e, y),
        grad(x, y + e) - grad(x, y - e),
    ];
    let s = (-d / (2. * R * 0.36)).clamp(0.02, 1.);
    let slope = 0.62 * (1. - s) / (1. - (1. - s) * (1. - s)).sqrt().max(0.12);
    let k = 1. / (1. + slope * slope * (g[0] * g[0] + g[1] * g[1])).sqrt();
    let n = [g[0] * slope * k, g[1] * slope * k, k];
    let dl = (n[0] * -0.46 + n[1] * -0.66 + n[2] * 0.594 + 0.55) / 1.55;
    let lit = ((dl - 0.42) / 0.335).clamp(0., 1.);
    let mut c = mix([0.70, 0.765, 0.86], [0.995, 0.996, 1.], lit.powf(0.75));
    let foot = 1. - sm(0., 2.2, -d);
    let rim = sm(1., 2.6, -d) * (1. - sm(2.6, 6., -d));
    c = mix(c, [0.56, 0.68, 0.86], foot * 0.55);
    c = mix(c, [1.; 3], rim * 0.5);
    let refl = [2. * n[2] * n[0], 2. * n[2] * n[1], 2. * n[2] * n[2] - 1.];
    let (u, v) = (
        refl[0] * 0.80 - refl[1] * 0.60,
        refl[0] * 0.60 + refl[1] * 0.80,
    );
    let window = sm(-1.05, -0.84, v) * (1. - sm(-0.74, -0.42, v)) * (1. - sm(0.22, 0.66, u.abs()));
    let fresnel = 0.04 + 0.96 * (1. - n[2]).powi(5);
    let room = sm(0.35, -0.9, refl[1]);
    c = mix(c, [1.; 3], window * 0.98 + room * fresnel * 0.9);
    // Source piece_sprite: reflected soft highlights, then fired band and
    // fine pale inlay. Source alpha blending acts in display RGB.
    c = mix(
        c,
        [1., 250. / 255., 229. / 255.],
        ellipse(x, y, -0.36, -0.48, 0.23, 0.085) * 90. / 255. * 0.75,
    );
    c = mix(
        c,
        [1., 1., 244. / 255.],
        ellipse(x, y, -0.36, -0.48, 0.15, 0.042) * 125. / 255. * 0.75,
    );
    let mut c = byte(c);
    let outline = if red { [127, 32, 21] } else { [36, 55, 82] };
    // Continuous fired pigment through the physical outer edge: no
    // white off-disc texels or bright HDR coverage at the silhouette.
    // The narrow warm inlay remains wholly inside the dark ceramic lip.
    c = mat::mix(c, outline, sm(0.884, 0.905, r));
    c = mat::mix(
        c,
        [248, 223, 179],
        mat::stroke(((x + 0.012).hypot(y + 0.018) - 0.914).abs(), 0.028, 0.010) * 220. / 255.,
    );
    mat::mix(
        c,
        [120, 80, 49],
        mat::stroke((r - 0.865).abs(), 0.022, 0.010) * 155. / 255.,
    )
}
pub fn face(red: bool) -> Vec<u8> {
    let mut out = vec![255; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            // Area coverage in display RGB before HDR compensation.
            // Texel centres agree with GPU normalized sampler coordinates.
            let mut rgb = [0_u32; 3];
            for sy in 0..4 {
                for sx in 0..4 {
                    let u = 2. * (x as f32 + (sx as f32 + 0.5) / 4.) / SIDE as f32 - 1.;
                    let v = 2. * (y as f32 + (sy as f32 + 0.5) / 4.) / SIDE as f32 - 1.;
                    let c = face_pixel(u, v, red);
                    for k in 0..3 {
                        rgb[k] += u32::from(c[k]);
                    }
                }
            }
            mat::put_pixel(&mut out, y * SIDE + x, rgb.map(|v| ((v + 8) / 16) as u8));
        }
    }
    out
}
// Camera-independent material UV for fixed source face ellipse projection.
// Board visual_contract scales Z to .78; ceramic side depth equals .19 unit.
pub fn wall_uv(x: f32, y: f32, z: f32) -> [f32; 2] {
    let screen_y = z * 0.78 + 0.19 * (0.12 - y) / 0.24;
    [0.5 + x / 0.92, (screen_y + 0.36) / 0.92]
}
pub fn wall_pixel(x: f32, y: f32, red: bool) -> [u8; 3] {
    let base = if red { [116, 115, 112] } else { [75, 97, 121] };
    let lip = if red {
        [250, 235, 208]
    } else {
        [225, 241, 252]
    };
    // Exact geometric family from paint_ceramic_wall, continuously sampled
    // at bounded 1/128 increments rather than showing stepped color bands.
    let mut t = 1.;
    for i in 0..=128 {
        let q = i as f32 / 128.;
        let round = if q < 0.22 {
            0.96 + q * 0.18
        } else {
            1. - (q - 0.22) * 0.065
        };
        if (x / (0.44 * round)).hypot((y - 0.19 * q) / (0.44 * 0.78 * round)) <= 1.02 {
            t = q;
            break;
        }
    }
    let c = mat::mix(base, lip, (1. - t).powf(0.75));
    let c = mat::mix(
        c,
        [255, 232, 190],
        ellipse(
            x,
            y,
            -0.44 * 0.20,
            0.19 * 0.45,
            0.44 * 0.74,
            0.44 * 0.78 * 0.72,
        ) * 34.
            / 255.,
    );
    // The painted lip of the wall meets the same pigment at the face.
    // Only the top <3.5% of the source wall is glazed dark, not the body.
    let outline = if red { [127, 32, 21] } else { [36, 55, 82] };
    mat::mix(c, outline, 1. - sm(0.015, 0.035, t))
}
pub fn wall(red: bool) -> Vec<u8> {
    let mut out = vec![255; SIDE * SIDE * 4];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = (
                0.92 * (x as f32 / (SIDE - 1) as f32 - 0.5),
                0.92 * y as f32 / (SIDE - 1) as f32 - 0.36,
            );
            mat::put_pixel(&mut out, y * SIDE + x, wall_pixel(u, v, red));
        }
    }
    out
}
/// Display-referred mip pyramid: average the authored source pixels BEFORE
/// applying the inverse HDR transform to each texel independently. Averaging
/// pre-encoded HDR values would brighten narrow fired ink and inlay excessively
/// on small pieces. These four bounded textures are generated at build time.
pub fn encoded_mips(mut display: Vec<u8>) -> Vec<u8> {
    let mut size = SIDE;
    let mut out = Vec::new();
    loop {
        for p in display.chunks_exact(4) {
            out.extend_from_slice(&encode([p[0], p[1], p[2]]));
            out.push(255);
        }
        if size == 1 {
            break;
        }
        let next = size / 2;
        let mut mip = vec![255; next * next * 4];
        for y in 0..next {
            for x in 0..next {
                let x0 = x * size / next;
                let x1 = (x + 1) * size / next;
                let y0 = y * size / next;
                let y1 = (y + 1) * size / next;
                let count = ((x1 - x0) * (y1 - y0)) as u32;
                for k in 0..3 {
                    let mut sum = 0_u32;
                    for sy in y0..y1 {
                        for sx in x0..x1 {
                            sum += u32::from(display[(sy * size + sx) * 4 + k]);
                        }
                    }
                    mip[(y * next + x) * 4 + k] = ((sum + count / 2) / count) as u8;
                }
            }
        }
        display = mip;
        size = next;
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_pigment_round_trip_and_display_first_mips() {
        for c in [
            [254, 254, 255],
            [217, 225, 237],
            [127, 32, 21],
            [36, 55, 82],
            [248, 223, 179],
            [200, 190, 172],
            [75, 97, 121],
        ] {
            let encoded = encode(c);
            let decoded = display_transform(encoded.map(|v| linear(v as f32 / 255.) * HDR_SCALE));
            for k in 0..3 {
                assert!(
                    (srgb(decoded[k].clamp(0., 1.)) * 255. - c[k] as f32).abs() < 5.,
                    "{c:?} {decoded:?}"
                );
            }
        }
        let mut source = vec![255u8; SIDE * SIDE * 4];
        for y in 0..SIDE {
            for x in 0..SIDE {
                if (x + y) % 2 == 0 {
                    mat::put_pixel(&mut source, y * SIDE + x, [127, 32, 21]);
                }
            }
        }
        let mips = encoded_mips(source);
        let base = SIDE * SIDE * 4;
        let mixed = encode([191, 144, 138]);
        assert_eq!(&mips[base..base + 3], &mixed);
        let expected = std::iter::successors(Some(SIDE), |s| (*s > 1).then_some(*s / 2))
            .map(|s| s * s * 4)
            .sum::<usize>();
        assert_eq!(mips.len(), expected);
    }
    #[test]
    fn fired_outer_edge_is_continuous_without_white_padding() {
        for red in [true, false] {
            let pigment = if red { [127, 32, 21] } else { [36, 55, 82] };
            for i in 0..360 {
                let a = i as f32 * std::f32::consts::PI / 180.;
                for r in [0.99, 1.0, 1.05] {
                    assert_eq!(face_pixel(r * a.cos(), r * a.sin(), red), pigment);
                }
            }
        }
    }
    #[test]
    fn authored_glaze_and_wall_are_not_flat() {
        for red in [true, false] {
            assert!(face_pixel(0., 0., red)[0] > 240);
            let upper = wall_pixel(0., 0.35, red);
            let lower = wall_pixel(0., 0.50, red);
            assert!(upper[0] > lower[0] + 40, "{upper:?} {lower:?}");
            assert!(face(red).len() == SIDE * SIDE * 4 && wall(red).len() == SIDE * SIDE * 4);
        }
    }
}
