//! Material facts, not game state: reusable procedural reflectance, engraved
//! height fields, contact response and a single key-light prescription.
//! Palettes/wood seeds are adapted from Cino's approved dt-render painter;
//! baked illumination is deliberately omitted. All texture bytes are generated
//! locally. Xiangqi grid/characters are supplied by the presentation layer.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    HoneyWood,
    Lacquer,
    InkPaper,
    NacreWood,
    Porcelain,
    CarvedWood,
    Jade,
    Bronze,
}
#[derive(Clone, Copy, Debug)]
pub struct Profile {
    pub base: [u8; 3],
    pub roughness: f32,
    pub metallic: f32,
    pub thickness: f32,
    pub micro_relief: f32,
}
impl Finish {
    pub const TABLE: [Self; 4] = [
        Self::HoneyWood,
        Self::Lacquer,
        Self::InkPaper,
        Self::NacreWood,
    ];
    pub const PIECE: [Self; 4] = [Self::Porcelain, Self::CarvedWood, Self::Jade, Self::Bronze];
    pub fn profile(self, red: bool) -> Profile {
        let (base, roughness, metallic, thickness, micro_relief) = match self {
            Self::HoneyWood => ([190, 140, 78], 0.41, 0., 0.42, 0.11),
            Self::Lacquer => ([10, 5, 4], 0.24, 0., 0.38, 0.018),
            Self::InkPaper => ([226, 210, 179], 0.94, 0., 0.035, 0.025),
            Self::NacreWood => ([93, 46, 23], 0.30, 0., 0.48, 0.075),
            Self::Porcelain if red => ([247, 244, 233], 0.23, 0., 0.24, 0.012),
            Self::Porcelain => ([195, 220, 235], 0.24, 0., 0.24, 0.012),
            Self::CarvedWood if red => ([217, 163, 92], 0.52, 0., 0.23, 0.12),
            Self::CarvedWood => ([132, 86, 44], 0.54, 0., 0.23, 0.12),
            Self::Jade if red => ([210, 223, 175], 0.29, 0., 0.24, 0.035),
            Self::Jade => ([135, 182, 155], 0.27, 0., 0.24, 0.035),
            Self::Bronze if red => ([220, 164, 87], 0.36, 0.82, 0.25, 0.055),
            Self::Bronze => ([188, 146, 82], 0.42, 0.68, 0.25, 0.065),
        };
        Profile {
            base,
            roughness,
            metallic,
            thickness,
            micro_relief,
        }
    }
    pub fn rim(self) -> [u8; 3] {
        match self {
            Self::HoneyWood => [132, 77, 37],
            Self::Lacquer => [43, 19, 16],
            Self::InkPaper => [194, 179, 152],
            Self::NacreWood => [69, 33, 19],
            _ => self.profile(true).base,
        }
    }
    pub fn motion(self) -> Motion {
        match self {
            Self::CarvedWood => Motion {
                lift: 50.,
                travel: 130.,
                settle: 70.,
                height: 0.36,
                compression: 0.035,
            },
            Self::Porcelain => Motion {
                lift: 60.,
                travel: 140.,
                settle: 55.,
                height: 0.32,
                compression: 0.006,
            },
            Self::Jade => Motion {
                lift: 65.,
                travel: 140.,
                settle: 65.,
                height: 0.30,
                compression: 0.004,
            },
            Self::Bronze => Motion {
                lift: 55.,
                travel: 145.,
                settle: 48.,
                height: 0.25,
                compression: 0.002,
            },
            _ => Motion {
                lift: 60.,
                travel: 140.,
                settle: 60.,
                height: 0.32,
                compression: 0.01,
            },
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Motion {
    pub lift: f32,
    pub travel: f32,
    pub settle: f32,
    pub height: f32,
    pub compression: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct StudioLighting {
    /// Broad spherical source used as portable softbox approximation. In
    /// scene-world scale, power is calibrated against visible luminance.
    /// No per-surface lamp baking/coloring and no extra hard shadow map.
    pub key_lumens: f32,
    pub key_radius: f32,
    pub key_range: f32,
    pub ambient: f32,
    pub rgb: [f32; 3],
    pub position: [f32; 3],
}
pub fn studio_lighting(day: bool) -> StudioLighting {
    // Large neutral overhead key + diffuse bounce, invariant direction,
    // radius and color. An analytic contact footprint supplies gentle
    // local grounding without a costly noisy shadow map. Output uses
    // neutral highlight rolloff instead of truncating linear whites.
    StudioLighting {
        key_lumens: if day { 31_000_000. } else { 24_000_000. },
        key_radius: 8.5,
        key_range: 80.,
        ambient: if day { 560. } else { 420. },
        rgb: [1., 0.995, 0.985],
        position: [-6., 18., -5.],
    }
}
pub fn noise(x: f32, seed: u32) -> f32 {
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
}
pub fn grain(u: f32, v: f32) -> f32 {
    let du = u - 0.23;
    let dv = v - 0.73;
    let knot = (-du * du * 46. - dv * dv * 95.).exp();
    let fibre = v
        + (u - 0.40).powi(2) * (0.12 - 0.08 * v)
        + 0.035 * noise(u * 2.5 + v * 0.47, 71)
        + 0.012 * noise(u * 9.1 + v * 1.6, 93)
        + 0.024 * knot * (dv * 15.).clamp(-1., 1.);
    let broad = noise(fibre * 14., 103);
    let ribbon = noise(fibre * 47. + 0.17 * noise(u * 4., 17), 159);
    let late = noise(fibre * 93. + 0.30 * noise(u * 6., 23), 331);
    let filament = noise(fibre * 238. + 0.20 * noise(u * 11., 43), 517);
    let pore = (noise(fibre * 341., 619) - 0.33).max(0.)
        * (noise(u * 28. + fibre * 17., 727) + 0.2).max(0.);
    broad * 9. + ribbon * 8. - (late - 0.28).max(0.) * 15. + filament * 4.5
        - pore * 15.
        - knot * (1. + 2. * (noise(fibre * 66., 811) + 1.))
}
pub fn tint(v: u8, d: f32) -> u8 {
    (v as f32 + d).clamp(0., 255.) as u8
}
pub fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0., 1.);
    std::array::from_fn(|i| (a[i] as f32 * (1. - t) + b[i] as f32 * t).round() as u8)
}
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
pub fn stroke(d: f32, width: f32, aa: f32) -> f32 {
    1. - smooth((d - width * 0.5 + aa) / (2. * aa))
}
/// Surface pigment and micro height. No screen-space lamp highlight.
pub fn pigment(finish: Finish, base: [u8; 3], u: f32, v: f32) -> ([u8; 3], f32) {
    let g = match finish {
        Finish::HoneyWood | Finish::NacreWood | Finish::CarvedWood => grain(u, v),
        Finish::InkPaper => noise(u * 223. + v * 9., 10) * 3. + noise(v * 167. + u * 17., 80) * 2.,
        Finish::Jade => {
            let a = (u * 7.6 + v * 3.4 + 0.48 * (u * 13. - v * 8.).sin())
                .sin()
                .abs()
                .powf(8.);
            let b = (u * 24. + v * 16. + (v * 14.).sin()).sin().abs().powf(5.);
            -a * 19. - b * 7. + noise(u * 7. + v * 5., 42) * 5.
        }
        Finish::Bronze => {
            noise(u * 17. + v * 11., 55) * 4. + noise(u * 117. + v * 73., 72) * 2.
                - (noise(u * 6. + v * 9., 3) - 0.35).max(0.) * 11.
        }
        Finish::Porcelain => noise(u * 44. + v * 31., 11) * 0.8,
        Finish::Lacquer => noise(u * 19. + v * 8., 90) * 1.8,
    };
    (
        [
            tint(base[0], g * 1.10),
            tint(base[1], g * 0.88),
            tint(base[2], g * 0.63),
        ],
        g,
    )
}
pub fn nacre(u: f32, v: f32) -> [u8; 3] {
    let cut = u + 0.012 * (v * 4.7).sin();
    let shard = [0.12, 0.27, 0.43, 0.61, 0.79, 0.93]
        .iter()
        .filter(|&&t| cut > t)
        .count() as f32;
    let lamella = (v * 9.5 + u * 13. + shard * 0.6 + (u * 19.).sin() * 0.3).sin();
    let hue = (u * 12. + v * 5. + shard * 0.48).cos();
    [
        tint(195, 13. * hue + 3. * lamella),
        tint(213, 5. * lamella),
        tint(205, -9. * hue + 3. * lamella),
    ]
}
pub struct Maps {
    pub albedo: Vec<u8>,
    pub normal: Vec<u8>,
    pub roughness: Vec<u8>,
}
pub fn normal_map(w: usize, h: usize, heights: &[f32]) -> Vec<u8> {
    assert_eq!(heights.len(), w * h);
    let mut n = vec![255u8; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let dx =
                (heights[y * w + (x + 1).min(w - 1)] - heights[y * w + x.saturating_sub(1)]) * 0.5;
            let dy =
                (heights[(y + 1).min(h - 1) * w + x] - heights[y.saturating_sub(1) * w + x]) * 0.5;
            let z = (1. + dx * dx + dy * dy).sqrt();
            let i = (y * w + x) * 4;
            n[i] = ((0.5 - dx / z * 0.5) * 255.).round() as u8;
            n[i + 1] = ((0.5 - dy / z * 0.5) * 255.).round() as u8;
            n[i + 2] = ((0.5 + 0.5 / z) * 255.).round() as u8;
        }
    }
    n
}
pub fn put_pixel(map: &mut [u8], i: usize, c: [u8; 3]) {
    map[i * 4..i * 4 + 3].copy_from_slice(&c);
}
pub fn put_roughness(map: &mut [u8], i: usize, rough: f32, metal: f32) {
    map[i * 4 + 1] = (rough.clamp(0., 1.) * 255.).round() as u8;
    map[i * 4 + 2] = (metal.clamp(0., 1.) * 255.).round() as u8;
}
/// Local material-space raised glyph relief and fine incised rim fields.
pub fn disc_relief(r: f32, ink: f32) -> f32 {
    let g = |at: f32, w: f32| (-((r - at) / w).powi(2)).exp();
    0.43 * ink - 0.15 * g(0.865, 0.018) - 0.07 * g(0.960, 0.018) + 0.10 * g(0.985, 0.020)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_profiles_and_fact_based_motion() {
        let wood = Finish::HoneyWood.profile(true);
        let lacquer = Finish::Lacquer.profile(true);
        let paper = Finish::InkPaper.profile(true);
        assert!(
            paper.thickness < wood.thickness / 8.
                && paper.roughness > wood.roughness
                && lacquer.roughness < wood.roughness
        );
        assert!(
            Finish::Bronze.profile(true).metallic > 0.6
                && Finish::Porcelain.profile(true).metallic == 0.
        );
        assert!(Finish::CarvedWood.motion().compression > Finish::Porcelain.motion().compression);
        assert_eq!(studio_lighting(true).rgb, studio_lighting(false).rgb);
        assert_eq!(
            studio_lighting(true).position,
            studio_lighting(false).position
        );
        assert_eq!(
            studio_lighting(true).key_radius,
            studio_lighting(false).key_radius
        );
        assert!(studio_lighting(true).key_lumens > studio_lighting(false).key_lumens);
    }
    #[test]
    fn flat_normal_is_neutral() {
        let n = normal_map(2, 2, &[0.; 4]);
        assert_eq!(&n[0..4], &[128, 128, 255, 255]);
        assert!(disc_relief(0.4, 1.) > disc_relief(0.4, 0.));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapFilter {
    Color,
    /// Readability-preserving albedo mips for engraved ink (encoded-space pigment average).
    EngravedColor,
    Normal,
    Linear,
}
pub fn mip_chain(w: usize, h: usize, base: Vec<u8>, filter: MapFilter) -> (Vec<u8>, u32) {
    assert_eq!(base.len(), w * h * 4);
    let mut chain = Vec::with_capacity(base.len() * 4 / 3 + 32);
    let mut prev = base;
    let (mut sw, mut sh) = (w, h);
    let mut count = 1;
    chain.extend_from_slice(&prev);
    while sw > 1 || sh > 1 {
        let dw = (sw / 2).max(1);
        let dh = (sh / 2).max(1);
        let mut next = vec![255u8; dw * dh * 4];
        for y in 0..dh {
            for x in 0..dw {
                let mut s = [0_f32; 4];
                let mut samples = 0.;
                let x0 = x * sw / dw;
                let x1 = ((x + 1) * sw / dw).max(x0 + 1);
                let y0 = y * sh / dh;
                let y1 = ((y + 1) * sh / dh).max(y0 + 1);
                for sy in y0..y1 {
                    for sx in x0..x1 {
                        let i = (sy * sw + sx) * 4;
                        for k in 0..4 {
                            let v = prev[i + k] as f32 / 255.;
                            s[k] += if k < 3 && filter == MapFilter::Color {
                                if v <= 0.04045 {
                                    v / 12.92
                                } else {
                                    ((v + 0.055) / 1.055).powf(2.4)
                                }
                            } else if k < 3 && filter == MapFilter::Normal {
                                v * 2. - 1.
                            } else {
                                v
                            };
                        }
                        samples += 1.;
                    }
                }
                for v in &mut s {
                    *v /= samples;
                }
                if filter == MapFilter::Normal {
                    let len = (s[0] * s[0] + s[1] * s[1] + s[2] * s[2]).sqrt().max(0.0001);
                    for v in &mut s[..3] {
                        *v = *v / len * 0.5 + 0.5;
                    }
                }
                if filter == MapFilter::Color {
                    for v in &mut s[..3] {
                        *v = if *v <= 0.0031308 {
                            *v * 12.92
                        } else {
                            1.055 * v.powf(1. / 2.4) - 0.055
                        };
                    }
                }
                let i = (y * dw + x) * 4;
                for k in 0..4 {
                    next[i + k] = (s[k].clamp(0., 1.) * 255.).round() as u8;
                }
            }
        }
        chain.extend_from_slice(&next);
        prev = next;
        sw = dw;
        sh = dh;
        count += 1;
    }
    (chain, count)
}
#[cfg(test)]
mod mip_tests {
    use super::*;
    #[test]
    fn normal_mips_remain_normalized() {
        let base = [128, 128, 255, 255].repeat(9);
        let (data, l) = mip_chain(3, 3, base, MapFilter::Normal);
        assert_eq!(l, 2);
        assert_eq!(data.len(), 40);
        assert_eq!(&data[36..], [128, 128, 255, 255]);
    }
    #[test]
    fn srgb_mips_average_light_not_encoded_bytes() {
        let (d, l) = mip_chain(
            2,
            1,
            vec![0, 0, 0, 255, 255, 255, 255, 255],
            MapFilter::Color,
        );
        assert_eq!(l, 2);
        assert!(d[8] > 180 && d[8] < 195);
        let (ink, _) = mip_chain(
            2,
            1,
            vec![0, 0, 0, 255, 255, 255, 255, 255],
            MapFilter::EngravedColor,
        );
        assert!(ink[8] >= 127 && ink[8] <= 129);
    }
}
