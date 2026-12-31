fn tex(images: &mut Assets<Image>, w: u32, h: u32, data: Vec<u8>) -> Handle<Image> {
    images.add(Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    ))
}
fn tray_texture(kind: usize) -> Vec<u8> {
    let n = 256usize;
    let base = [[58, 23, 11], [28, 12, 9], [120, 88, 51], [47, 16, 10]][kind];
    let mut out = vec![255u8; n*n*4];
    for y in 0..n { for x in 0..n {
        let u=x as f32/(n-1) as f32;
        let v=y as f32/(n-1) as f32;
        let d=u.min(1.-u).min(v.min(1.-v));
        let bevel = if d < 0.06 { 19. } else if d < 0.09 { 8. } else if d < 0.115 { -17. } else { -6. };
        let g = if kind==0 || kind==3 { grain(u,v)*0.6 } else { noise(u*25.+v*17., 41)*1.2 };
        let i=(y*n+x)*4;
        for k in 0..3 { out[i+k]=tint(base[k], (g+bevel)*[1.,0.65,0.40][k]); }
    }}
    out
}
fn code_idx(code: i8) -> usize {
    (code + 8) as usize
}
fn style(kind: usize, side: i8) -> ([u8; 3], f32, f32) {
    match (kind, side > 0) {
        (0, true) => ([243, 220, 170], 0.26, 0.0),
        (0, false) => ([154, 189, 194], 0.33, 0.0),
        (1, true) => ([186, 135, 76], 0.58, 0.0),
        (1, false) => ([166, 125, 74], 0.62, 0.0),
        (2, true) => ([187, 215, 183], 0.29, 0.0),
        (2, false) => ([151, 176, 152], 0.29, 0.0),
        (3, true) => ([188, 144, 79], 0.33, 0.78),
        (_, false) => ([143, 164, 133], 0.42, 0.65),
        (_, true) => ([200, 160, 90], 0.40, 0.65),
    }
}
fn rgb(c: [u8; 3]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}
fn tint(v: u8, d: f32) -> u8 {
    (v as f32 + d).clamp(0., 255.) as u8
}
fn face_texture(code: i8, kind: usize, font: &fontdue::Font) -> Vec<u8> {
    let n = 192usize;
    let base = style(kind, code).0;
    let ink = if code > 0 {
        [110, 22, 19]
    } else {
        [7, 26, 32]
    };
    let mut data = vec![255u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let u = (x as f32 - 95.5) / 95.5;
            let v = (y as f32 - 95.5) / 95.5;
            let r = (u * u + v * v).sqrt();
            let grain = match kind {
                1 => {
                    (u * 16. + (v * 4.).sin() * 0.62 + (v * 1.5).sin() * 2.).sin() * 3.3
                        + (u * 43. + v * 5.).sin() * 1.5
                }
                2 => (u * 7. + v * 8. + (v * 5.).sin()).sin() * 4.0,
                3 => (u * 22. + v * 18.).sin() * 1.6,
                _ => (u * 15. + v * 20.).sin() * 0.4,
            };
            let ring = if (r - 0.845).abs() < 0.022 {
                -33.
            } else if (r - 0.88).abs() < 0.022 {
                20.
            } else {
                0.
            };
            let p = (y * n + x) * 4;
            for i in 0..3 {
                data[p + i] = tint(base[i], grain + ring);
            }
        }
    }
    if code.abs() != 8 && code != 0 {
        let ch = if code > 0 {
            RED[code as usize - 1]
        } else {
            BLACK[(-code) as usize - 1]
        };
        let (m, alpha) = font.rasterize(ch, 142.);
        let x0 = (n - m.width) / 2;
        let y0 = (n - m.height) / 2;
        for y in 0..m.height {
            for x in 0..m.width {
                let p = ((y + y0) * n + x + x0) * 4;
                let a = alpha[y * m.width + x] as f32 / 255.;
                for i in 0..3 {
                    data[p + i] = (data[p + i] as f32 * (1. - a) + ink[i] as f32 * a) as u8;
                }
            }
        }
    } else if code.abs() == 8 {
        // Public face-down cue, never cache an unrevealed glyph.
        for y in 0..n {
            for x in 0..n {
                let u = x as f32 - 95.5;
                let v = y as f32 - 95.5;
                let r = (u * u + v * v).sqrt();
                if (r - 19.5).abs() < 1.5 || r < 4.5 {
                    let p = (y * n + x) * 4;
                    data[p..p + 3].copy_from_slice(&ink);
                }
            }
        }
    }
    data
}
fn shadow_texture() -> Vec<u8> {
    let n = 64usize;
    let mut rgba = vec![0; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let a = (x as f32 - 31.5) / 31.5;
            let b = (y as f32 - 31.5) / 31.5;
            let r = (a * a + b * b).sqrt();
            let p = (y * n + x) * 4;
            rgba[p] = 35;
            rgba[p + 1] = 22;
            rgba[p + 2] = 12;
            rgba[p + 3] = ((1. - r).max(0.).powf(1.6) * 125.) as u8;
        }
    }
    rgba
}
// Rotationally symmetric bevel: actual triangle geometry and continuous side normals.
fn disc() -> Mesh {
    let profile = [
        (0.365, -0.12),
        (0.407, -0.114),
        (0.432, -0.084),
        (0.44, -0.047),
        (0.44, 0.032),
        (0.432, 0.075),
        (0.403, 0.112),
        (0.382, 0.12),
    ];
    let seg = 64;
    let mut pos = Vec::new();
    let mut norm = Vec::new();
    let mut uv = Vec::new();
    let mut idx = Vec::new();
    for (k, (r, y)) in profile.iter().copied().enumerate() {
        let (rl, yl) = profile[k.saturating_sub(1)];
        let (rh, yh) = profile[(k + 1).min(profile.len() - 1)];
        let nr = Vec2::new(yh - yl, rl - rh).normalize_or_zero();
        for i in 0..=seg {
            let t = i as f32 / seg as f32 * 2. * PI;
            let (s, c) = t.sin_cos();
            pos.push([r * c, y, r * s]);
            norm.push([nr.x * c, nr.y, nr.x * s]);
            uv.push([i as f32 / seg as f32, k as f32 / (profile.len() - 1) as f32]);
            if k + 1 < profile.len() && i < seg {
                let a = (k * (seg + 1) + i) as u32;
                let b = a + (seg + 1) as u32;
                idx.extend_from_slice(&[a, b, a + 1, a + 1, b, b + 1]);
            }
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, norm)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx))
}
