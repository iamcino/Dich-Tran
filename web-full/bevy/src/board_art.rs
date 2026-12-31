//! Xiangqi-specific ornament on a reusable material surface. The 90 junctions
//! stay exactly at the canonical f=0..8 and r=0..9 coordinates.
use super::materials::{self as mat, Finish, Maps};
use super::{Indices, Mesh, PI, PrimitiveTopology, RenderAssetUsages, Vec3, row_scale};
pub const BOARD_W: usize = 640;
pub const BOARD_H: usize = 704;
const HALF_W: f32 = 4.85;
const HALF_H: f32 = 5.35;
const RADIUS: f32 = 0.26;
fn grid_distance(f: f32, r: f32) -> f32 {
    let mut d = 9_f32;
    if (0. ..=8.).contains(&f) && (0. ..=9.).contains(&r) {
        d = d.min((r - r.round()).abs());
    }
    if (0. ..=9.).contains(&r)
        && (0. ..=8.).contains(&f)
        && (!(4. ..5.).contains(&r) || f < 0.035 || f > 7.965)
    {
        d = d.min((f - f.round()).abs());
    }
    for base in [0., 7.] {
        if (3. ..=5.).contains(&f) && r >= base && r <= base + 2. {
            d = d
                .min((f - 3. - (r - base)).abs() * 0.7071)
                .min(((5. - f) - (r - base)).abs() * 0.7071);
        }
    }
    let col = f.round() as i32;
    let row = r.round() as i32;
    let x = f - col as f32;
    let y = r - row as f32;
    let bracket = ((row == 2 || row == 7) && (col == 1 || col == 7))
        || ((row == 3 || row == 6) && (0..=8).contains(&col) && col % 2 == 0);
    if bracket && !(col == 0 && x < 0.) && !(col == 8 && x > 0.) {
        let a = x.abs();
        let b = y.abs();
        if (0.095..=0.275).contains(&a) {
            d = d.min((b - 0.115).abs());
        }
        if (0.095..=0.275).contains(&b) {
            d = d.min((a - 0.115).abs());
        }
    }
    d
}
fn mountain(f: f32, r: f32) -> bool {
    let x = f - 4.;
    let y = r - 4.5;
    let pts = [
        (-0.85, 0.20),
        (-0.58, -0.06),
        (-0.36, 0.05),
        (-0.10, -0.25),
        (0.18, 0.04),
        (0.38, -0.12),
        (0.80, 0.20),
    ];
    if !(-0.85..=0.80).contains(&x) || y > 0.20 {
        return false;
    }
    pts.windows(2).any(|p| {
        x >= p[0].0
            && x <= p[1].0
            && y >= p[0].1 + (p[1].1 - p[0].1) * (x - p[0].0) / (p[1].0 - p[0].0)
    })
}
fn corner_shell(f: f32, r: f32) -> bool {
    for cx in [-0.49, 8.49] {
        for cy in [-0.48, 9.48] {
            let dx = f - cx;
            let dy = r - cy;
            for k in 0..4 {
                let a = k as f32 * PI / 2. + PI / 4.;
                let p = dx * a.cos() + dy * a.sin();
                let q = -dx * a.sin() + dy * a.cos();
                if p > 0.025 && p < 0.19 && q.abs() < (0.082 - (p - 0.107).abs()).max(0.) * 0.75 {
                    return true;
                }
            }
        }
    }
    false
}
pub fn board_maps(finish: Finish, font: &fontdue::Font) -> Maps {
    let w = BOARD_W;
    let h = BOARD_H;
    let mut albedo = vec![255u8; w * h * 4];
    let mut roughness = albedo.clone();
    let mut height = vec![0.; w * h];
    let profile = finish.profile(true);
    let ink = match finish {
        Finish::HoneyWood => [53, 29, 14],
        Finish::Lacquer => [225, 186, 108],
        Finish::InkPaper => [95, 27, 14],
        _ => [230, 240, 225],
    };
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let u = x as f32 / (w - 1) as f32;
            let v = y as f32 / (h - 1) as f32;
            let f = u * 9.7 - 0.85;
            let r = v * 10.7 - 0.85;
            let edge = (f + 0.85).min(8.85 - f).min(r + 0.85).min(9.85 - r);
            let base = if edge < 0.19 {
                finish.rim()
            } else {
                profile.base
            };
            let (mut c, grain) = mat::pigment(finish, base, u, v);
            let mut ht = grain * profile.micro_relief * 0.16;
            let mut rough = profile.roughness;
            let mut metal = 0.;
            // Shallow fitted inset, rounded shoulder and thin joinery edge.
            if edge < 0.19 {
                ht += 0.28 * mat::smooth(edge / 0.08);
            }
            if (edge - 0.19).abs() < 0.025 {
                let cov = mat::stroke((edge - 0.19).abs(), 0.025, 0.011);
                let band = if finish == Finish::NacreWood {
                    mat::nacre(u, v)
                } else {
                    [148, 88, 38]
                };
                c = mat::mix(c, band, cov * 0.9);
                ht -= 0.30 * cov;
                rough = rough * (1. - cov) + 0.36 * cov;
            }
            if finish == Finish::NacreWood {
                let line = (0.19..=7.81).contains(&f)
                    && ((r - 4.11).abs() < 0.018 || (r - 4.87).abs() < 0.018);
                if line || mountain(f, r) || corner_shell(f, r) {
                    c = mat::nacre(u, v);
                    rough = 0.22;
                    ht += 0.08;
                }
            }
            let d = grid_distance(f, r);
            if finish == Finish::HoneyWood {
                // Original make_base's 0.023-unit groove, .018 upper-left
                // light-catching lip and half-offset lower lip. Do not
                // double the visual width with a deep normal-map trench.
                let aa = 0.008;
                let light = mat::stroke(grid_distance(f + 0.018, r + 0.018), 0.023, aa);
                let shade = mat::stroke(grid_distance(f - 0.009, r - 0.009), 0.023 * 1.15, aa);
                let center = mat::stroke(d, 0.023, aa);
                c = mat::mix(c, [248, 207, 137], light * 180. / 255.);
                c = mat::mix(c, [111, 65, 33], shade * 180. / 255.);
                c = mat::mix(c, [92, 53, 27], center);
                ht -= 0.18 * center;
                rough = rough * (1. - center) + 0.62 * center;
            } else if d < 0.065 {
                let cov = mat::stroke(d, 0.047, 0.012);
                c = mat::mix(c, ink, cov);
                if finish != Finish::InkPaper {
                    ht -= 1.0 * mat::stroke(d, 0.045, 0.01);
                    rough = rough * (1. - cov)
                        + if finish == Finish::Lacquer {
                            0.30 * cov
                        } else if finish == Finish::NacreWood {
                            0.26 * cov
                        } else {
                            0.62 * cov
                        };
                    if finish == Finish::Lacquer {
                        metal = 0.46 * cov;
                    }
                }
            }
            mat::put_pixel(&mut albedo, i, c);
            mat::put_roughness(&mut roughness, i, rough, metal);
            height[i] = ht;
        }
    }
    // Large Han Kai river text in the original 4 placements. The engraved
    // letters share the same surface height field; paper is ink only.
    for (col, ch) in [(1.65, '楚'), (2.35, '河'), (5.65, '漢'), (6.35, '界')] {
        let (m, a) = font.rasterize(ch, (w as f32 / 9.7) * 0.70);
        let cx = ((col + 0.85) / 9.7 * w as f32) as usize;
        let cy = h / 2;
        let x0 = cx - m.width / 2;
        let y0 = cy - m.height / 2;
        for y in 0..m.height {
            for x in 0..m.width {
                let i = (y + y0) * w + x + x0;
                let cov = (a[y * m.width + x] as f32 / 255.).powf(0.78);
                let old = [albedo[i * 4], albedo[i * 4 + 1], albedo[i * 4 + 2]];
                let color = if finish == Finish::NacreWood {
                    [237, 232, 204]
                } else {
                    ink
                };
                mat::put_pixel(&mut albedo, i, mat::mix(old, color, cov));
                if finish != Finish::InkPaper {
                    height[i] -= 0.85 * cov;
                }
            }
        }
    }
    Maps {
        albedo,
        normal: mat::normal_map(w, h, &height),
        roughness,
    }
}
/// Grain on the apron follows the length of the solid wood, with quiet
/// lacquer fillets or shell inlays kept outside the playing surface.
pub fn apron_texture(finish: Finish) -> Vec<u8> {
    let w = 512;
    let h = 96;
    let mut out = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / (w - 1) as f32;
            let v = y as f32 / (h - 1) as f32;
            let base = match finish {
                Finish::HoneyWood => [153, 89, 40],
                Finish::Lacquer => [67, 28, 15],
                Finish::NacreWood => [104, 52, 28],
                _ => finish.rim(),
            };
            let (mut c, _) = mat::pigment(finish, base, u, v);
            if finish == Finish::HoneyWood {
                let join = mat::stroke((v - 0.29).abs(), 0.018, 0.010).max(mat::stroke(
                    (v - 0.80).abs(),
                    0.012,
                    0.008,
                ));
                c = mat::mix(c, [112, 62, 26], join * 0.62);
                let fillet = mat::stroke((v - 0.09).abs(), 0.03, 0.009).max(mat::stroke(
                    (v - 0.91).abs(),
                    0.024,
                    0.009,
                ));
                c = mat::mix(c, [187, 120, 58], fillet * 0.52);
            }
            if finish == Finish::Lacquer || finish == Finish::NacreWood {
                for line in [0.13, 0.28, 0.72, 0.89] {
                    let a = mat::stroke((v - line).abs(), 0.012, 0.008);
                    c = mat::mix(
                        c,
                        if finish == Finish::NacreWood {
                            mat::nacre(u, v)
                        } else {
                            [185, 112, 51]
                        },
                        a,
                    );
                }
            }
            if finish == Finish::NacreWood {
                let q = (u * 37.).fract() - 0.5;
                let diamond = q.abs() / 0.22 + (v - 0.62).abs() / 0.065;
                if diamond < 1. {
                    c = mat::mix(c, mat::nacre(u, v), (1. - diamond).min(0.30) * 3.);
                }
            }
            mat::put_pixel(&mut out, y * w + x, c);
        }
    }
    out
}
fn rounded_outline(inset: f32, pitch: f32) -> Vec<[f32; 2]> {
    let edge = 2. / pitch;
    let a = HALF_W - edge - inset;
    let b = HALF_H - edge - inset;
    let r = (RADIUS.max(edge) - inset).max(0.04);
    let mut points = Vec::new();
    // Front-right, rear-right, rear-left, front-left counter-clockwise viewed from above.
    for (cx, cz, start) in [
        (a - r, b - r, 0.),
        (-a + r, b - r, PI / 2.),
        (-a + r, -b + r, PI),
        (a - r, -b + r, PI * 1.5),
    ] {
        for k in 0..=12 {
            let t = start + PI * 0.5 * k as f32 / 12.;
            points.push([cx + r * t.cos(), cz + r * t.sin()]);
        }
    }
    points
}
fn warp(p: [f32; 2], touch: bool, y: f32) -> [f32; 3] {
    [p[0] * row_scale(touch, p[1] + 4.5), y, p[1]]
}
fn uv(p: [f32; 2]) -> [f32; 2] {
    [
        (p[0] + HALF_W) / (2. * HALF_W),
        (p[1] + HALF_H) / (2. * HALF_H),
    ]
}
/// Radial tessellation of the rounded face keeps warp interpolation accurate
/// between every canonical intersection, without a sharp rectangular backing.
pub fn top_mesh(touch: bool, pitch: f32) -> Mesh {
    let outline = rounded_outline(0., pitch);
    let count = outline.len();
    let rings = 32;
    let mut p = vec![[0., 0., 0.]];
    let mut n = vec![[0., 1., 0.]];
    let mut u = vec![[0.5, 0.5]];
    let mut idx = Vec::new();
    for k in 1..=rings {
        let a = k as f32 / rings as f32;
        for pt in &outline {
            let q = [pt[0] * a, pt[1] * a];
            p.push(warp(q, touch, 0.));
            n.push([0., 1., 0.]);
            u.push(uv(q));
        }
    }
    for j in 0..count {
        idx.extend([0, 1 + ((j + 1) % count) as u32, 1 + j as u32]);
    }
    for k in 1..rings {
        for j in 0..count {
            let a = (1 + (k - 1) * count + j) as u32;
            let b = (1 + k * count + j) as u32;
            let c = (1 + (k - 1) * count + (j + 1) % count) as u32;
            let d = (1 + k * count + (j + 1) % count) as u32;
            idx.extend([a, c, b, c, d, b]);
        }
    }
    let mut m = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, u)
    .with_inserted_indices(Indices::U32(idx));
    m.generate_tangents().expect("rounded board tangent frame");
    m
}
pub fn wall_mesh(touch: bool, depth: f32, pitch: f32) -> Mesh {
    // Stacked turned apron profile, fixed top outline and total depth.
    // Paper is a thin mounted edge, never a layered hardwood slab.
    let rings: Vec<(f32, f32)> = if depth < 0.13 {
        vec![
            (0., 0.),
            (-0.010, -depth * 0.25),
            (-0.010, -depth * 0.72),
            (0.005, -depth),
        ]
    } else {
        vec![
            (0., 0.),
            (-0.016, -depth * 0.035),
            (-0.030, -depth * 0.09),
            (-0.035, -depth * 0.16),
            (-0.020, -depth * 0.23),
            (0.004, -depth * 0.29),
            (0.022, -depth * 0.36),
            (0.022, -depth * 0.72),
            (0.006, -depth * 0.80),
            (-0.024, -depth * 0.86),
            (-0.026, -depth * 0.92),
            (0.010, -depth),
        ]
    };
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut u = Vec::new();
    let mut idx = Vec::new();
    let outline = rounded_outline(0., pitch);
    let count = outline.len();
    let mut length = vec![0_f32; count + 1];
    for i in 0..count {
        let a = outline[i];
        let b = outline[(i + 1) % count];
        length[i + 1] = length[i] + (a[0] - b[0]).hypot(a[1] - b[1]);
    }
    for (j, (inset, y)) in rings.iter().copied().enumerate() {
        let pts = rounded_outline(inset, pitch);
        for (i, pt) in pts.iter().copied().enumerate() {
            let a = pts[(i + count - 1) % count];
            let b = pts[(i + 1) % count];
            let tangent = Vec3::new(b[0] - a[0], 0., b[1] - a[1]);
            let out = Vec3::new(tangent.z, 0., -tangent.x).normalize_or_zero();
            let (previous_inset, previous_y) = rings[j.saturating_sub(1)];
            let (next_inset, next_y) = rings[(j + 1).min(rings.len() - 1)];
            let vertical = ((previous_inset - next_inset) / (previous_y - next_y).max(0.0001))
                .clamp(-1.8, 1.8);
            let normal = (out + Vec3::Y * vertical).normalize_or_zero();
            p.push(warp(pt, touch, y));
            n.push(normal.to_array());
            u.push([length[i] / length[count], -y / depth.max(0.001)]);
        }
    }
    for k in 0..rings.len() - 1 {
        for i in 0..count {
            let a = (k * count + i) as u32;
            let b = ((k + 1) * count + i) as u32;
            let c = (k * count + (i + 1) % count) as u32;
            let d = ((k + 1) * count + (i + 1) % count) as u32;
            idx.extend([a, c, b, c, d, b]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, u)
    .with_inserted_indices(Indices::U32(idx))
}

pub fn foot_mesh() -> Mesh {
    let rings = [
        (0.23, 0.),
        (0.23, -0.035),
        (0.17, -0.12),
        (0.14, -0.18),
        (0.16, -0.20),
    ];
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut uv = Vec::new();
    let mut ix = Vec::new();
    let count = 16;
    for (i, (r, y)) in rings.iter().copied().enumerate() {
        for j in 0..count {
            let a = j as f32 / count as f32 * 2. * PI;
            let (s, c) = a.sin_cos();
            let x = r * c.signum() * c.abs().powf(0.6);
            let z = r * s.signum() * s.abs().powf(0.6);
            p.push([x, y, z]);
            n.push(
                Vec3::new(c, if i == 0 { 0.3 } else { 0. }, s)
                    .normalize()
                    .to_array(),
            );
            uv.push([j as f32 / count as f32, i as f32 / 4.]);
        }
    }
    for k in 0..rings.len() - 1 {
        for i in 0..count {
            let a = (k * count + i) as u32;
            let b = ((k + 1) * count + i) as u32;
            let c = (k * count + (i + 1) % count) as u32;
            let d = ((k + 1) * count + (i + 1) % count) as u32;
            ix.extend([a, c, b, c, d, b]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(ix))
}
