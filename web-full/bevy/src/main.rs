// Optional Dịch Trận presentation only. No rules, Host, transport, private Cờ úp
// state, input commands or independent game authority in this crate.
use bevy::{
    anti_alias::fxaa::{Fxaa, Sensitivity},
    asset::RenderAssetUsages,
    camera::ScalingMode,
    core_pipeline::tonemapping::{DebandDither, Tonemapping},
    light::NotShadowCaster,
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
    window::{RequestRedraw, WindowResolution},
    winit::{EventLoopProxyWrapper, UpdateMode, WinitSettings, WinitUserEvent},
};
use std::{
    cell::RefCell,
    f32::consts::PI,
    sync::atomic::{AtomicU32, Ordering},
    time::Duration,
};
mod board_art;
mod glyph_geometry;
#[allow(dead_code)]
mod heritage_porcelain;
mod material_probe;
mod materials;
mod piece_art;
mod resize_reactor;
mod tile_cache;
mod visual_contract;
use materials::Finish;
use visual_contract as visual;
const RED: [char; 7] = ['帥', '仕', '相', '傌', '俥', '炮', '兵'];
const BLACK: [char; 7] = ['將', '士', '象', '馬', '車', '砲', '卒'];
const HEADER: usize = 18;
const PACK_LEN: usize = HEADER + 90 + 90 + 32;
static PRESENTED: AtomicU32 = AtomicU32::new(0);
static FAILED: AtomicU32 = AtomicU32::new(0);
static PULSE: AtomicU32 = AtomicU32::new(0);
static ACK_MS: AtomicU32 = AtomicU32::new(0);
#[cfg(target_arch = "wasm32")]
static UPDATE_START_MS: AtomicU32 = AtomicU32::new(0);
static LAST_SUBMIT: AtomicU32 = AtomicU32::new(0);
#[cfg(target_arch = "wasm32")]
thread_local! {
    // Numeric geometry only for diagnosing the optional renderer in browser
    // acceptance. Never reads pieces, rules, players or captures.
    static RESIZE_DIAG: RefCell<[u32; 10]> = const { RefCell::new([0; 10]) };
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_resize_diag() -> Vec<u32> {
    RESIZE_DIAG.with(|d| d.borrow().to_vec())
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_wake_diag() -> Vec<u32> {
    WAKE_LATCH.with(|l| {
        let mut d = l.borrow().diagnostics().to_vec();
        d.extend(bevy::winit::demand_event_timing());
        d.push(UPDATE_START_MS.load(Ordering::Relaxed));
        d.extend(material_probe::diagnostics());
        d
    })
}

thread_local! {
    static PENDING:RefCell<Option<Scene>>=const{RefCell::new(None)};
    // Winit user events wake a genuinely sleeping web event loop. Store a
    // closure over the cloned event-loop proxy, not a World or leaked app.
    static WAKE:RefCell<Option<Box<dyn Fn() -> bool>>>=const{RefCell::new(None)};
    #[cfg(target_arch = "wasm32")]
    static WAKE_LATCH:RefCell<resize_reactor::WakeLatch>=RefCell::new(resize_reactor::WakeLatch::default());
}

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
    let previous = LAST_SUBMIT.fetch_max(scene.epoch, Ordering::Relaxed);
    if scene.epoch <= previous {
        return false;
    }
    PENDING.with(|p| *p.borrow_mut() = Some(scene));
    // Prior to Startup, the initial lifecycle update will consume this.
    // Once registered, a failed proxy wake is an explicit submission error.
    WAKE.with(|w| {
        w.borrow()
            .as_ref()
            .is_none_or(|wake| WAKE_LATCH.with(|l| l.borrow_mut().request(wake)))
    })
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_cache_state(epoch: u32) -> u32 {
    tile_cache::quality_state(epoch)
}
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_cache_stats() -> Vec<u32> {
    tile_cache::stats()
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
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_ack_ms() -> u32 {
    ACK_MS.load(Ordering::Relaxed)
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn dt_bevy_material_layer_version() -> u32 {
    2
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
            0.,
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
    fn from_screen(self, p: [f32; 2]) -> Vec3 {
        let center = self.origin[1] + 4.5 * self.pitch * self.vertical;
        Vec3::new(
            (p[0] - self.w / 2.) / self.pitch,
            0.,
            (p[1] - center) / (self.pitch * self.vertical),
        )
    }
    fn tray(self, side: usize) -> visual::TrayRect {
        visual::tray_rect(self.w, self.h, side)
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
struct MainBoardCamera;
#[derive(Component)]
struct BoardTop;
#[derive(Component)]
struct FrameWall;
#[derive(Component)]
struct KeyLight;
#[derive(Component)]
struct TableFootprint;
#[derive(Component)]
struct CaseFoot(usize);
#[derive(Component)]
struct Slot(usize);
#[derive(Component)]
struct Face(usize);
#[derive(Component)]
struct Ink(usize);
#[derive(Component)]
struct GlyphEdge(usize);
#[derive(Component)]
struct GlyphContact(usize);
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
    shadows: [Handle<StandardMaterial>; 4],
    heritage_shadows: [Handle<StandardMaterial>; 4],
    discs: [Handle<Mesh>; 2],
    body: Vec<[Handle<StandardMaterial>; 2]>,
    faces: Vec<Vec<Handle<StandardMaterial>>>,
    inks: Vec<Vec<Handle<StandardMaterial>>>,
    edges: Vec<Vec<Handle<StandardMaterial>>>,
    face_meshes: [Handle<Mesh>; 2],
    glyph_caps: Vec<Handle<Mesh>>,
    ceramic_glyph_caps: Vec<Handle<Mesh>>,
    glyph_edges: Vec<Handle<Mesh>>,
    ceramic_glyph_edges: Vec<Handle<Mesh>>,
    glyph_contacts: Vec<Handle<StandardMaterial>>,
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
    .add_plugins(MaterialPlugin::<tile_cache::TileResolveMaterial>::default())
    .insert_resource(ClearColor(Color::NONE))
    .insert_resource(reactor(Duration::MAX, true))
    .insert_resource(GlobalAmbientLight {
        brightness: materials::studio_lighting(false).ambient,
        color: Color::WHITE,
        ..default()
    })
    .insert_resource(RenderErrorHandler(|_, world, _| {
        FAILED.store(1, Ordering::Relaxed);
        world.write_message(AppExit::error());
        RenderErrorPolicy::StopRendering
    }))
    .init_resource::<Current>()
    .init_resource::<material_probe::ProbeState>()
    .init_resource::<material_probe::ProbeProof>()
    .add_plugins(ExtractResourcePlugin::<material_probe::ProbeProof>::default())
    .init_resource::<tile_cache::CacheState>()
    .init_resource::<tile_cache::RenderProof>()
    .add_plugins(ExtractResourcePlugin::<tile_cache::RenderProof>::default())
    .init_resource::<Ack>()
    .add_plugins(ExtractResourcePlugin::<Ack>::default())
    .add_systems(Startup, setup)
    .add_systems(
        Update,
        (
            update_scene,
            material_probe::update_probe,
            tile_cache::update_cache,
            update_table_footprint,
            maintain_reactor,
        )
            .chain(),
    )
    .add_systems(
        PostUpdate,
        verify_projection.after(bevy::transform::TransformSystems::Propagate),
    );
    tile_cache::register_shader(&mut app);
    app.sub_app_mut(RenderApp).add_systems(
        Render,
        (
            material_probe::ack_probe,
            acknowledge,
            tile_cache::ack_cache,
        )
            .chain()
            .in_set(RenderSystems::Cleanup),
    );
    app.run();
}
fn acknowledge(ack: Res<Ack>, pipelines: Res<PipelineCache>) {
    PULSE.fetch_add(1, Ordering::Relaxed);
    if ack.aligned
        && material_probe::allows_core_ack()
        && ack.epoch > 0
        && pipelines.waiting_pipelines().next().is_none()
        && FAILED.load(Ordering::Relaxed) == 0
    {
        if ack.epoch > PRESENTED.load(Ordering::Relaxed) {
            #[cfg(target_arch = "wasm32")]
            ACK_MS.store(
                web_sys::window()
                    .and_then(|w| w.performance())
                    .map(|p| p.now().ceil() as u32)
                    .unwrap_or(0),
                Ordering::Relaxed,
            );
            PRESENTED.fetch_max(ack.epoch, Ordering::Relaxed);
        }
    }
}
/// Only authorized scene submissions wake a settled board. The render
/// pipeline can poll while an epoch is awaiting pipelines/geometry. Once
/// acknowledged, wait indefinitely; no idle render or fake refresh rate.
/// Resize/settings are submitted by the existing authoritative web projection.
fn reactor(wait: Duration, react_to_window_events: bool) -> WinitSettings {
    let mode = UpdateMode::Reactive {
        wait,
        react_to_device_events: false,
        react_to_user_events: true,
        react_to_window_events,
    };
    WinitSettings {
        focused_mode: mode,
        unfocused_mode: mode,
    }
}
fn maintain_reactor(
    state: Res<Current>,
    mut cfg: ResMut<WinitSettings>,
    now: Res<Time<Real>>,
    windows: Query<&Window>,
    mut resize: Local<resize_reactor::ResizePoll>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    let pending = state
        .0
        .as_ref()
        .is_some_and(|s| s.active && s.epoch > PRESENTED.load(Ordering::Relaxed));
    // Inactive resize epochs carry the desired physical extent. Web Winit
    // can consume that epoch before its independent ResizeObserver callback.
    // Keep its reactor awake only while the requested extent is mismatched,
    // for the original bounded preparation interval, never while settled.
    let requested = state
        .0
        .as_ref()
        .filter(|s| !s.active)
        .map(|s| (s.w as u32, s.h as u32));
    let physical = windows.single().ok().map(|w| {
        (
            w.resolution.physical_width(),
            w.resolution.physical_height(),
        )
    });
    let resizing = resize.waiting(requested, physical, now.elapsed());
    // Real update-driven redraw only. Repeated web Winit timers can
    // cancel a queued delayed RAF before it ever runs.
    let wake = pending || tile_cache::quality_pending();
    let (wait, react, next) = resize_reactor::reactor_plan(wake, resizing);
    if next {
        redraw.write(RequestRedraw);
    }
    let target = reactor(wait, react);
    if cfg.focused_mode != target.focused_mode || cfg.unfocused_mode != target.unfocused_mode {
        *cfg = target;
    }
}
fn verify_projection(
    state: Res<Current>,
    cam: Query<(&Camera, &GlobalTransform), With<MainBoardCamera>>,
    mut ack: ResMut<Ack>,
    #[cfg(target_arch = "wasm32")] windows: Query<&Window>,
    #[cfg(target_arch = "wasm32")] mut resized: MessageReader<bevy::window::WindowResized>,
) {
    #[cfg(target_arch = "wasm32")]
    RESIZE_DIAG.with(|d| {
        let mut d = d.borrow_mut();
        // Updates, physical Window dimensions, consumed scene epoch/size,
        // active bit, actual Winit resize count, camera physical viewport.
        d[0] = d[0].saturating_add(1);
        if let Ok(w) = windows.single() {
            d[1] = w.resolution.physical_width();
            d[2] = w.resolution.physical_height();
        }
        if let Some(s) = &state.0 {
            d[3] = s.epoch;
            d[4] = s.w as u32;
            d[5] = s.h as u32;
            d[6] = u32::from(s.active);
        }
        d[7] = d[7].saturating_add(resized.read().count() as u32);
        if let Ok((c, _)) = cam.single() {
            if let Some(v) = c.physical_viewport_size() {
                d[8] = v.x;
                d[9] = v.y;
            }
        }
    });
    let Some(s) = state.0.as_ref() else { return };
    if !s.active {
        ack.aligned = false;
        return;
    }
    let Ok((c, t)) = cam.single() else { return };
    // The authoritative raster pixel budget is also the GPU surface
    // budget. Normalized grid alignment alone would accept a blurry,
    // undersized DPR backing. A mismatched surface cannot acknowledge.
    if c.physical_viewport_size() != Some(UVec2::new(s.w as u32, s.h as u32)) {
        ack.aligned = false;
        return;
    }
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

fn raw_glyph_mesh(raw: glyph_geometry::RawMesh) -> Mesh {
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, raw.positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, raw.normals)
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, raw.uv)
    .with_inserted_indices(Indices::U32(raw.indices))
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
    proxy: Res<EventLoopProxyWrapper>,
    mut redraw: MessageWriter<RequestRedraw>,
) {
    // Startup supplies the first actual RAF; future scene submissions use
    // the registered user-event proxy. No self-cancelling bootstrap timer.
    redraw.write(RequestRedraw);
    let p = (**proxy).clone();
    WAKE.with(|w| {
        *w.borrow_mut() = Some(Box::new(move || {
            #[cfg(target_arch = "wasm32")]
            let event = WinitUserEvent::DemandUpdate(LAST_SUBMIT.load(Ordering::Relaxed));
            #[cfg(not(target_arch = "wasm32"))]
            let event = WinitUserEvent::WakeUp;
            p.send_event(event).is_ok()
        }))
    });
    commands.spawn((
        Camera3d::default(),
        MainBoardCamera,
        Tonemapping::SomewhatBoringDisplayTransform,
        DebandDither::Disabled,
        // The original raster face uses analytic coverage. For true mesh
        // glyph edges, sample coverage rather than blur the Han strokes.
        // Weak GL remains retained/settled-only; no continuous render loop.
        Fxaa {
            enabled: false,
            edge_threshold: Sensitivity::Low,
            edge_threshold_min: Sensitivity::Low,
        },
        Msaa::Sample4,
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
    let studio = materials::studio_lighting(false);
    commands.spawn((
        KeyLight,
        bevy::camera::visibility::RenderLayers::from_layers(&[0, 7, 8, 9, 10, 11]),
        PointLight {
            intensity: studio.key_lumens,
            radius: studio.key_radius,
            range: studio.key_range,
            shadow_maps_enabled: false,
            color: Color::srgb(studio.rgb[0], studio.rgb[1], studio.rgb[2]),
            ..default()
        },
        Transform::from_translation(Vec3::from_array(studio.position)),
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
    let mut faces: Vec<Vec<Handle<StandardMaterial>>> = Vec::new();
    let mut inks: Vec<Vec<Handle<StandardMaterial>>> = Vec::new();
    let mut edges: Vec<Vec<Handle<StandardMaterial>>> = Vec::new();
    let font_bytes = include_bytes!("../assets/DichTranHanKai-Bold.ttf");
    let outline_font = ttf_parser::Face::parse(font_bytes, 0).expect("pinned contour face");
    let face = meshes.add(piece_art::face_mesh(true));
    let sculpted_face = meshes.add(piece_art::face_mesh(false));
    let zero = vec![0.; piece_art::FACE * piece_art::FACE];
    let face_normal = tex_normal(
        &mut images,
        piece_art::FACE as u32,
        piece_art::FACE as u32,
        piece_art::face_normal(Finish::CarvedWood, &zero),
    );
    let seal_mask = piece_art::fitted_mask(&font, None);
    let seal_tex = tex_engraved(
        &mut images,
        piece_art::FACE as u32,
        piece_art::FACE as u32,
        piece_art::ink_mask(&seal_mask),
    );
    let mut glyph_caps = Vec::new();
    let mut ceramic_glyph_caps = Vec::new();
    let mut glyph_edges = Vec::new();
    let mut ceramic_glyph_edges = Vec::new();
    let mut glyph_contacts = Vec::new();
    let mut glazed_caps = Vec::new();
    let contact_mesh = meshes.add(raw_glyph_mesh(glyph_geometry::contact_surface()));
    let analytic_surface = meshes.add(raw_glyph_mesh(glyph_geometry::coverage_surface()));
    let empty_contact = mats.add(StandardMaterial {
        base_color: Color::srgba(0., 0., 0., 0.),
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    });
    for code in -8i8..=8 {
        let glyph = if (1..=7).contains(&code) {
            Some(RED[code as usize - 1])
        } else if (-7..=-1).contains(&code) {
            Some(BLACK[(-code) as usize - 1])
        } else {
            None
        };
        if let Some(ch) = glyph {
            let (cap, edge, footprint, glaze) =
                glyph_geometry::glyph_with_coverage(&outline_font, ch, code > 0);
            info!(
                "DT_BEVY_GLYPH {} cap_tri={} edge_tri={}",
                ch,
                cap.indices.len() / 3,
                edge.indices.len() / 3
            );
            let glaze_tex = tex(
                &mut images,
                glyph_geometry::COVERAGE_SIDE as u32,
                (glyph_geometry::COVERAGE_SIDE * 2) as u32,
                glaze,
            );
            glazed_caps.push(mats.add(StandardMaterial {
                base_color_texture: Some(glaze_tex),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                // Draw analytically clipped raised ink after the receiving
                // contact shadow, without changing physical depth.
                depth_bias: 0.1,
                ..default()
            }));
            let mask = glyph_geometry::contact_mask(&footprint);
            let tex = tex(
                &mut images,
                glyph_geometry::CONTACT_SIDE as u32,
                glyph_geometry::CONTACT_SIDE as u32,
                mask,
            );
            glyph_contacts.push(mats.add(StandardMaterial {
                base_color: rgb([91, 57, 35]),
                base_color_texture: Some(tex),
                alpha_mode: AlphaMode::Blend,
                unlit: true,
                ..default()
            }));
            let colors = glyph_geometry::glazed_bevel_colors(&edge, code > 0);
            ceramic_glyph_edges.push(meshes.add(
                raw_glyph_mesh(edge.clone()).with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, colors),
            ));
            ceramic_glyph_caps.push(analytic_surface.clone());
            glyph_caps.push(meshes.add(raw_glyph_mesh(cap)));
            glyph_edges.push(meshes.add(raw_glyph_mesh(edge)));
        } else {
            glyph_caps.push(face.clone());
            ceramic_glyph_caps.push(face.clone());
            glyph_edges.push(face.clone());
            ceramic_glyph_edges.push(face.clone());
            glyph_contacts.push(empty_contact.clone());
            glazed_caps.push(empty_contact.clone());
        }
    }
    for k in 0..4 {
        let finish = Finish::TABLE[k];
        let p = finish.profile(true);
        if cfg!(target_arch = "wasm32") {
            // The browser presents the exact original stationary BoardPainter
            // layer beneath a transparent Bevy piece/contact surface.
            let blank = mats.add(StandardMaterial::default());
            board.push(blank.clone());
            rim.push(blank.clone());
            trays.push(blank);
        } else {
            let maps = board_art::board_maps(finish, &font);
            let t = tex(
                &mut images,
                board_art::BOARD_W as u32,
                board_art::BOARD_H as u32,
                maps.albedo,
            );
            let nm = tex_normal(
                &mut images,
                board_art::BOARD_W as u32,
                board_art::BOARD_H as u32,
                maps.normal,
            );
            // Roughness varies more slowly than the engraved normal/albedo.
            // Half-resolution map cuts VRAM and texture upload without reducing
            // canonical line/detail texture resolution.
            let (rough_mips, _) = materials::mip_chain(
                board_art::BOARD_W,
                board_art::BOARD_H,
                maps.roughness,
                materials::MapFilter::Linear,
            );
            let skip = board_art::BOARD_W * board_art::BOARD_H * 4;
            let rw = board_art::BOARD_W / 2;
            let rh = board_art::BOARD_H / 2;
            let mr = tex_linear(
                &mut images,
                rw as u32,
                rh as u32,
                rough_mips[skip..skip + rw * rh * 4].to_vec(),
            );
            board.push(mats.add(StandardMaterial {
                base_color_texture: Some(t),
                normal_map_texture: Some(nm),
                metallic_roughness_texture: Some(mr),
                perceptual_roughness: 1.,
                metallic: 1.,
                ..default()
            }));
            let apron = tex(&mut images, 512, 96, board_art::apron_texture(finish));
            rim.push(mats.add(StandardMaterial {
                base_color_texture: Some(apron),
                perceptual_roughness: p.roughness,
                ..default()
            }));
            let tray_t = tex(&mut images, 384, 80, tray_texture(finish));
            trays.push(mats.add(StandardMaterial {
                base_color_texture: Some(tray_t),
                perceptual_roughness: 0.86,
                ..default()
            }));
        }
        let piece = Finish::PIECE[k];
        body.push([true, false].map(|red| {
            let p = piece.profile(red);
            let glaze = if piece == Finish::Porcelain {
                Some(tex_heritage(&mut images, red, true))
            } else {
                None
            };
            mats.add(StandardMaterial {
                base_color: if glaze.is_some() {
                    Color::linear_rgba(
                        heritage_porcelain::HDR_SCALE,
                        heritage_porcelain::HDR_SCALE,
                        heritage_porcelain::HDR_SCALE,
                        1.,
                    )
                } else {
                    rgb(p.base)
                },
                unlit: glaze.is_some(),
                base_color_texture: glaze,
                perceptual_roughness: if piece == Finish::Porcelain {
                    0.42
                } else {
                    p.roughness
                },
                metallic: p.metallic,
                ..default()
            })
        }));
        // Face and normal are shared by side; the glyph is now actual
        // bounded contour geometry. No duplicated per-glyph diffuse/roughness
        // textures or lit transparent face overlays.
        let side_faces = [true, false].map(|red| {
            if piece == Finish::Porcelain {
                mats.add(StandardMaterial {
                    base_color: Color::linear_rgba(
                        heritage_porcelain::HDR_SCALE,
                        heritage_porcelain::HDR_SCALE,
                        heritage_porcelain::HDR_SCALE,
                        1.,
                    ),
                    base_color_texture: Some(tex_heritage(&mut images, red, false)),
                    unlit: true,
                    ..default()
                })
            } else {
                let maps = piece_art::face_maps(piece, red, &zero);
                let t = tex(
                    &mut images,
                    piece_art::FACE as u32,
                    piece_art::FACE as u32,
                    maps.albedo,
                );
                let mr = tex_linear(
                    &mut images,
                    piece_art::FACE as u32,
                    piece_art::FACE as u32,
                    maps.roughness,
                );
                mats.add(StandardMaterial {
                    base_color_texture: Some(t),
                    normal_map_texture: Some(face_normal.clone()),
                    metallic_roughness_texture: Some(mr),
                    perceptual_roughness: 1.,
                    metallic: 1.,
                    ..default()
                })
            }
        });
        let side_caps = [true, false].map(|red| {
            mats.add(StandardMaterial {
                base_color: rgb(piece_art::ink_color(piece, red)),
                // Opaque high-contrast upper pigment. The geometry, not an
                // emissive shader or painted shadow, supplies the raised stroke.
                unlit: true,
                ..default()
            })
        });
        let side_seals = [true, false].map(|red| {
            mats.add(StandardMaterial {
                base_color: rgb(piece_art::ink_color(piece, red)),
                base_color_texture: Some(seal_tex.clone()),
                unlit: true,
                alpha_mode: AlphaMode::Blend,
                ..default()
            })
        });
        let side_edges = [true, false].map(|red| {
            let p = piece.profile(red);
            if piece == Finish::Porcelain {
                // Actual geometry normals supply a bounded artist studio
                // response in vertex colors. No second light/metal shine.
                return mats.add(StandardMaterial {
                    unlit: true,
                    ..default()
                });
            }
            let c = if piece == Finish::CarvedWood && !red {
                [204, 166, 106]
            } else if piece == Finish::Bronze {
                if red { [142, 74, 33] } else { [76, 83, 65] }
            } else if red {
                [141, 40, 24]
            } else {
                [31, 68, 102]
            };
            mats.add(StandardMaterial {
                base_color: rgb(c),
                perceptual_roughness: (p.roughness + 0.08).clamp(0.18, 0.85),
                metallic: p.metallic * 0.40,
                reflectance: 0.43,
                ..default()
            })
        });
        let side = |code: i8| if code > 0 { 0 } else { 1 };
        faces.push(
            (-8i8..=8)
                .map(|code| side_faces[side(code)].clone())
                .collect(),
        );
        inks.push(
            (-8i8..=8)
                .map(|code| {
                    if code == 0 || code.abs() == 8 {
                        side_seals[side(code)].clone()
                    } else if piece == Finish::Porcelain {
                        glazed_caps[code_idx(code)].clone()
                    } else {
                        side_caps[side(code)].clone()
                    }
                })
                .collect(),
        );
        edges.push(
            (-8i8..=8)
                .map(|code| side_edges[side(code)].clone())
                .collect(),
        );
    }
    let top = meshes.add(board_art::top_mesh(false, 40.));
    let wall = meshes.add(board_art::wall_mesh(
        false,
        Finish::TABLE[0].profile(true).thickness / (1_f32 - 0.79_f32.powi(2)).sqrt(),
        40.,
    ));
    // A soft analytical table contact shadow (same light direction), with no
    // opaque ground card: room material remains visible through the canvas.
    let table_tex = tex(&mut images, 96, 96, table_shadow_texture());
    let table_mat = mats.add(StandardMaterial {
        base_color_texture: Some(table_tex),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        ..default()
    });
    commands.spawn((
        TableFootprint,
        Mesh3d(meshes.add(Plane3d::default().mesh().size(10.5, 11.4))),
        MeshMaterial3d(table_mat),
        Transform::from_xyz(0.08, -0.45, 0.08),
        if cfg!(target_arch = "wasm32") {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
        NotShadowCaster,
    ));
    commands.spawn((
        BoardTop,
        Mesh3d(top),
        MeshMaterial3d(board[0].clone()),
        Transform::default(),
        if cfg!(target_arch = "wasm32") {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
    ));
    commands.spawn((
        FrameWall,
        Mesh3d(wall),
        MeshMaterial3d(rim[0].clone()),
        Transform::default(),
        if cfg!(target_arch = "wasm32") {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        },
    ));
    // Short carved hardwood feet only for the traditional inlaid case.
    let foot = meshes.add(board_art::foot_mesh());
    let foot_mat = mats.add(StandardMaterial {
        base_color: rgb([54, 24, 14]),
        perceptual_roughness: 0.55,
        ..default()
    });
    for i in 0..4 {
        commands.spawn((
            CaseFoot(i),
            Mesh3d(foot.clone()),
            MeshMaterial3d(foot_mat.clone()),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
    let tray = meshes.add(tray_mesh());
    for i in 0..2 {
        commands.spawn((
            Tray(i),
            Mesh3d(tray.clone()),
            MeshMaterial3d(trays[0].clone()),
            Transform::default(),
            if cfg!(target_arch = "wasm32") {
                Visibility::Hidden
            } else {
                Visibility::Inherited
            },
        ));
    }
    let shadow_mats = Finish::TABLE.map(|finish| {
        let shadow = tex(&mut images, 128, 128, shadow_texture(finish, false));
        mats.add(StandardMaterial {
            base_color_texture: Some(shadow),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })
    });
    let heritage_shadows = Finish::TABLE.map(|finish| {
        let shadow = tex(&mut images, 128, 128, shadow_texture(finish, true));
        mats.add(StandardMaterial {
            base_color_texture: Some(shadow),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        })
    });
    let shadow_mesh = meshes.add(Plane3d::default().mesh().size(1.14, 1.14));
    let discs = [meshes.add(disc(true)), meshes.add(disc(false))];
    for i in 0..32 {
        commands.spawn((
            Footprint(i),
            Mesh3d(shadow_mesh.clone()),
            MeshMaterial3d(shadow_mats[0].clone()),
            Transform::default(),
            Visibility::Hidden,
            NotShadowCaster,
        ));
        commands
            .spawn((Slot(i), Transform::default(), Visibility::Hidden))
            .with_children(|p| {
                p.spawn((
                    Body(i),
                    Mesh3d(discs[0].clone()),
                    MeshMaterial3d(body[0][0].clone()),
                    Transform::default(),
                ));
                p.spawn((
                    Face(i),
                    Mesh3d(face.clone()),
                    MeshMaterial3d(faces[0][code_idx(8)].clone()),
                    Transform::from_xyz(0., 0.121, 0.),
                ));
                p.spawn((
                    GlyphContact(i),
                    Mesh3d(contact_mesh.clone()),
                    MeshMaterial3d(empty_contact.clone()),
                    Transform::from_xyz(0., 0.121, 0.),
                    Visibility::Hidden,
                    NotShadowCaster,
                ));
                p.spawn((
                    Ink(i),
                    Mesh3d(glyph_caps[code_idx(8)].clone()),
                    MeshMaterial3d(inks[0][code_idx(8)].clone()),
                    Transform::from_xyz(0., 0.1225, 0.),
                    NotShadowCaster,
                ));
                p.spawn((
                    GlyphEdge(i),
                    Mesh3d(glyph_edges[code_idx(8)].clone()),
                    MeshMaterial3d(edges[0][code_idx(8)].clone()),
                    Transform::from_xyz(0., 0.1225, 0.),
                    Visibility::Hidden,
                    NotShadowCaster,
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
        shadows: shadow_mats,
        heritage_shadows,
        discs,
        body,
        faces,
        inks,
        edges,
        face_meshes: [face, sculpted_face],
        glyph_caps,
        ceramic_glyph_caps,
        glyph_edges,
        ceramic_glyph_edges,
        glyph_contacts,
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
    face_scale: f32,
    detail_y: f32,
    anchor: Vec3,
    lift: f32,
}
fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn display(s: &Scene, g: Geo) -> Vec<Pose> {
    let mut poses = Vec::new();
    let motion = Finish::PIECE[s.piece].motion();
    let hp = (1. - g.vertical * g.vertical).sqrt();
    for (i, &c) in s.cells.iter().enumerate() {
        if c == 0 {
            continue;
        }
        let mut anchor = g.pos(i, s.flip);
        let row = if s.flip { (89 - i) / 9 } else { i / 9 };
        let mut unit = g.row_scale(row as f32);
        let mut code = c;
        let mut rot = Quat::IDENTITY;
        let mut lift = 0.;
        let mut compression = 1.;
        if s.motion >= 0 && s.to == i as i32 && s.from >= 0 {
            let (l, travel, settle, height) =
                (motion.lift, motion.travel, motion.settle, motion.height);
            let ms = s.motion as f32;
            let (u, h) = if ms < l {
                (0., height * smooth(ms / l))
            } else if ms < l + travel {
                (smooth((ms - l) / travel), height)
            } else {
                (1., height * (1. - smooth((ms - l - travel) / settle)))
            };
            anchor = g.pos(s.from as usize, s.flip).lerp(anchor, u);
            let origin_row = if s.flip {
                (89 - s.from as usize) / 9
            } else {
                s.from as usize / 9
            };
            unit = g.row_scale(origin_row as f32) * (1. - u) + unit * u;
            lift = h;
            if ms >= l + travel && ms < l + travel + settle {
                let t = ((ms - l - travel) / settle).clamp(0., 1.);
                compression = 1. - motion.compression * (PI * t).sin();
            }
            if s.reveal {
                let t = (ms / (l + travel + settle)).clamp(0., 1.);
                if t < 0.5 {
                    code = 8 * c.signum();
                    rot = Quat::from_rotation_x(PI * smooth(t));
                } else {
                    rot = Quat::from_rotation_x(-PI * (1. - smooth(t)));
                }
            }
        }
        // The golden raster ellipse, side depth and face centre are three
        // independent screen-space constraints, not the camera tilt alone.
        let visual = visual::board_piece(g.pitch, g.vertical, unit, s.piece);
        let mut pos = anchor + Vec3::new(0., visual.y + lift * unit / hp, visual.dz);
        let scale = Vec3::new(visual.sx, visual.sy * compression, visual.sz);
        if rot != Quat::IDENTITY {
            // Real public flip geometry, not a hidden identity. Clearance
            // during the short flip is measured against the tilted disc.
            pos.y += visual::BODY_RADIUS * scale.z * rot.to_euler(EulerRot::XYZ).0.sin().abs();
        }
        poses.push(Pose {
            code,
            pos,
            scale,
            rotation: rot,
            tray: false,
            face_scale: visual.face_scale,
            detail_y: unit * if s.piece == 0 { 0.72 } else { 1. },
            anchor,
            lift,
        });
    }
    for (side, count) in [s.red_count, s.black_count].into_iter().enumerate() {
        let tray = g.tray(side);
        for j in 0..count {
            let Some((point, slot)) = tray.capture_slot(count, j) else {
                continue;
            };
            let code = s.captures[side * 16 + j];
            let anchor = g.from_screen(point);
            // Original capture tokens use the face sprite centred in an
            // adaptive slot, not full-size board pieces or fixed 8 columns.
            let unit = slot / g.pitch;
            let sx = 0.392 * unit / visual::FACE_RADIUS;
            let sz = 0.298 * unit / (visual::FACE_RADIUS * g.vertical);
            let sy = 0.035 * unit / (2. * visual::BODY_HALF_HEIGHT * hp);
            let y = visual::BODY_HALF_HEIGHT * sy - 0.005;
            let dz = (y + visual::FACE_PLANE_Y * sy) * hp / g.vertical;
            let pos = anchor + Vec3::new(0., y, dz);
            poses.push(Pose {
                code,
                pos,
                scale: Vec3::new(sx, sy, sz),
                rotation: Quat::IDENTITY,
                tray: true,
                face_scale: 1.,
                detail_y: unit * 0.35,
                anchor,
                lift: 0.,
            });
        }
    }
    poses
}
fn update_scene(
    mut current: ResMut<Current>,
    pal: Option<Res<Palette>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut amb: ResMut<GlobalAmbientLight>,
    mut key_light: Query<&mut PointLight, With<KeyLight>>,

    mut q: ParamSet<(
        Query<(&mut Camera, &mut Projection, &mut Transform), With<MainBoardCamera>>,
        Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>), With<BoardTop>>,
        Query<(&mut Mesh3d, &mut MeshMaterial3d<StandardMaterial>), With<FrameWall>>,
        Query<(&Tray, &mut Transform, &mut MeshMaterial3d<StandardMaterial>)>,
        Query<(&Slot, &mut Transform, &mut Visibility)>,
        Query<
            (
                Option<&Body>,
                Option<&Face>,
                Option<&Ink>,
                Option<&GlyphEdge>,
                Option<&GlyphContact>,
                &mut Mesh3d,
                &mut Visibility,
                &mut MeshMaterial3d<StandardMaterial>,
                &mut Transform,
            ),
            Or<(
                With<Body>,
                With<Face>,
                With<Ink>,
                With<GlyphEdge>,
                With<GlyphContact>,
            )>,
        >,
        Query<(
            &Footprint,
            &mut Transform,
            &mut Visibility,
            &mut MeshMaterial3d<StandardMaterial>,
        )>,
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
    #[cfg(target_arch = "wasm32")]
    {
        WAKE_LATCH.with(|l| l.borrow_mut().consumed());
        bevy::winit::mark_demand_consumed(scene.epoch);
        UPDATE_START_MS.store(
            web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now().ceil() as u32)
                .unwrap_or(0),
            Ordering::Relaxed,
        );
    }
    let old = current.0.replace(scene.clone());
    let s = &scene;
    if old.as_ref() == Some(s) {
        return;
    }
    let g = Geo::new(s);
    if let Ok((mut c, mut p, mut t)) = q.p0().single_mut() {
        c.is_active = s.active;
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
    if !s.active {
        return;
    }
    if old.as_ref().is_none_or(|o| o.day != s.day) {
        let light = materials::studio_lighting(s.day);
        if let Ok(mut l) = key_light.single_mut() {
            l.intensity = light.key_lumens;
            l.color = Color::srgb(light.rgb[0], light.rgb[1], light.rgb[2]);
        }
        amb.brightness = light.ambient;
    }
    if old
        .as_ref()
        .is_none_or(|o| o.board != s.board || o.touch != s.touch || o.w != s.w || o.h != s.h)
    {
        if let Ok((mut mesh, mut mat)) = q.p1().single_mut() {
            mesh.0 = meshes.add(board_art::top_mesh(s.touch, g.pitch));
            mat.0 = pal.board[s.board].clone();
        }
        if let Ok((mut mesh, mut mat)) = q.p2().single_mut() {
            let depth = Finish::TABLE[s.board].profile(true).thickness
                / (1. - g.vertical * g.vertical).sqrt();
            mesh.0 = meshes.add(board_art::wall_mesh(s.touch, depth, g.pitch));
            mat.0 = pal.rim[s.board].clone();
        }
    }
    for (tray, mut t, mut m) in &mut q.p3() {
        let r = g.tray(tray.0);
        let center = g.from_screen(r.center());
        *t = Transform::from_xyz(center.x, -0.04, center.z).with_scale(Vec3::new(
            r.w / g.pitch,
            1.,
            r.h / (g.pitch * g.vertical),
        ));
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
    for (body, face, ink, edge, contact, mut mesh, mut vis, mut m, mut child) in &mut q.p5() {
        if let Some(i) = face
            .map(|x| x.0)
            .or_else(|| ink.map(|x| x.0))
            .or_else(|| edge.map(|x| x.0))
            .or_else(|| contact.map(|x| x.0))
        {
            if let Some(p) = poses.get(i) {
                // Keep the true raised cap and face dome in a modest
                // row-scaled height. The calibrated deep body no longer
                // multiplies the bevel height on compact touch views.
                child.scale = Vec3::new(p.face_scale, p.detail_y / p.scale.y, p.face_scale);
            }
        }
        if let Some(body) = body {
            if let Some(p) = poses.get(body.0) {
                let mat = &pal.body[s.piece][if p.code > 0 { 0 } else { 1 }];
                let disk = &pal.discs[usize::from(s.piece != 0)];
                // Same physical face-to-wall join, even at rounded
                // high-DPR and small captured-token radii.
                child.scale = if s.piece == 0 {
                    Vec3::new(p.face_scale, 1., p.face_scale)
                } else {
                    Vec3::ONE
                };
                if mesh.0 != *disk {
                    mesh.0 = disk.clone();
                }
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
            }
        } else if let Some(face) = face {
            if let Some(p) = poses.get(face.0) {
                let mat = &pal.faces[s.piece][code_idx(p.code)];
                let surface = &pal.face_meshes[usize::from(s.piece != 0)];
                if mesh.0 != *surface {
                    mesh.0 = surface.clone();
                }
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
            }
        } else if let Some(ink) = ink {
            if let Some(p) = poses.get(ink.0) {
                let id = code_idx(p.code);
                let mat = &pal.inks[s.piece][id];
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
                let glyph = if p.code.abs() == 8 || p.code == 0 {
                    &pal.face_meshes[usize::from(s.piece != 0)]
                } else if s.piece == 0 {
                    &pal.ceramic_glyph_caps[id]
                } else {
                    &pal.glyph_caps[id]
                };
                if mesh.0 != *glyph {
                    mesh.0 = glyph.clone();
                }
            }
        } else if let Some(contact) = contact {
            // Never render a glyph or its silhouette shadow on sealed
            // pieces or smaller tray tokens. Use only authorized public code.
            if let Some(p) = poses
                .get(contact.0)
                .filter(|p| s.piece == 0 && !p.tray && p.code != 0 && p.code.abs() <= 7)
            {
                *vis = Visibility::Inherited;
                let mat = &pal.glyph_contacts[code_idx(p.code)];
                if m.0 != *mat {
                    m.0 = mat.clone();
                }
            } else {
                *vis = Visibility::Hidden;
            }
        } else if let Some(edge) = edge {
            if let Some(p) = poses.get(edge.0) {
                let id = code_idx(p.code);
                if p.code != 0 && p.code.abs() <= 7 {
                    *vis = Visibility::Inherited;
                    let mat = &pal.edges[s.piece][id];
                    if m.0 != *mat {
                        m.0 = mat.clone();
                    }
                    let surface = if s.piece == 0 {
                        &pal.ceramic_glyph_edges[id]
                    } else {
                        &pal.glyph_edges[id]
                    };
                    if mesh.0 != *surface {
                        mesh.0 = surface.clone();
                    }
                } else {
                    *vis = Visibility::Hidden;
                }
            } else {
                *vis = Visibility::Hidden;
            }
        }
    }
    for (sh, mut t, mut v, mut mat) in &mut q.p6() {
        mat.0 = if s.piece == 0 {
            pal.heritage_shadows[s.board].clone()
        } else {
            pal.shadows[s.board].clone()
        };
        if let Some(p) = poses.get(sh.0) {
            *v = Visibility::Visible;
            let spread = 1. + p.lift * 0.75;
            // Same source anchor and directional offset, independent of
            // the visual-only sidewall shift. Never move the hit junction.
            let unit = p.scale.x;
            *t = Transform::from_xyz(
                p.anchor.x + unit * (0.07 + p.lift * 0.57),
                if p.tray { -0.055 } else { 0.006 },
                p.anchor.z + unit * (0.095 + p.lift * 0.31) / g.vertical,
            )
            .with_scale(Vec3::new(
                p.scale.x * spread * 0.87,
                1.,
                p.scale.z * spread * 0.87,
            ));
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
fn update_table_footprint(
    current: Res<Current>,
    mut shadow: Query<&mut Transform, (With<TableFootprint>, Without<CaseFoot>)>,
    mut feet: Query<(&CaseFoot, &mut Transform, &mut Visibility), Without<TableFootprint>>,
) {
    if !current.is_changed() {
        return;
    }
    if let Some(s) = current.0.as_ref() {
        let g = Geo::new(s);
        let projection = (1. - g.vertical.powi(2)).sqrt();
        let depth = Finish::TABLE[s.board].profile(true).thickness / projection;
        if let Ok(mut t) = shadow.single_mut() {
            t.scale = if s.board == 2 {
                Vec3::new(0.92, 1., 0.93)
            } else {
                Vec3::ONE
            };
            t.translation = Vec3::new(
                0.04,
                -depth - 0.015 - if s.board == 3 { 0.12 / projection } else { 0. },
                0.04,
            );
        }
        for (foot, mut t, mut vis) in &mut feet {
            *vis = if s.board == 3 && !cfg!(target_arch = "wasm32") {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            let row = if foot.0 < 2 { -0.53 } else { 9.53 };
            let sign = if foot.0 % 2 == 0 { -1. } else { 1. };
            *t = Transform::from_xyz(sign * 4.18 * g.row_scale(row), -depth, row - 4.5)
                .with_scale(Vec3::new(1., 1. / projection, 1.));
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
