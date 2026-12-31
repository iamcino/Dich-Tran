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
fn tex_heritage(images:&mut Assets<Image>, red: bool, wall:bool) -> Handle<Image> {
    let bytes: &[u8] = match (red,wall) {
        (true,false)=>include_bytes!(concat!(env!("OUT_DIR"),"/porcelain-face-red.rgba")),
        (false,false)=>include_bytes!(concat!(env!("OUT_DIR"),"/porcelain-face-blue.rgba")),
        (true,true)=>include_bytes!(concat!(env!("OUT_DIR"),"/porcelain-wall-red.rgba")),
        (false,true)=>include_bytes!(concat!(env!("OUT_DIR"),"/porcelain-wall-blue.rgba")),
    };
    let side=heritage_porcelain::SIDE as u32;
    let mut image=Image::new(Extent3d{width:side,height:side,depth_or_array_layers:1},TextureDimension::D2,bytes[..side as usize*side as usize*4].to_vec(),TextureFormat::Rgba8UnormSrgb,RenderAssetUsages::RENDER_WORLD);
    image.texture_descriptor.mip_level_count=side.ilog2()+1;
    image.data=Some(bytes.to_vec());
    image.sampler=bevy::image::ImageSampler::linear();
    images.add(image)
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
/// Original raster contact at rest, in its own screen-space unit system.
/// Compress the source's seven soft ellipses, contact core and board bounce
/// into one alpha texture. This does not bake illumination into the object.
fn shadow_texture(finish: materials::Finish, heritage: bool) -> Vec<u8> {
    let n=128usize;
    let mut rgba=vec![0; n*n*4];
    let reflect=match finish {
        materials::Finish::HoneyWood=>0.55,
        materials::Finish::Lacquer=>1.,
        materials::Finish::InkPaper=>0.12,
        _=>0.86,
    };
    let bounce=if finish==materials::Finish::NacreWood {[209,232,222]}else{[251,211,145]};
    for y in 0..n {
        for x in 0..n {
            let px=(2.*(x as f32+0.5)/n as f32-1.)*0.57*0.87+0.07;
            let py=(2.*(y as f32+0.5)/n as f32-1.)*0.57*0.87*0.78+0.095;
            let mut premul=[0_f32;3];
            let mut alpha=0_f32;
            let mut layer=|cx:f32,cy:f32,rx:f32,ry:f32,c:[u8;3],a:f32|{
                let d=((px-cx)/rx).hypot((py-cy)/ry);
                let coverage=1.-materials::smooth((d-0.985)/0.03);
                let a=a/255.*coverage;
                // Original Canvas overlays in display RGB; the GPU blends in
                // linear space. Match dark source opacity, not the bounce.
                let a=if heritage && c[0]<50 {1.-(1.-a).powf(2.2)}else{a};
                for k in 0..3 {premul[k]=c[k] as f32*a+premul[k]*(1.-a);}
                alpha=a+alpha*(1.-a);
            };
            for i in (0..7).rev(){
                let spread=i as f32*0.012;
                layer(0.07,0.095,0.44*0.97+spread,0.44*0.78*0.91+spread,[27,14,7],21.*(1.-i as f32/9.));
            }
            layer(0.014,0.037,0.44*0.91,0.44*0.78*0.69,[23,11,5],105.);
            layer(-0.065,-0.01,0.44*0.99,0.44*0.78*0.76,bounce,22.*reflect);
            let i=(y*n+x)*4;
            if alpha>0. {for k in 0..3 {rgba[i+k]=(premul[k]/alpha).round().clamp(0.,255.) as u8;}}
            rgba[i+3]=(alpha*255.).round() as u8;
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
fn disc(heritage: bool) -> Mesh {
    // Turned rounded underside, shallow foot and stepped glazed shoulder.
    // The existing radius/height envelope and playable geometry stay exact.
    let old = [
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
        (0.434, 0.106),
        (0.432, 0.120),
    ];
    // The source wall is an 11-layer rounded cylinder, with .418-unit
    // radius at the foot; keep the exact old maximum .44. Other finishes
    // retain their existing sculpted body.
    let profile = if heritage {
        (0..=20)
            .rev()
            .map(|i| {
                let t = i as f32 / 20.;
                (
                    visual::ceramic_wall_radius(t),
                    visual::FACE_PLANE_Y - (visual::FACE_PLANE_Y + visual::BODY_HALF_HEIGHT) * t,
                )
            })
            .collect::<Vec<_>>()
    } else { old.to_vec() };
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
            let uv_scale = if heritage {
                visual::CERAMIC_NOMINAL_FACE_RADIUS / visual::FACE_RADIUS
            } else {
                1.
            };
            uv.push(heritage_porcelain::wall_uv(
                r * c * uv_scale,
                y.min(0.12),
                r * s * uv_scale,
            ));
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
