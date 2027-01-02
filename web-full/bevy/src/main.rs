// Optional Dịch Trận presentation only. No rules, Host, transport, private Cờ úp
// state, input commands or independent game authority in this crate.
use bevy::{
    asset::RenderAssetUsages,
    camera::ScalingMode,
    core_pipeline::tonemapping::Tonemapping,
    light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster},
    mesh::Indices,
    prelude::*,
    render::{
        Render, RenderApp, RenderPlugin, RenderSystems,
        error_handler::{RenderErrorHandler, RenderErrorPolicy},
        extract_resource::{ExtractResource, ExtractResourcePlugin},
        render_resource::{
            Extent3d, PipelineCache, PrimitiveTopology, TextureDimension, TextureFormat,
        },
        settings::{RenderCreation, WgpuSettings, WgpuSettingsPriority},
        view::Msaa,
    },
    window::WindowResolution,
    winit::{UpdateMode, WinitSettings},
};
use std::{
    cell::RefCell,
    f32::consts::PI,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};
const RED: [char; 7] = ['帥', '仕', '相', '傌', '俥', '炮', '兵'];
const BLACK: [char; 7] = ['將', '士', '象', '馬', '車', '砲', '卒'];
const PITCH_RADIUS: f32 = 0.44;
const ROOT_Y: f32 = 0.125;
const HEADER: usize = 18;
const PACK_LEN: usize = HEADER + 90 + 90 + 32;
static PRESENTED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static PULSE: AtomicU32 = AtomicU32::new(0);
thread_local! {static PENDING:RefCell<Option<Scene>>=const{RefCell::new(None)};}

#[derive(Clone, Debug, PartialEq)]
struct Scene {
    epoch: u32,
    w: f32,
    h: f32,
    touch: bool,
    flip: bool,
    day: bool,
    board: usize,
    piece: usize,
    selected: i32,
    focus: i32,
    checked: i32,
    from: i32,
    to: i32,
    motion: i32,
    reveal: bool,
    red_count: usize,
    black_count: usize,
    active: bool,
    cells: [i8; 90],
    legal: [u8; 90],
    captures: [i8; 32],
}
fn decode(d: &[i32]) -> Option<Scene> {
    if d.len() != PACK_LEN
        || d[0] <= 0
        || !(160..=1600).contains(&d[1])
        || !(160..=1600).contains(&d[2])
        || [3, 4, 5, 14, 17]
            .into_iter()
            .any(|i| !(0..=1).contains(&d[i]))
        || !(0..4).contains(&d[6])
        || !(0..4).contains(&d[7])
        || (8..=12).any(|i| !(-1..90).contains(&d[i]))
        || !(-1..=1000).contains(&d[13])
        || !(0..=16).contains(&d[15])
        || !(0..=16).contains(&d[16])
    {
        return None;
    }
    let mut cells = [0i8; 90];
    let mut legal = [0u8; 90];
    let mut captures = [0i8; 32];
    for (i, c) in cells.iter_mut().enumerate() {
        let v = d[HEADER + i];
        if !(-8..=8).contains(&v) {
            return None;
        }
        *c = v as i8;
    }
    for (i, c) in legal.iter_mut().enumerate() {
        let v = d[HEADER + 90 + i];
        if !(0..=2).contains(&v) {
            return None;
        }
        *c = v as u8;
    }
    for (i, c) in captures.iter_mut().enumerate() {
        let v = d[HEADER + 180 + i];
        if !(-8..=8).contains(&v) {
            return None;
        }
        *c = v as i8;
    }
    let (rc, bc) = (d[15] as usize, d[16] as usize);
    if cells.iter().filter(|&&x| x != 0).count() + rc + bc > 32
        || captures[..rc].iter().any(|&x| x >= 0)
        || captures[16..16 + bc].iter().any(|&x| x <= 0)
        || captures[rc..16].iter().any(|&x| x != 0)
        || captures[16 + bc..].iter().any(|&x| x != 0)
    {
        return None;
    }
    // Captured dark identities and board hidden discs are neutral +/-8. No
    // identity lookup or secret material is accepted by this interface.
    Some(Scene {
        epoch: d[0] as u32,
        w: d[1] as f32,
        h: d[2] as f32,
        touch: d[3] != 0,
        flip: d[4] != 0,
        day: d[5] != 0,
        board: d[6] as usize,
        piece: d[7] as usize,
        selected: d[8],
        focus: d[9],
        checked: d[10],
        from: d[11],
        to: d[12],
        motion: d[13],
        reveal: d[14] != 0,
        red_count: rc,
        black_count: bc,
        active: d[17] != 0,
        cells,
        legal,
        captures,
    })
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_submit(values: &[i32]) -> bool {
    let Some(scene) = decode(values) else {
        return false;
    };
    PENDING.with(|p| *p.borrow_mut() = Some(scene));
    true
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_presented() -> u32 {
    PRESENTED.load(Ordering::Relaxed)
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_failed() -> u32 {
    FAILED.load(Ordering::Relaxed)
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_pulse() -> u32 {
    PULSE.load(Ordering::Relaxed)
}

#[derive(Clone, Copy)]
struct Geo {
    pitch: f32,
    vertical: f32,
    origin: [f32; 2],
    w: f32,
    h: f32,
    touch: bool,
}
impl Geo {
    fn new(s: &Scene) -> Self {
        // Exactly mirrors dt_render + dt_render::BoardGeometry::fit_for_touch.
        let scale = (s.w / 760.).clamp(0.5, 1.5);
        let margin = 10. * scale;
        let aw = s.w - 2. * margin;
        let ah = s.h - 60. * scale - 3. * margin;
        let vertical = if s.touch { 0.91 } else { 0.79 };
        let pitch = (aw / 10.4).min(ah / if s.touch { 10.55 } else { 9.35 });
        Self {
            pitch,
            vertical,
            origin: [
                s.w / 2.,
                margin + ah / 2. - pitch * (9. * vertical + 0.65) / 2.,
            ],
            w: s.w,
            h: s.h,
            touch: s.touch,
        }
    }
    fn row_scale(self, row: f32) -> f32 {
        row_scale(self.touch, row)
    }
    fn camera_target(self) -> Vec3 {
        let board_center = self.origin[1] + 4.5 * self.pitch * self.vertical;
        Vec3::new(
            0.,
            0.,
            (self.h / 2. - board_center) / (self.pitch * self.vertical),
        )
    }
    fn pos(self, i: usize, flip: bool) -> Vec3 {
        let j = if flip { 89 - i } else { i };
        let r = (j / 9) as f32;
        Vec3::new(
            (j % 9) as f32 * self.row_scale(r) - 4. * self.row_scale(r),
            ROOT_Y,
            r - 4.5,
        )
    }
    fn expected(self, i: usize, flip: bool) -> Vec2 {
        let j = if flip { 89 - i } else { i };
        let r = (j / 9) as f32;
        Vec2::new(
            (self.origin[0] + (j % 9) as f32 * self.pitch * self.row_scale(r)
                - 4. * self.pitch * self.row_scale(r))
                / self.w,
            (self.origin[1] + r * self.pitch * self.vertical) / self.h,
        )
    }
    fn tray_z(self) -> f32 {
        // Same lower region reserved for captured pieces as the old renderer.
        let board_center = self.origin[1] + 4.5 * self.pitch * self.vertical;
        let scale = (self.w / 760.).clamp(0.5, 1.5);
        (self.h - 31. * scale - board_center) / (self.pitch * self.vertical)
    }
}
fn row_scale(touch: bool, r: f32) -> f32 {
    if touch {
        0.91 + (r + 0.67) * 0.009
    } else {
        0.76 + (r + 0.67) * 0.025
    }
}

#[derive(Resource, Default)]
struct Current(Option<Scene>);
#[derive(Resource, Clone, Default)]
struct Ack {
    epoch: u32,
    aligned: bool,
}
impl ExtractResource<RenderApp> for Ack {
    type Source = Self;
    fn extract_resource(source: &Self) -> Self {
        source.clone()
    }
}
#[derive(Component)]
struct BoardTop;
#[derive(Component)]
struct FrameWall;
#[derive(Component)]
struct KeyLight;
#[derive(Component)]
struct FillLight;
#[derive(Component)]
struct Slot(usize);
#[derive(Component)]
struct Face(usize);
#[derive(Component)]
struct Body(usize);
#[derive(Component)]
struct Footprint(usize);
#[derive(Component)]
struct Marker(usize);
#[derive(Component)]
struct Tray(usize);
#[derive(Resource)]
struct Palette {
    board: Vec<Handle<StandardMaterial>>,
    rim: Vec<Handle<StandardMaterial>>,
    trays: Vec<Handle<StandardMaterial>>,
    body: Vec<[Handle<StandardMaterial>; 2]>,
    faces: Vec<Vec<Handle<StandardMaterial>>>,
    top: [Handle<Mesh>; 2],
    wall: [Handle<Mesh>; 2],
    dot: Handle<Mesh>,
    ring: Handle<Mesh>,
    marks: [Handle<StandardMaterial>; 5],
}
fn main() {
    let mut settings = WgpuSettings::default();
    if cfg!(all(
        target_arch = "wasm32",
        feature = "webgl2",
        not(feature = "webgpu")
    )) {
        settings.priority = WgpuSettingsPriority::WebGL2;
    } else if cfg!(target_arch = "wasm32") {
        settings.priority = WgpuSettingsPriority::WebGPU;
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(settings)),
                ..default()
            })
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Dịch Trận · GPU thử nghiệm".into(),
                    resolution: WindowResolution::new(640, 640),
                    #[cfg(target_arch = "wasm32")]
                    canvas: Some("#dtBevyCanvas".into()),
                    #[cfg(target_arch = "wasm32")]
                    fit_canvas_to_parent: true,
                    ..default()
                }),
                ..default()
            }),
    )
    .insert_resource(ClearColor(Color::srgb(0.105, 0.075, 0.055)))
    .insert_resource(WinitSettings::continuous())
    .insert_resource(DirectionalLightShadowMap { size: 1024 })
    .insert_resource(GlobalAmbientLight {
        brightness: 160.,
        color: Color::srgb(1., 0.96, 0.91),
        ..default()
    })
    .insert_resource(RenderErrorHandler(|_, world, _| {
        FAILED.store(1, Ordering::Relaxed);
        world.write_message(AppExit::error());
        RenderErrorPolicy::StopRendering
    }))
    .init_resource::<Current>()
    .init_resource::<Ack>()
    .add_plugins(ExtractResourcePlugin::<Ack>::default())
    .add_systems(Startup, setup)
    .add_systems(Update, update_scene)
    .add_systems(
        PostUpdate,
        verify_projection.after(bevy::transform::TransformSystems::Propagate),
    );
    app.sub_app_mut(RenderApp)
        .add_systems(Render, acknowledge.in_set(RenderSystems::Cleanup));
    app.run();
}
fn acknowledge(ack: Res<Ack>, pipelines: Res<PipelineCache>) {
    PULSE.fetch_add(1, Ordering::Relaxed);
    if ack.aligned
        && ack.epoch > 0
        && pipelines.waiting_pipelines().next().is_none()
        && FAILED.load(Ordering::Relaxed) == 0
    {
        PRESENTED.store(ack.epoch, Ordering::Relaxed);
    }
}
fn verify_projection(
    state: Res<Current>,
    cam: Query<(&Camera, &GlobalTransform)>,
    mut ack: ResMut<Ack>,
) {
    let Some(s) = state.0.as_ref() else { return };
    if !s.active {
        ack.aligned = false;
        return;
    }
    let Ok((c, t)) = cam.single() else { return };
    let Some(size) = c.logical_viewport_size() else {
        return;
    };
    if size.x < 100. || size.y < 100. {
        ack.aligned = false;
        return;
    }
    let g = Geo::new(s);
    let mut max_error: f32 = 0.;
    for i in [0, 8, 40, 49, 81, 89] {
        let Some(p) = c.world_to_viewport(t, g.pos(i, s.flip).with_y(0.)).ok() else {
            ack.aligned = false;
            return;
        };
        let expected = g.expected(i, s.flip);
        max_error = max_error.max((p / size - expected).abs().max_element());
    }
    let ok = max_error < 0.006;
    if ack.epoch != s.epoch || ack.aligned != ok {
        ack.epoch = s.epoch;
        ack.aligned = ok;
    }
}

include!("helpers.rs");

fn noise(x: f32, seed: u32) -> f32 {
    let hash = |i: i32| {
        let mut k = (i as u32).wrapping_mul(0x9e37_79b9) ^ seed;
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
fn grain(u: f32, v: f32) -> f32 {
    // Albedo only: transfer the user's existing seeded cathedral-grain
    // model without its baked lamp; Bevy supplies dynamic lighting.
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
const TEX: usize = 768;
fn board_tex(kind: usize, font: &fontdue::Font) -> Vec<u8> {
    let n = TEX;
    let mut out = vec![255u8; n * n * 4];
    let (base, rim, ink) = match kind {
        0 => ([190, 128, 66], [55, 22, 10], [32, 15, 7]),
        1 => ([48, 28, 23], [27, 15, 15], [211, 173, 99]),
        2 => ([211, 192, 154], [150, 118, 84], [62, 39, 29]),
        _ => ([97, 53, 33], [53, 26, 19], [222, 191, 137]),
    };
    for y in 0..n {
        for x in 0..n {
            let u = x as f32 / (n - 1) as f32;
            let v = y as f32 / (n - 1) as f32;
            let f = u * 9.7 - 0.85;
            let r = v * 10.7 - 0.85;
            let edge = u.min(1. - u).min(v.min(1. - v));
            let g = match kind {
                0 | 3 => grain(u, v),
                1 => noise(u * 17. + v * 8., 90) * 1.8,
                2 => noise(u * 190. + v * 11., 10) * 2.5 + noise(v * 170. + u * 17., 80) * 1.8,
                _ => 0.,
            };
            let mut c = if edge < 0.038 { rim } else { base };
            // Thin outer bevel, inset satin lacquer line and joinery shadow.
            // Grid and intersection coordinates remain identical.
            if edge < 0.012 {
                for v in &mut c {
                    *v = tint(*v, 12. * (1. - edge / 0.012));
                }
            } else if edge < 0.021 {
                for v in &mut c {
                    *v = tint(*v, -10.);
                }
            } else if (0.032..0.035).contains(&edge) {
                for v in &mut c {
                    *v = tint(*v, 22.);
                }
            }
            if edge > 0.037 && edge < 0.041 {
                c = if kind == 3 {
                    [177, 191, 171]
                } else {
                    [169, 111, 53]
                };
            }
            let h =
                (0. ..=8.).contains(&f) && (r - r.round()).abs() < 0.026 && (0. ..=9.).contains(&r);
            let vline = (0. ..=9.).contains(&r)
                && (f - f.round()).abs() < 0.026
                && (0. ..=8.).contains(&f)
                && (!(4.02..4.98).contains(&r) || f < 0.03 || f > 7.97);
            let palace = (3. ..=5.).contains(&f)
                && [0., 7.].iter().any(|z| {
                    r >= *z
                        && r <= *z + 2.
                        && ((f - 3. - (r - *z)).abs() < 0.032
                            || ((5. - f) - (r - *z)).abs() < 0.032)
                });
            if h || vline || palace {
                c = ink;
            }
            let p = (y * n + x) * 4;
            for i in 0..3 {
                out[p + i] = tint(c[i], g * [1., 0.88, 0.63][i]);
            }
        }
    }
    for (ch, u) in [('楚', 0.255), ('河', 0.365), ('漢', 0.635), ('界', 0.745)] {
        let (m, a) = font.rasterize(ch, 55.);
        let x0 = (n as f32 * u) as usize - m.width / 2;
        let y0 = n / 2 - m.height / 2;
        for y in 0..m.height {
            for x in 0..m.width {
                let p = ((y + y0) * n + x + x0) * 4;
                let cov = a[y * m.width + x] as f32 / 255.;
                for i in 0..3 {
                    out[p + i] = (out[p + i] as f32 * (1. - cov) + ink[i] as f32 * cov) as u8;
                }
            }
        }
    }
    out
}
fn top_mesh(touch: bool) -> Mesh {
    // Warped grid interpolates the exact screen projection of BoardGeometry.
    // Grid/rivers/wood are one cached albedo texture, not 40 draw entities.
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut u = Vec::new();
    let mut idx = Vec::new();
    let steps = 32usize;
    for j in 0..=steps {
        let v = j as f32 / steps as f32;
        let r = v * 10.7 - 0.85;
        let t = row_scale(touch, r);
        for i in 0..=steps {
            let a = i as f32 / steps as f32;
            let f = a * 9.7 - 0.85;
            p.push([(f - 4.) * t, 0., r - 4.5]);
            n.push([0., 1., 0.]);
            u.push([a, v]);
            if j < steps && i < steps {
                let k = (j * (steps + 1) + i) as u32;
                let b = k + (steps + 1) as u32;
                idx.extend([k, b, k + 1, k + 1, b, b + 1]);
            }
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
fn wall_mesh(touch: bool) -> Mesh {
    let r0 = -0.85;
    let r1 = 9.85;
    let a = 4.85 * row_scale(touch, r0);
    let b = 4.85 * row_scale(touch, r1);
    let corners = [
        Vec3::new(-a, 0., r0 - 4.5),
        Vec3::new(-b, 0., r1 - 4.5),
        Vec3::new(b, 0., r1 - 4.5),
        Vec3::new(a, 0., r0 - 4.5),
    ];
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut u = Vec::new();
    let mut id = Vec::new();
    for i in 0..4 {
        let x = corners[i];
        let y = corners[(i + 1) % 4];
        let v = y - x;
        let normal = Vec3::new(-v.z, 0., v.x).normalize();
        let o = p.len() as u32;
        for (pos, uv) in [
            (x, [0., 0.]),
            (x - Vec3::Y * 0.29, [0., 1.]),
            (y, [1., 0.]),
            (y - Vec3::Y * 0.29, [1., 1.]),
        ] {
            p.push(pos.to_array());
            n.push(normal.to_array());
            u.push(uv);
        }
        id.extend([o, o + 1, o + 2, o + 2, o + 1, o + 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, n)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, u)
    .with_inserted_indices(Indices::U32(id))
}
fn ring_mesh() -> Mesh {
    let mut p = Vec::new();
    let mut n = Vec::new();
    let mut uv = Vec::new();
    let mut ix = Vec::new();
    for i in 0..=64 {
        let a = i as f32 / 64. * PI * 2.;
        for r in [0.45, 0.50] {
            p.push([a.cos() * r, 0., a.sin() * r]);
            n.push([0., 1., 0.]);
            uv.push([0., 0.]);
        }
        if i < 64 {
            let k = (i * 2) as u32;
            ix.extend([k, k + 2, k + 1, k + 1, k + 2, k + 3]);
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
fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    commands.spawn((
        Camera3d::default(),
        Tonemapping::ReinhardLuminance,
        Msaa::Off,
        Camera {
            is_active: true,
            ..default()
        },
        Projection::from(OrthographicProjection {
            scaling_mode: ScalingMode::FixedVertical {
                viewport_height: 12.,
            },
            ..OrthographicProjection::default_3d()
        }),
        Transform::from_xyz(0., 15., 8.).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    commands.spawn((
        KeyLight,
        DirectionalLight {
            illuminance: 6500.,
            shadow_maps_enabled: true,
            color: Color::srgb(1., 0.95, 0.86),
            ..default()
        },
        Transform::from_xyz(-4., 9., -3.).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            num_cascades: 1,
            maximum_distance: 28.,
            ..default()
        }
        .build(),
    ));
    commands.spawn((
        FillLight,
        PointLight {
            intensity: 65_000.,
            color: Color::srgb(0.85, 0.93, 1.),
            shadow_maps_enabled: false,
            ..default()
        },
        Transform::from_xyz(5., 5., 3.),
    ));
    let font = fontdue::Font::from_bytes(
        include_bytes!("../assets/DichTranHanKai-Bold.ttf").as_slice(),
        fontdue::FontSettings::default(),
    )
    .expect("pinned Han glyph");
    let mut board = Vec::new();
    let mut rim = Vec::new();
    let mut trays = Vec::new();
    let mut body = Vec::new();
    let mut faces = Vec::new();
    for k in 0..4 {
        let t = tex(&mut images, TEX as u32, TEX as u32, board_tex(k, &font));
        board.push(mats.add(StandardMaterial {
            base_color_texture: Some(t),
            perceptual_roughness: [0.57, 0.24, 0.96, 0.36][k],
            ..default()
        }));
        rim.push(mats.add(StandardMaterial {
            base_color: rgb([[41, 18, 8], [16, 7, 5], [103, 72, 41], [32, 10, 6]][k]),
            perceptual_roughness: [0.66, 0.34, 0.93, 0.42][k],
            ..default()
        }));
        let tray_t = tex(&mut images, 256, 256, tray_texture(k));
        trays.push(mats.add(StandardMaterial {
            base_color_texture: Some(tray_t),
            perceptual_roughness: [0.68, 0.38, 0.94, 0.58][k],
            ..default()
        }));
        body.push([1, -1].map(|s| {
            let (c, rough, metal) = style(k, s);
            mats.add(StandardMaterial {
                base_color: rgb(c),
                perceptual_roughness: rough,
                metallic: metal,
                ..default()
            })
        }));
        let mut row = Vec::new();
        for code in -8i8..=8 {
            let t = tex(&mut images, 192, 192, face_texture(code, k, &font));
            let (_, rough, metal) = style(k, code);
            row.push(mats.add(StandardMaterial {
                base_color_texture: Some(t),
                metallic: metal * 0.4,
                perceptual_roughness: rough,
                ..default()
            }));
        }
        faces.push(row);
    }
    let top = [meshes.add(top_mesh(false)), meshes.add(top_mesh(true))];
    let walls = [meshes.add(wall_mesh(false)), meshes.add(wall_mesh(true))];
    commands.spawn((
        BoardTop,
        Mesh3d(top[0].clone()),
        MeshMaterial3d(board[0].clone()),
        Transform::default(),
    ));
    commands.spawn((
        FrameWall,
        Mesh3d(walls[0].clone()),
        MeshMaterial3d(rim[0].clone()),
        Transform::default(),
    ));
    let tray = meshes.add(Cuboid::new(4.4, 0.09, 1.12));
    for i in 0..2 {
        commands.spawn((
            Tray(i),
            Mesh3d(tray.clone()),
            MeshMaterial3d(trays[0].clone()),
            Transform::default(),
        ));
    }
    let shadow = tex(&mut images, 64, 64, shadow_texture());
    let shadow_mat = mats.add(StandardMaterial {
        base_color_texture: Some(shadow),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    let shadow_mesh = meshes.add(Plane3d::default().mesh().size(1.14, 1.14));
    let disk = meshes.add(disc());
    let face = meshes.add(Circle::new(PITCH_RADIUS * 0.87).mesh().resolution(64));
    for i in 0..32 {
        commands.spawn((
            Footprint(i),
            Mesh3d(shadow_mesh.clone()),
            MeshMaterial3d(shadow_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
        commands
            .spawn((Slot(i), Transform::default(), Visibility::Hidden))
            .with_children(|p| {
                p.spawn((
                    Body(i),
                    Mesh3d(disk.clone()),
                    MeshMaterial3d(body[0][0].clone()),
                    Transform::default(),
                ));
                p.spawn((
                    Face(i),
                    Mesh3d(face.clone()),
                    MeshMaterial3d(faces[0][code_idx(8)].clone()),
                    Transform::from_xyz(0., 0.121, 0.)
                        .with_rotation(Quat::from_rotation_x(-PI / 2.)),
                ));
            });
    }
    let dot = meshes.add(Circle::new(0.095).mesh().resolution(24));
    let ring = meshes.add(ring_mesh());
    let marks = [
        [196, 150, 69],
        [33, 110, 84],
        [184, 54, 35],
        [226, 205, 126],
        [63, 111, 164],
    ]
    .map(|c| {
        mats.add(StandardMaterial {
            base_color: rgb(c),
            unlit: true,
            ..default()
        })
    });
    for i in 0..90 {
        commands.spawn((
            Marker(i),
            Mesh3d(ring.clone()),
            MeshMaterial3d(marks[0].clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
    }
    commands.insert_resource(Palette {
        board,
        rim,
        trays,
        body,
        faces,
        top,
        wall: walls,
        dot,
        ring,
        marks,
    });
    info!("DT_BEVY_BOARD_SETUP no fixture, waits for validated projection");
}
#[derive(Clone, Copy)]
struct Pose {
    code: i8,
    pos: Vec3,
    scale: Vec3,
    rotation: Quat,
    tray: bool,
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn display(s: &Scene, g: Geo) -> Vec<Pose> {
    let mut poses = Vec::new();
    let motions = [
        (60., 140., 60., 0.34),
        (50., 130., 50., 0.38),
        (65., 140., 65., 0.30),
        (70., 145., 70., 0.25),
    ];
    for (i, &c) in s.cells.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let mut p = g.pos(i, s.flip);
        let row = if s.flip { (89 - i) / 9 } else { i / 9 };
        let mut scale = Vec3::new(g.row_scale(row as f32), 1., 1.);
        let mut code = c;
        let mut rot = Quat::IDENTITY;
        if s.motion >= 0 && s.to == i as i32 && s.from >= 0 {
            let (lift, travel, settle, height) = motions[s.piece];
            let ms = s.motion as f32;
            let (u, h) = if ms < lift {
                (0., height * smooth(ms / lift))
            } else if ms < lift + travel {
                (smooth((ms - lift) / travel), height)
            } else {
                (1., height * (1. - smooth((ms - lift - travel) / settle)))
            };
            p = g.pos(s.from as usize, s.flip).lerp(p, u);
            p.y += h;
            if s.reveal {
                let t = (ms / (lift + travel + settle)).clamp(0., 1.);
                if t < 0.5 {
                    code = 8 * c.signum();
                    rot = Quat::from_rotation_x(PI * smooth(t));
                } else {
                    rot = Quat::from_rotation_x(-PI * (1. - smooth(t)));
                }
                p.y += 0.44 * rot.to_euler(EulerRot::XYZ).0.sin().abs();
            }
            let origin_row = if s.flip {
                (89 - s.from as usize) / 9
            } else {
                s.from as usize / 9
            };
            scale.x = g.row_scale(origin_row as f32) * (1. - u) + scale.x * u;
        } else if s.selected == i as i32 {
            p.y += 0.075;
        }
        poses.push(Pose {
            code,
            pos: p,
            scale,
            rotation: rot,
            tray: false,
        });
    }
    for (side, count) in [s.red_count, s.black_count].into_iter().enumerate() {
        for j in 0..count {
            let code = s.captures[side * 16 + j];
            let x = if side == 0 { -2.32 } else { 2.32 };
            let p = Vec3::new(
                x + (j % 8) as f32 * 0.47 - 1.645,
                0.13,
                g.tray_z() + (j / 8) as f32 * 0.40 - 0.20,
            );
            poses.push(Pose {
                code,
                pos: p,
                scale: Vec3::splat(0.43),
                rotation: Quat::IDENTITY,
                tray: true,
            });
        }
    }
    poses
}
fn update_scene(
    mut current: ResMut<Current>,
    mut loop_settings: ResMut<WinitSettings>,
    pal: Option<Res<Palette>>,
    mut amb: ResMut<GlobalAmbientLight>,
    mut key_light: Query<&mut DirectionalLight, With<KeyLight>>,
    mut fill_light: Query<&mut PointLight, With<FillLight>>,
    mut q: ParamSet<(
        Query<(&mut Camera, &mut Projection, &mut Transform)>,
        Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>), With<BoardTop>>,
        Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>), With<FrameWall>>,
        Query<(&Tray, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
        Query<(&Slot, &mut Transform, &mut Visibility)>,
        Query<
            (
                Option<&Body>,
                Option<&Face>,
                &mut MeshMaterial3d<StandardMaterial>,
            ),
            Or<(With<Body>, With<Face>)>,
        >,
        Query<(&Footprint, &mut Transform, &mut Visibility)>,
        Query<(
            &Marker,
            &mut Transform,
            &mut Visibility,
            &mut Mesh3d,
            &mut MeshMaterial3d<StandardMaterial>,
        )>,
    )>,
) {
    let Some(pal) = pal else { return };
    let Some(scene) = PENDING.with(|v| v.borrow_mut().take()) else {
        return;
    };
    let old = current.0.replace(scene.clone());
    let s = &scene;
    if old.as_ref() == Some(s) {
        return;
    }
    let g = Geo::new(s);
    if let Ok((mut c, mut p, mut t)) = q.p0().single_mut() {
        c.is_active = true;
        if old
            .as_ref()
            .is_none_or(|o| o.w != s.w || o.h != s.h || o.touch != s.touch)
        {
            let target = g.camera_target();
            let angle = g.vertical.acos();
            *t = Transform::from_translation(
                target + Vec3::new(0., angle.cos() * 19., angle.sin() * 19.),
            )
            .looking_at(target, Vec3::Y);
            *p = Projection::from(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: g.h / g.pitch,
                },
                ..OrthographicProjection::default_3d()
            });
        }
    }
    if old.as_ref().is_none_or(|o| o.active != s.active) {
        // Leave the surface configured; suspend rendering activity rather than
        // destroying the device. The next authorized scene wakes it within 0.5s.
        *loop_settings = if s.active {
            WinitSettings::continuous()
        } else {
            let idle = UpdateMode::reactive_low_power(Duration::from_millis(500));
            WinitSettings {
                focused_mode: idle,
                unfocused_mode: idle,
            }
        };
    }
    if !s.active {
        return;
    }
    if old.as_ref().is_none_or(|o| o.day != s.day) {
        if let Ok(mut l) = key_light.single_mut() {
            l.illuminance = if s.day { 6500. } else { 3500. };
            l.color = if s.day {
                Color::srgb(1., 0.95, 0.86)
            } else {
                Color::srgb(0.90, 0.93, 1.)
            };
        }
        if let Ok(mut l) = fill_light.single_mut() {
            l.intensity = if s.day { 65000. } else { 30000. };
        }
        amb.brightness = if s.day { 160. } else { 105. };
    }
    if old
        .as_ref()
        .is_none_or(|o| o.board != s.board || o.touch != s.touch)
    {
        if let Ok((mut mesh, mut mat)) = q.p1().single_mut() {
            mesh.0 = pal.top[s.touch as usize].clone();
            mat.0 = pal.board[s.board].clone();
        }
        if let Ok((mut mesh, mut mat)) = q.p2().single_mut() {
            mesh.0 = pal.wall[s.touch as usize].clone();
            mat.0 = pal.rim[s.board].clone();
        }
    }
    for (tray, mut t, mut m) in &mut q.p3() {
        t.translation = Vec3::new(if tray.0 == 0 { -2.32 } else { 2.32 }, -0.06, g.tray_z());
        if m.0 != pal.trays[s.board] {
            m.0 = pal.trays[s.board].clone();
        }
    }
    let poses = display(s, g);
    for (slot, mut t, mut v) in &mut q.p4() {
        if let Some(p) = poses.get(slot.0) {
            *v = Visibility::Visible;
            *t = Transform::from_translation(p.pos)
                .with_rotation(p.rotation)
                .with_scale(p.scale);
        } else {
            *v = Visibility::Hidden;
        }
    }
    for (body, face, mut m) in &mut q.p5() {
        if let Some(body) = body {
            if let Some(p) = poses.get(body.0) {
                let mat = &pal.body[s.piece][if p.code > 0 { 0 } else { 1 }];
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
            }
        } else if let Some(face) = face {
            if let Some(p) = poses.get(face.0) {
                let mat = &pal.faces[s.piece][code_idx(p.code)];
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
            }
        }
    }
    for (sh, mut t, mut v) in &mut q.p6() {
        if let Some(p) = poses.get(sh.0) {
            *v = Visibility::Visible;
            let spread = 1. + (p.pos.y - ROOT_Y).max(0.) * 0.23;
            *t = Transform::from_xyz(
                p.pos.x + 0.035,
                if p.tray { -0.011 } else { 0.006 },
                p.pos.z + 0.035,
            )
            .with_scale(Vec3::new(p.scale.x * spread, 1., p.scale.z * spread));
        } else {
            *v = Visibility::Hidden;
        }
    }
    for (mark, mut t, mut v, mut mesh, mut m) in &mut q.p7() {
        let i = mark.0;
        let index = i as i32;
        let p = g.pos(i, s.flip);
        let chosen = if index == s.checked {
            Some((2, false))
        } else if index == s.selected {
            Some((0, false))
        } else if index == s.focus {
            Some((4, false))
        } else if s.legal[i] != 0 {
            Some((1, s.legal[i] == 1))
        } else if index == s.from || index == s.to {
            Some((3, false))
        } else {
            None
        };
        if let Some((c, dot)) = chosen {
            *v = Visibility::Visible;
            *t = Transform::from_xyz(p.x, 0.016, p.z)
                .with_rotation(if dot {
                    Quat::from_rotation_x(-PI / 2.)
                } else {
                    Quat::IDENTITY
                })
                .with_scale(Vec3::new(
                    g.row_scale(if s.flip {
                        ((89 - i) / 9) as f32
                    } else {
                        (i / 9) as f32
                    }),
                    1.,
                    1.,
                ));
            mesh.0 = if dot {
                pal.dot.clone()
            } else {
                pal.ring.clone()
            };
            m.0 = pal.marks[c].clone();
        } else {
            *v = Visibility::Hidden;
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn datum() -> Vec<i32> {
        let mut d = vec![0; PACK_LEN];
        d[0] = 1;
        d[1] = 640;
        d[2] = 680;
        for v in &mut d[8..=13] {
            *v = -1;
        }
        d[17] = 1;
        d
    }
    #[test]
    fn strict_public() {
        let mut d = datum();
        d[HEADER] = 8;
        assert!(decode(&d).is_some());
        d[HEADER] = 9;
        assert!(decode(&d).is_none());
        d[HEADER] = 0;
        d[HEADER + 180] = -7;
        assert!(decode(&d).is_none());
        d[15] = 1;
        assert!(decode(&d).is_some());
    }
    #[test]
    fn board_geometry_both_sides() {
        let d = decode(&datum()).unwrap();
        let g = Geo::new(&d);
        assert!(g.expected(0, false).x < g.expected(89, false).x);
        assert_eq!(g.expected(0, true), g.expected(89, false));
        assert!(g.pitch > 4.);
    }
}
