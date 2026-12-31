//! Reusable circular raised-relief piece materials. The only game-specific
//! parameter is the supplied public glyph (None is the sealed face).
use super::materials::{self as mat, Finish, Maps};
pub const FACE: usize = 160;
pub fn fitted_mask(font: &fontdue::Font, glyph: Option<char>) -> Vec<f32> {
    let n = FACE;
    let mut mask = vec![0.; n * n];
    let center = (n as f32 - 1.) / 2.;
    if let Some(ch) = glyph {
        let mut scale = n as f32 * 0.81;
        let (m, a) = loop {
            let (m, a) = font.rasterize(ch, scale);
            let extent = a
                .iter()
                .enumerate()
                .filter(|(_, v)| **v > 32)
                .map(|(i, _)| {
                    let x = i % m.width.max(1);
                    let y = i / m.width.max(1);
                    (x as f32 - (m.width as f32 - 1.) / 2.)
                        .hypot(y as f32 - (m.height as f32 - 1.) / 2.)
                })
                .fold(0_f32, f32::max);
            if (extent + 2.2) <= center * 0.79 || scale <= 58. {
                break (m, a);
            }
            scale -= 2.;
        };
        let x0 = (n - m.width) / 2;
        let y0 = (n - m.height) / 2;
        for y in 0..m.height {
            for x in 0..m.width {
                mask[(y + y0) * n + x + x0] = a[y * m.width + x] as f32 / 255.;
            }
        }
    } else {
        for y in 0..n {
            for x in 0..n {
                let r = (x as f32 - center).hypot(y as f32 - center) / center;
                mask[y * n + x] = mat::stroke((r - 0.37).abs(), 0.025, 0.011).max(mat::stroke(
                    (r - 0.31).abs(),
                    0.013,
                    0.010,
                ));
            }
        }
    }
    if glyph.is_some() {
        let original = mask.clone();
        for y in 1..n - 1 {
            for x in 1..n - 1 {
                let i = y * n + x;
                mask[i] = original[i]
                    .max(
                        0.95 * original[i - 1]
                            .max(original[i + 1])
                            .max(original[i - n])
                            .max(original[i + n]),
                    )
                    .powf(0.50);
            }
        }
    }
    mask
}
pub fn face_normal(finish: Finish, mask: &[f32]) -> Vec<u8> {
    let n = FACE;
    let center = (n as f32 - 1.) / 2.;
    let mut h = vec![0.; n * n];
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let r = (x as f32 - center).hypot(y as f32 - center) / center;
            h[i] = if finish == Finish::Porcelain {
                let g = |at: f32, w: f32| (-((r - at) / w).powi(2)).exp();
                0.43 * mask[i] - 0.045 * g(0.873, 0.036)
            } else {
                mat::disc_relief(r, mask[i])
            };
        }
    }
    mat::normal_map(n, n, &h)
}
pub fn face_maps(finish: Finish, red: bool, mask: &[f32]) -> Maps {
    let n = FACE;
    let center = (n as f32 - 1.) / 2.;
    let p = finish.profile(red);
    let base = if finish == Finish::Porcelain {
        if red {
            [255, 255, 254]
        } else {
            [253, 255, 255]
        }
    } else {
        p.base
    };
    let rim = if red { [174, 51, 32] } else { [41, 104, 168] };
    let mut albedo = vec![255u8; n * n * 4];
    let mut roughness = albedo.clone();
    for y in 0..n {
        for x in 0..n {
            let i = y * n + x;
            let u = x as f32 / (n - 1) as f32;
            let v = y as f32 / (n - 1) as f32;
            let r = (x as f32 - center).hypot(y as f32 - center) / center;
            let (mut c, _) = mat::pigment(finish, base, u, v);
            let mut rough = p.roughness;
            let mut metal = p.metallic;
            // Restore the source's fired accent: saturated dark outline
            // at .95 radius with .10 radius stroke, narrow warm inlay at
            // .92, and quiet inner ring at .865. No metal or emission.
            if finish == Finish::Porcelain {
                let outline = if red { [127, 32, 21] } else { [36, 55, 82] };
                let ring = mat::stroke((r - 0.95).abs(), 0.10, 0.010);
                let shifted = (x as f32 - center + center * 0.012)
                    .hypot(y as f32 - center + center * 0.018)
                    / center;
                let inlay = mat::stroke((shifted - 0.92).abs(), 0.028, 0.007);
                let inner = mat::stroke((r - 0.865).abs(), 0.022, 0.008);
                c = mat::mix(c, outline, ring);
                c = mat::mix(c, [248, 223, 179], inlay * 0.72);
                c = mat::mix(c, [120, 80, 49], inner * 155. / 255.);
                rough = rough * (1. - ring) + 0.39 * ring;
                rough = rough * (1. - inlay) + 0.34 * inlay;
                rough = rough * (1. - inner) + 0.46 * inner;
                metal = 0.;
            } else {
                let band = mat::smooth((r - 0.900) / 0.055);
                c = mat::mix(c, rim, band * 0.66);
                let fillet = mat::stroke((r - 0.980).abs(), 0.017, 0.006);
                c = mat::mix(c, [235, 211, 162], fillet * 0.83);
                rough = rough * (1. - fillet) + 0.19 * fillet;
                metal = metal * (1. - fillet) + 0.38 * fillet;
                let ring = mat::stroke((r - 0.861).abs(), 0.031, 0.009);
                c = mat::mix(c, rim, ring * 0.96);
                rough = rough * (1. - ring) + 0.46 * ring;
            }
            // The relief remains in the normal and roughness maps; an
            // independent anti-aliased ink mask provides legibility without
            // increasing illumination or changing material reflectance.
            let a = mask[i];
            let raised_roughness = match finish {
                Finish::Porcelain => 0.28,
                Finish::Bronze => 0.43,
                Finish::Jade => 0.34,
                _ => 0.64,
            };
            rough = rough * (1. - a) + raised_roughness * a;
            metal *= 1. - 0.8 * a;
            mat::put_pixel(&mut albedo, i, c);
            mat::put_roughness(&mut roughness, i, rough, metal);
        }
    }
    Maps {
        albedo,
        normal: Vec::new(),
        roughness,
    }
}
/// Straight alpha coverage, shared across all finishes. No emission or
/// light source: the ink is an opaque readable pigment registration layer.
pub fn ink_mask(mask: &[f32]) -> Vec<u8> {
    mask.iter()
        .flat_map(|a| [255, 255, 255, (a.clamp(0., 1.) * 255.).round() as u8])
        .collect()
}
pub fn ink_color(finish: Finish, red: bool) -> [u8; 3] {
    if finish == Finish::Porcelain {
        // Original pigment on the actual raised opaque cap.
        if red { [132, 20, 12] } else { [14, 29, 49] }
    } else if red {
        [102, 10, 5]
    } else if finish == Finish::CarvedWood {
        [255, 242, 208]
    } else {
        [8, 26, 31]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sealed_mask_stays_neutral_and_inside_ring() {
        let font = fontdue::Font::from_bytes(
            include_bytes!("../assets/DichTranHanKai-Bold.ttf").as_slice(),
            fontdue::FontSettings::default(),
        )
        .unwrap();
        for ch in [
            '帥', '仕', '相', '傌', '俥', '炮', '兵', '將', '士', '象', '馬', '車', '砲', '卒',
        ] {
            let mask = fitted_mask(&font, Some(ch));
            let c = (FACE as f32 - 1.) / 2.;
            let max = mask
                .iter()
                .enumerate()
                .filter(|(_, v)| **v > 0.125)
                .map(|(i, _)| ((i % FACE) as f32 - c).hypot((i / FACE) as f32 - c) / c)
                .fold(0_f32, f32::max);
            assert!(max > 0.4 && max < 0.82, "{ch} radial glyph {max}");
        }
        let a = fitted_mask(&font, None);
        assert_eq!(a, fitted_mask(&font, None));
    }
}

// A shallow convex glazed top produces real moving specular response rather
// than a pre-painted reflection. Geometry is local and shared by all codes.
pub fn face_mesh(heritage: bool) -> super::Mesh {
    use super::{Indices, Mesh, PI, PrimitiveTopology, RenderAssetUsages, Vec3};
    let radius = 0.416_f32;
    let rise = 0.043_f32;
    let seg = 96usize;
    // Preserve exactly the analytical convex face for r <= .82: the
    // actual glyph meshes have proven clearance here. The outer rim alone
    // acquires a shallow turned shoulder, incised ring and polished fillet.
    let profile = |r: f32| {
        let base = rise * (1. - r * r);
        if r <= 0.82 {
            return base;
        }
        // Porcelain's authored glaze already paints the fine ring. Turn
        // its annulus planar and leave a tiny pale lip outside the pigment
        // so ring coverage cannot intersect the physical silhouette.
        // The true convex substrate underneath the raised Han is unchanged.
        if heritage {
            return base * (1. - mat::smooth((r - 0.82) / 0.055));
        }
        let g = |at: f32, w: f32| (-((r - at) / w).powi(2)).exp();
        let envelope = mat::smooth((r - 0.82) / 0.025) * mat::smooth((1. - r) / 0.023);
        base + envelope
            * (0.012 * g(0.925, 0.037) - 0.0045 * g(0.863, 0.016) + 0.003 * g(0.975, 0.018))
    };
    let radial: Vec<f32> = (1..=12)
        .map(|k| k as f32 / 16.)
        .chain([
            0.80, 0.82, 0.843, 0.855, 0.867, 0.88, 0.902, 0.925, 0.947, 0.965, 0.983, 1.,
        ])
        .collect();
    let rings = radial.len();
    let mut p = vec![[0., rise, 0.]];
    let mut n = vec![[0., 1., 0.]];
    let mut uv = vec![[0.5, 0.5]];
    let mut idx = Vec::new();
    for &r in &radial {
        let y = profile(r);
        let lo = (r - 0.001).max(0.);
        let hi = (r + 0.001).min(1.);
        let tilt = -(profile(hi) - profile(lo)) / ((hi - lo) * radius);
        for j in 0..seg {
            let t = j as f32 / seg as f32 * PI * 2.;
            let (s, c) = t.sin_cos();
            p.push([radius * r * c, y, radius * r * s]);
            n.push(Vec3::new(tilt * c, 1., tilt * s).normalize().to_array());
            uv.push([0.5 + 0.5 * r * c, 0.5 + 0.5 * r * s]);
        }
    }
    for j in 0..seg {
        idx.extend([0, 1 + ((j + 1) % seg) as u32, 1 + j as u32]);
    }
    for k in 1..rings {
        for j in 0..seg {
            let a = (1 + (k - 1) * seg + j) as u32;
            let b = (1 + k * seg + j) as u32;
            let c = (1 + (k - 1) * seg + (j + 1) % seg) as u32;
            let d = (1 + k * seg + (j + 1) % seg) as u32;
            idx.extend([a, c, b, c, d, b]);
        }
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx));
    m.generate_tangents().expect("glazed disc tangent frame");
    m
}
