fn tex_format(
    images: &mut Assets<Image>,
    w: u32,
    h: u32,
    data: Vec<u8>,
    format: TextureFormat,
    filter: materials::MapFilter,
) -> Handle<Image> {
    let (mips, levels) = materials::mip_chain(w as usize, h as usize, data.clone(), filter);
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(mips);
    image.sampler = bevy::image::ImageSampler::linear();
    // A small, contrast-preserving LOD ceiling for readable engraved ink;
    // physical normal and roughness maps retain their full mip chain.
    if filter == materials::MapFilter::EngravedColor {
        image.sampler.get_or_init_descriptor().lod_max_clamp = 2.0;
    }
    images.add(image)
}
fn tex(images: &mut Assets<Image>, w: u32, h: u32, data: Vec<u8>) -> Handle<Image> {
    tex_format(
        images,
        w,
        h,
        data,
        TextureFormat::Rgba8UnormSrgb,
        materials::MapFilter::Color,
    )
}
fn tex_engraved(images: &mut Assets<Image>, w: u32, h: u32, data: Vec<u8>) -> Handle<Image> {
    tex_format(
        images,
        w,
        h,
        data,
        TextureFormat::Rgba8UnormSrgb,
        materials::MapFilter::EngravedColor,
    )
}
fn tex_linear(images: &mut Assets<Image>, w: u32, h: u32, data: Vec<u8>) -> Handle<Image> {
    tex_format(
        images,
        w,
        h,
        data,
        TextureFormat::Rgba8Unorm,
        materials::MapFilter::Linear,
    )
}
fn tex_normal(images: &mut Assets<Image>, w: u32, h: u32, data: Vec<u8>) -> Handle<Image> {
    tex_format(
        images,
        w,
        h,
        data,
        TextureFormat::Rgba8Unorm,
        materials::MapFilter::Normal,
    )
}
fn code_idx(code: i8) -> usize {
    (code + 8) as usize
}
fn rgb(c: [u8; 3]) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}
fn tray_texture(finish: materials::Finish) -> Vec<u8> {
    let w = 384;
    let h = 80;
    let mut out = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let u = x as f32 / (w - 1) as f32;
            let v = y as f32 / (h - 1) as f32;
            let d = (u * 5.4).min((1. - u) * 5.4).min(v.min(1. - v));
            let (mut c, _) = materials::pigment(
                finish,
                if d < 0.105 {
                    if finish == materials::Finish::InkPaper {
                        [82, 47, 29]
                    } else {
                        materials::mix(finish.rim(), [27, 14, 8], 0.56)
                    }
                } else {
                    [13, 7, 3]
                },
                u,
                v,
            );
            let band = materials::stroke((d - 0.079).abs(), 0.017, 0.009);
            c = materials::mix(
                c,
                if finish == materials::Finish::NacreWood {
                    materials::nacre(u, v)
                } else {
                    [104, 65, 28]
                },
                band,
            );
            materials::put_pixel(&mut out, y * w + x, c);
        }
    }
    out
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
            rgba[p] = 28;
            rgba[p + 1] = 15;
            rgba[p + 2] = 8;
            // Rounded contact: darkest within the support footprint, then
            // soft monotonic penumbra close to the physical perimeter.
            let core = 1. - materials::smooth((r - 0.58) / 0.42);
            let falloff = (1. - r).max(0.);
            rgba[p + 3] = ((0.72 * core + 0.28 * falloff) * 144.) as u8;
        }
    }
    rgba
}
fn table_shadow_texture() -> Vec<u8> {
    let n = 96;
    let mut data = vec![0; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let u = (x as f32 / (n - 1) as f32 - 0.5).abs();
            let v = (y as f32 / (n - 1) as f32 - 0.5).abs();
            let d = (u - 0.35).max(0.).hypot((v - 0.35).max(0.)) + (u - 0.35).max(v - 0.35).min(0.);
            let a = (1. - materials::smooth((d + 0.005) / 0.092)) * 40.;
            let i = (y * n + x) * 4;
            data[i + 3] = a as u8;
        }
    }
    data
}
// Rounded shallow tray well with a raised lip and recessed physical base.
fn tray_mesh() -> Mesh {
    let profile = [
        (0.50, 0.50, -0.04),
        (0.50, 0.50, 0.018),
        (0.478, 0.395, 0.038),
        (0.455, 0.34, -0.015),
        (0.445, 0.325, -0.02),
    ];
    let seg = 12;
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut uv = Vec::new();
    let mut idx = Vec::new();
    for (k, (a, b, y)) in profile.iter().copied().enumerate() {
        let rx: f32 = 0.022;
        let rz: f32 = 0.12;
        for (cx, cz, start) in [
            (a - rx, b - rz, 0.),
            (-a + rx, b - rz, PI / 2.),
            (-a + rx, -b + rz, PI),
            (a - rx, -b + rz, PI * 1.5),
        ] {
            for j in 0..=seg {
                let t = start + PI / 2. * j as f32 / seg as f32;
                let (sn, cs) = t.sin_cos();
                let x = cx + rx * cs;
                let z = cz + rz * sn;
                p.push([x, y, z]);
                n.push(
                    (Vec3::new(cs, 0., sn) * [1., 0.6, 0.15, -0.6, 0.][k]
                        + Vec3::Y * [0., 0.8, 1., 0.7, 1.][k])
                        .normalize_or_zero()
                        .to_array(),
                );
                uv.push([x + 0.5, z + 0.5]);
            }
        }
    }
    let count = 4 * (seg + 1);
    for k in 0..profile.len() - 1 {
        for i in 0..count {
            let a = (k * count + i) as u32;
            let b = ((k + 1) * count + i) as u32;
            let c = (k * count + (i + 1) % count) as u32;
            let d = ((k + 1) * count + (i + 1) % count) as u32;
            idx.extend([a, b, c, c, b, d]);
        }
    }
    let center = p.len() as u32;
    p.push([0., -0.02, 0.]);
    n.push([0., 1., 0.]);
    uv.push([0.5, 0.5]);
    for i in 0..count {
        idx.extend([
            center,
            ((profile.len() - 1) * count + (i + 1) % count) as u32,
            ((profile.len() - 1) * count + i) as u32,
        ]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
    .with_inserted_indices(Indices::U32(idx))
}
// Rotationally symmetric porcelain/stone/wood shoulder. Larger actual
// planar face accommodates the old approved ring and glyph proportions.
fn disc() -> Mesh {
    // Turned rounded underside, shallow foot and stepped glazed shoulder.
    // The existing radius/height envelope and playable geometry stay exact.
    let profile = [
        (0.350, -0.120),
        (0.378, -0.119),
        (0.399, -0.111),
        (0.419, -0.092),
        (0.433, -0.065),
        (0.440, -0.032),
        (0.440, 0.014),
        (0.439, 0.045),
        (0.433, 0.072),
        (0.431, 0.090),
        (0.426, 0.106),
        (0.416, 0.120),
    ];
    let seg = 96;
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
            uv.push([i as f32 / seg as f32, (y + 0.12) / 0.24]);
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
