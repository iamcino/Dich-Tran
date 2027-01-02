//! Retained GPU-local porcelain tiles. Public pose only; no rules or identity.
use super::*;
use bevy::{
    asset::{AssetId, AssetPath, embedded_asset, embedded_path},
    camera::{NormalizedRenderTarget, RenderTarget, visibility::RenderLayers},
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d, Transparent3d},
    reflect::TypePath,
    render::{
        batching::NoAutomaticBatching,
        camera::ExtractedCamera,
        render_phase::{BinnedPhaseItem, ViewBinnedRenderPhases, ViewSortedRenderPhases},
        render_resource::{AsBindGroup, CachedPipelineState},
        view::{ExtractedView, NoIndirectDrawing, RenderVisibleEntities, ViewTarget},
    },
    shader::ShaderRef,
};
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct TileResolveMaterial {
    #[texture(0)]
    #[sampler(1)]
    shaded: Handle<Image>,
    #[texture(2)]
    #[sampler(3)]
    coverage: Handle<Image>,
}
impl Material for TileResolveMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(
            AssetPath::from_path_buf(embedded_path!("tile_resolve.wesl")).with_source("embedded"),
        )
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Blend
    }
    fn depth_bias(&self) -> f32 {
        0.1
    }
}
pub fn register_shader(app: &mut App) {
    embedded_asset!(app, "tile_resolve.wesl");
}
fn cross(a: Vec2, b: Vec2, c: Vec2) -> f32 {
    (b - a).perp_dot(c - a)
}
fn hull(mut pts: Vec<Vec2>) -> Vec<Vec2> {
    pts.sort_by(|a, b| a.x.total_cmp(&b.x).then_with(|| a.y.total_cmp(&b.y)));
    let mut lo = Vec::new();
    let mut hi = Vec::new();
    for &p in &pts {
        while lo.len() > 1 && cross(lo[lo.len() - 2], lo[lo.len() - 1], p) <= 1e-7 {
            lo.pop();
        }
        lo.push(p);
    }
    for &p in pts.iter().rev() {
        while hi.len() > 1 && cross(hi[hi.len() - 2], hi[hi.len() - 1], p) <= 1e-7 {
            hi.pop();
        }
        hi.push(p);
    }
    lo.pop();
    hi.pop();
    lo.extend(hi);
    lo
}
fn mask(g: Geo, p: &Pose, x: f32, y: f32, n: u32) -> Vec<u8> {
    let unit = p.scale.x;
    let hp = (1. - g.vertical * g.vertical).sqrt();
    let ax = g.w / 2. + p.anchor.x * g.pitch - x;
    let cy = g.origin[1] + (p.anchor.z + 4.5) * g.pitch * g.vertical - 0.112 * unit * g.pitch - y;
    let mut pts = vec![];
    let mut ring = |rad: f32, dy: f32| {
        for i in 0..96 {
            let (sn, cs) = (i as f32 * 2. * PI / 96.).sin_cos();
            pts.push(Vec2::new(ax + rad * cs, cy + dy + 0.78 * rad * sn));
        }
    };
    for i in 0..=20 {
        let t = i as f32 / 20.;
        ring(
            visual::ceramic_wall_radius(t) * p.face_scale * unit * g.pitch,
            t * 0.19 * unit * g.pitch * 0.241 / 0.24,
        );
    }
    for r in (1..=12).map(|k| k as f32 / 16.).chain([
        0.80, 0.82, 0.843, 0.855, 0.867, 0.88, 0.902, 0.925, 0.947, 0.965, 0.983, 1.,
    ]) {
        let smooth = |a: f32| {
            let t = a.clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let mut height = 0.043 * (1. - r * r);
        if r > 0.82 {
            height *= 1. - smooth((r - 0.82) / 0.055);
        }
        ring(
            0.416 * r * p.face_scale * unit * g.pitch,
            -height * unit * 0.72 * hp * g.pitch,
        );
    }
    let poly = hull(pts);
    let mut b = tiny_skia::PathBuilder::new();
    for (i, p) in poly.iter().enumerate() {
        if i == 0 {
            b.move_to(p.x, p.y)
        } else {
            b.line_to(p.x, p.y)
        }
    }
    b.close();
    let mut paint = tiny_skia::Paint::default();
    paint.set_color_rgba8(255, 255, 255, 255);
    paint.anti_alias = true;
    let mut pixmap = tiny_skia::Pixmap::new(n, n).unwrap();
    pixmap.fill_path(
        &b.finish().unwrap(),
        &paint,
        tiny_skia::FillRule::Winding,
        tiny_skia::Transform::identity(),
        None,
    );
    pixmap.data().chunks_exact(4).map(|p| p[3]).collect()
}
const MAX_ENTRIES: usize = 40;
const BATCH: usize = 4;
const MAX_BYTES: u64 = 24 * 1024 * 1024; // resolved source/mask textures only; active MSAA scratch is bounded by BATCH
static EPOCH: AtomicU32 = AtomicU32::new(0);
static STATUS: AtomicU32 = AtomicU32::new(0); // 0 not required, 1 pending, 2 actual final frame, 3 raster fallback
static DONE: AtomicU32 = AtomicU32::new(0);
static ACTIVE_BATCH: AtomicU32 = AtomicU32::new(0);
static FAILED_BATCH: AtomicU32 = AtomicU32::new(0);
static READY_COUNT: AtomicU32 = AtomicU32::new(0);
static WARM_COUNT: AtomicU32 = AtomicU32::new(0);
static BYTES: AtomicU32 = AtomicU32::new(0);
static HITS: AtomicU32 = AtomicU32::new(0);
static MISSES: AtomicU32 = AtomicU32::new(0);
static BATCHES: AtomicU32 = AtomicU32::new(0);
static QUALITY_ACK_MS: AtomicU32 = AtomicU32::new(0);
// Warm camera count is separate from the logical readiness count, since
// cleanup acknowledgement can precede camera retirement by one update.
static TEMP_CAMERAS: AtomicU32 = AtomicU32::new(0);
static PEAK_TEMP_CAMERAS: AtomicU32 = AtomicU32::new(0);
pub fn quality_state(epoch: u32) -> u32 {
    if EPOCH.load(Ordering::Relaxed) == epoch {
        STATUS.load(Ordering::Relaxed)
    } else {
        3
    }
}
pub fn quality_pending() -> bool {
    STATUS.load(Ordering::Relaxed) == 1
}
pub fn stats() -> Vec<u32> {
    let batch = ACTIVE_BATCH.load(Ordering::Relaxed);
    let done = batch != 0 && DONE.load(Ordering::Relaxed) == batch;
    let ready = READY_COUNT.load(Ordering::Relaxed);
    let warm = WARM_COUNT.load(Ordering::Relaxed);
    vec![
        EPOCH.load(Ordering::Relaxed),
        STATUS.load(Ordering::Relaxed),
        if done { ready + warm } else { ready },
        if done { 0 } else { warm },
        BYTES.load(Ordering::Relaxed),
        HITS.load(Ordering::Relaxed),
        MISSES.load(Ordering::Relaxed),
        BATCHES.load(Ordering::Relaxed),
        QUALITY_ACK_MS.load(Ordering::Relaxed),
        TEMP_CAMERAS.load(Ordering::Relaxed),
        PEAK_TEMP_CAMERAS.load(Ordering::Relaxed),
    ]
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    code: i8,
    w: u32,
    h: u32,
    touch: bool,
    day: bool,
    n: u32,
    pose: [u32; 8],
}
#[derive(Clone, Copy)]
struct Need {
    slot: usize,
    key: Key,
    p: Pose,
    x: f32,
    y: f32,
    center: Vec3,
}
fn need(s: &Scene, g: Geo, slot: usize, p: Pose) -> Option<Need> {
    if p.tray || p.code == 0 || p.code.abs() > 8 || p.rotation != Quat::IDENTITY || p.lift > 0.001 {
        return None;
    }
    let half = (g.pitch * 0.61).ceil();
    let n = (2. * half) as u32;
    if !(24..=200).contains(&n) {
        return None;
    } // never request excessive tile
    let ax = g.w / 2. + p.anchor.x * g.pitch;
    let ay = g.origin[1] + (p.anchor.z + 4.5) * g.pitch * g.vertical;
    let x = ax.round() - half;
    let y = (ay - 0.112 * p.scale.x * g.pitch).round() - half;
    let center = g.from_screen([x + half, y + half]);
    // Exact projected phase/size. Do not reuse a shifted pixel sprite at
    // another intersection by browser interpolation.
    let rel = p.pos - center;
    let key = Key {
        code: p.code,
        w: g.w as u32,
        h: g.h as u32,
        touch: g.touch,
        day: s.day,
        n,
        pose: [
            rel.x.to_bits(),
            rel.y.to_bits(),
            rel.z.to_bits(),
            p.scale.x.to_bits(),
            p.scale.y.to_bits(),
            p.scale.z.to_bits(),
            p.face_scale.to_bits(),
            p.detail_y.to_bits(),
        ],
    };
    Some(Need {
        slot,
        key,
        p,
        x,
        y,
        center,
    })
}
struct Entry {
    key: Key,
    target: Handle<Image>,
    mask: Handle<Image>,
    material: Handle<TileResolveMaterial>,
    camera: Option<Entity>,
    root: Option<Entity>,
    parts: Vec<Entity>,
    used: u64,
    ready: bool,
}
impl Entry {
    fn bytes(&self) -> u64 {
        u64::from(self.key.n).pow(2) * 17
    }
}
#[derive(Resource, Default)]
pub struct CacheState {
    epoch: u32,
    serial: u32,
    entries: Vec<Entry>,
    quads: Vec<Entity>,
    start: Duration,
    budget: Duration,
    started: bool,
    failed_profile: Option<(u32, u32, bool, bool)>,
    clock: u64,
    visible: bool,
    batch: u32,
    quad_mesh: Option<Handle<Mesh>>,
    contact_mesh: Option<Handle<Mesh>>,
}
#[derive(Resource, Clone, Default)]
pub struct RenderProof {
    serial: u32,
    batch_epoch: u32,
    targets: Vec<(AssetId<Image>, u32, Vec<Entity>)>,
    final_epoch: u32,
    final_quads: Vec<Entity>,
    main_size: UVec2,
}
impl ExtractResource<RenderApp> for RenderProof {
    type Source = Self;
    fn extract_resource(s: &Self) -> Self {
        s.clone()
    }
}
pub(super) fn seen(v: &RenderVisibleEntities, e: Entity) -> bool {
    v.classes.values().any(|c| {
        c.entities_cpu_culling.iter().any(|(_, m)| m.id() == e)
            || c.entities_gpu_culling.iter().any(|(m, _)| m.id() == e)
    })
}
pub(super) fn binned_has<B: BinnedPhaseItem>(
    phase: &ViewBinnedRenderPhases<B>,
    view: &ExtractedView,
    e: Entity,
) -> bool {
    let Some(p) = phase.0.get(&view.retained_view_entity) else {
        return false;
    };
    p.unbatchable_meshes
        .values()
        .any(|bin| bin.entities.keys().any(|m| m.id() == e))
        || p.batchable_meshes
            .values()
            .any(|bin| bin.entities().keys().any(|m| m.id() == e))
}
pub(super) fn transparent_has(
    phase: &ViewSortedRenderPhases<Transparent3d>,
    view: &ExtractedView,
    e: Entity,
    pipelines: &PipelineCache,
) -> bool {
    phase.0.get(&view.retained_view_entity).is_some_and(|p| {
        p.items.values().any(|item| {
            item.entity.1.id() == e && pipelines.get_render_pipeline(item.pipeline).is_some()
        })
    })
}
pub fn ack_cache(
    proof: Res<RenderProof>,
    pipelines: Res<PipelineCache>,
    ack: Res<Ack>,
    views: Query<(
        &ExtractedCamera,
        &ViewTarget,
        &RenderVisibleEntities,
        &ExtractedView,
    )>,
    opaque: Res<ViewBinnedRenderPhases<Opaque3d>>,
    alpha: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    transparent: Res<ViewSortedRenderPhases<Transparent3d>>,
) {
    if proof.serial == 0 && proof.final_epoch == 0 {
        return;
    }
    if FAILED.load(Ordering::Relaxed) != 0
        || pipelines
            .pipelines()
            .any(|p| matches!(p.state, CachedPipelineState::Err(_)))
    {
        if proof.serial != 0
            && ACTIVE_BATCH.load(Ordering::Relaxed) == proof.serial
            && EPOCH.load(Ordering::Relaxed) == proof.batch_epoch
        {
            FAILED_BATCH.store(proof.serial, Ordering::Relaxed);
        }
        if proof.final_epoch != 0
            && EPOCH.load(Ordering::Relaxed) == proof.final_epoch
            && STATUS.load(Ordering::Relaxed) == 1
        {
            STATUS.store(3, Ordering::Relaxed);
        }
        return;
    }
    if pipelines.waiting_pipelines().next().is_some() {
        return;
    }
    // Render cleanup after actual camera target pass; exact target and
    // expected public body/face/ink geometry must be extracted+visible.
    if proof.serial != 0
        && ACTIVE_BATCH.load(Ordering::Relaxed) == proof.serial
        && EPOCH.load(Ordering::Relaxed) == proof.batch_epoch
        && DONE.load(Ordering::Relaxed) != proof.serial
        && proof.targets.iter().all(|(id, n, parts)| {
            views.iter().any(|(c, _, v, view)| {
                matches!(&c.target,Some(NormalizedRenderTarget::Image(t)) if t.handle.id()==*id)
                    && c.physical_viewport_size == Some(UVec2::splat(*n))
                    && parts.iter().all(|&e| {
                        seen(v, e)
                            && (binned_has(&opaque, view, e)
                                || binned_has(&alpha, view, e)
                                || transparent_has(&transparent, view, e, &pipelines))
                    })
            })
        })
    {
        DONE.store(proof.serial, Ordering::Relaxed);
    }
    if proof.final_epoch != 0
        && (proof.serial == 0 || DONE.load(Ordering::Relaxed) == proof.serial)
        && STATUS.load(Ordering::Relaxed) == 1
        && EPOCH.load(Ordering::Relaxed) == proof.final_epoch
        && ack.aligned
        && ack.epoch == proof.final_epoch
        && views.iter().any(|(c, _, v, view)| {
            matches!(&c.target, Some(NormalizedRenderTarget::Window(_)))
                && c.physical_viewport_size == Some(proof.main_size)
                && proof
                    .final_quads
                    .iter()
                    .all(|&e| seen(v, e) && transparent_has(&transparent, view, e, &pipelines))
        })
    {
        #[cfg(target_arch = "wasm32")]
        QUALITY_ACK_MS.store(
            web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now().ceil() as u32)
                .unwrap_or(0),
            Ordering::Relaxed,
        );
        STATUS.store(2, Ordering::Relaxed);
    }
}
fn remove_warm(c: &mut Commands, e: &mut Entry) {
    if let Some(x) = e.camera.take() {
        c.entity(x).despawn();
    }
    if let Some(x) = e.root.take() {
        c.entity(x).despawn();
    }
}
fn remove_entry(
    c: &mut Commands,
    images: &mut Assets<Image>,
    m: &mut Assets<TileResolveMaterial>,
    mut e: Entry,
) {
    remove_warm(c, &mut e);
    m.remove(e.material.id());
    images.remove(e.target.id());
    images.remove(e.mask.id());
}
fn clear_quads(c: &mut Commands, state: &mut CacheState) {
    for e in state.quads.drain(..) {
        c.entity(e).despawn();
    }
    state.visible = false;
}
fn cancel_warm(
    c: &mut Commands,
    images: &mut Assets<Image>,
    m: &mut Assets<TileResolveMaterial>,
    state: &mut CacheState,
    proof: &mut RenderProof,
) {
    let mut i = 0;
    while i < state.entries.len() {
        if !state.entries[i].ready {
            remove_entry(c, images, m, state.entries.swap_remove(i));
        } else {
            i += 1;
        }
    }
    state.batch = 0;
    ACTIVE_BATCH.store(0, Ordering::Relaxed);
    *proof = RenderProof::default();
}
fn publish_stats(state: &CacheState) {
    let cameras = state.entries.iter().filter(|e| e.camera.is_some()).count() as u32;
    TEMP_CAMERAS.store(cameras, Ordering::Relaxed);
    PEAK_TEMP_CAMERAS.fetch_max(cameras, Ordering::Relaxed);
    READY_COUNT.store(
        state.entries.iter().filter(|e| e.ready).count() as u32,
        Ordering::Relaxed,
    );
    WARM_COUNT.store(
        state.entries.iter().filter(|e| !e.ready).count() as u32,
        Ordering::Relaxed,
    );
    BYTES.store(
        state.entries.iter().map(Entry::bytes).sum::<u64>() as u32,
        Ordering::Relaxed,
    );
}
fn spawn_entry(
    c: &mut Commands,
    images: &mut Assets<Image>,
    m: &mut Assets<TileResolveMaterial>,
    pal: &Palette,
    contact: &Handle<Mesh>,
    g: Geo,
    k: Need,
    layer_index: usize,
    clock: u64,
) -> Entry {
    let p = k.p;
    let n = k.key.n;
    let normal = Vec3::new(0., g.vertical, (1. - g.vertical * g.vertical).sqrt());
    let mut target = Image::new_target_texture(n * 2, n * 2, TextureFormat::Rgba8UnormSrgb, None);
    target.sampler = bevy::image::ImageSampler::nearest();
    let target = images.add(target);
    let alpha = images.add(Image::new(
        Extent3d {
            width: n,
            height: n,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        mask(g, &p, k.x, k.y, n),
        TextureFormat::R8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    ));
    let layer = RenderLayers::layer(7 + layer_index);
    let camera = c
        .spawn((
            Camera3d::default(),
            RenderTarget::from(target.clone()),
            Camera {
                order: -3 - layer_index as isize,
                clear_color: bevy::camera::ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            Tonemapping::SomewhatBoringDisplayTransform,
            DebandDither::Disabled,
            Msaa::Sample4,
            NoIndirectDrawing,
            Projection::from(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: n as f32 / g.pitch,
                },
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_translation(k.center + normal * 19.).looking_at(k.center, Vec3::Y),
            layer.clone(),
        ))
        .id();
    let id = code_idx(p.code);
    let detail = Vec3::new(p.face_scale, p.detail_y / p.scale.y, p.face_scale);
    let mut parts = Vec::with_capacity(5);
    let root = c
        .spawn((
            Transform::from_translation(p.pos).with_scale(p.scale),
            Visibility::Visible,
            layer.clone(),
        ))
        .with_children(|c| {
            parts.push(
                c.spawn((
                    Mesh3d(pal.discs[0].clone()),
                    MeshMaterial3d(pal.body[0][usize::from(p.code < 0)].clone()),
                    Transform::from_scale(Vec3::new(p.face_scale, 1., p.face_scale)),
                    layer.clone(),
                    NoAutomaticBatching,
                ))
                .id(),
            );
            parts.push(
                c.spawn((
                    Mesh3d(pal.face_meshes[0].clone()),
                    MeshMaterial3d(pal.faces[0][id].clone()),
                    Transform::from_xyz(0., 0.121, 0.).with_scale(detail),
                    layer.clone(),
                    NoAutomaticBatching,
                ))
                .id(),
            );
            // Covered public code ±8 has only its neutral seal. No glyph or
            // glyph-shadow material is selected from any hidden identity.
            if p.code.abs() <= 7 {
                parts.push(
                    c.spawn((
                        Mesh3d(contact.clone()),
                        MeshMaterial3d(pal.glyph_contacts[id].clone()),
                        Transform::from_xyz(0., 0.121, 0.).with_scale(detail),
                        layer.clone(),
                        NotShadowCaster,
                        NoAutomaticBatching,
                    ))
                    .id(),
                );
                parts.push(
                    c.spawn((
                        Mesh3d(pal.ceramic_glyph_caps[id].clone()),
                        MeshMaterial3d(pal.inks[0][id].clone()),
                        Transform::from_xyz(0., 0.1225, 0.).with_scale(detail),
                        layer.clone(),
                        NotShadowCaster,
                        NoAutomaticBatching,
                    ))
                    .id(),
                );
                parts.push(
                    c.spawn((
                        Mesh3d(pal.ceramic_glyph_edges[id].clone()),
                        MeshMaterial3d(pal.edges[0][id].clone()),
                        Transform::from_xyz(0., 0.1225, 0.).with_scale(detail),
                        layer.clone(),
                        NotShadowCaster,
                        NoAutomaticBatching,
                    ))
                    .id(),
                );
            } else {
                parts.push(
                    c.spawn((
                        Mesh3d(pal.face_meshes[0].clone()),
                        MeshMaterial3d(pal.inks[0][id].clone()),
                        Transform::from_xyz(0., 0.1225, 0.).with_scale(detail),
                        layer.clone(),
                        NotShadowCaster,
                        NoAutomaticBatching,
                    ))
                    .id(),
                );
            }
        })
        .id();
    let material = m.add(TileResolveMaterial {
        shaded: target.clone(),
        coverage: alpha.clone(),
    });
    Entry {
        key: k.key,
        target,
        mask: alpha,
        material,
        camera: Some(camera),
        root: Some(root),
        parts,
        used: clock,
        ready: false,
    }
}
fn show_final(
    commands: &mut Commands,
    state: &mut CacheState,
    proof: &mut RenderProof,
    meshes: &mut Assets<Mesh>,
    main: &mut Query<&mut Camera, With<MainBoardCamera>>,
    slots: &mut Query<(&Slot, &mut Visibility)>,
    g: Geo,
    s: &Scene,
    needed: &[Need],
) {
    let mesh = state
        .quad_mesh
        .get_or_insert_with(|| meshes.add(Rectangle::new(1., 1.)))
        .clone();
    let normal = Vec3::new(0., g.vertical, (1. - g.vertical * g.vertical).sqrt());
    let mut quads = Vec::with_capacity(needed.len());
    for n in needed {
        state.clock += 1;
        let clock = state.clock;
        let e = state.entries.iter_mut().find(|e| e.key == n.key).unwrap();
        e.used = clock;
        let size = n.key.n as f32 / g.pitch;
        let q = commands
            .spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(e.material.clone()),
                Transform::from_translation(n.center + normal * 0.5)
                    .looking_at(n.center - normal, Vec3::Y)
                    .with_scale(Vec3::new(size, size, 1.)),
                Visibility::Visible,
                NotShadowCaster,
            ))
            .id();
        quads.push(q);
        for (slot, mut v) in slots.iter_mut() {
            if slot.0 == n.slot {
                *v = Visibility::Hidden;
            }
        }
    }
    if let Ok(mut c) = main.single_mut() {
        c.is_active = true;
    }
    state.quads = quads.clone();
    state.visible = true;
    proof.final_epoch = s.epoch;
    proof.final_quads = quads;
    proof.main_size = UVec2::new(g.w as u32, g.h as u32);
    publish_stats(state);
}
pub fn update_cache(
    mut commands: Commands,
    current: Res<Current>,
    pal: Option<Res<Palette>>,
    mut state: ResMut<CacheState>,
    mut proof: ResMut<RenderProof>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut resolve: ResMut<Assets<TileResolveMaterial>>,
    mut main: Query<&mut Camera, With<MainBoardCamera>>,
    mut slots: Query<(&Slot, &mut Visibility)>,
    lights: Query<Entity, With<KeyLight>>,
    now: Res<Time<Real>>,
) {
    if !cfg!(target_arch = "wasm32") {
        return;
    }
    let (Some(s), Some(pal)) = (current.0.as_ref(), pal) else {
        return;
    };
    let profile = (s.w as u32, s.h as u32, s.touch, s.day);
    // The same actual final frame may have completed both the batch and
    // quality-ready main presentation. Retire warm cameras even when the
    // next update is a different authorized epoch or status is already 2.
    if state.batch != 0 && DONE.load(Ordering::Relaxed) == state.batch {
        for e in &mut state.entries {
            if !e.ready {
                remove_warm(&mut commands, e);
                e.ready = true;
            }
        }
        state.batch = 0;
        ACTIVE_BATCH.store(0, Ordering::Relaxed);
        proof.serial = 0;
        proof.targets.clear();
        publish_stats(&state);
    }
    let new = state.epoch != s.epoch;
    if new {
        clear_quads(&mut commands, &mut state);
        cancel_warm(
            &mut commands,
            &mut images,
            &mut resolve,
            &mut state,
            &mut proof,
        );
        state.epoch = s.epoch;
        state.start = now.elapsed();
        state.budget = Duration::from_secs(6);
        state.started = false;
        QUALITY_ACK_MS.store(0, Ordering::Relaxed);
        EPOCH.store(s.epoch, Ordering::Relaxed);
        STATUS.store(
            if s.active && s.piece == 0 && s.motion < 0 && s.selected < 0 {
                if state.failed_profile == Some(profile) {
                    3
                } else {
                    1
                }
            } else {
                0
            },
            Ordering::Relaxed,
        );
        if STATUS.load(Ordering::Relaxed) == 0 {
            publish_stats(&state);
            return;
        }
        for e in &lights {
            commands
                .entity(e)
                .insert(RenderLayers::from_layers(&[0, 7, 8, 9, 10, 11]));
        }
    }
    let status = STATUS.load(Ordering::Relaxed);
    if status == 1 && !state.started && PRESENTED.load(Ordering::Relaxed) >= s.epoch {
        state.started = true;
        state.start = now.elapsed();
    }
    if status == 0 || status == 2 {
        return;
    }
    if status == 3
        || (state.started && now.elapsed().saturating_sub(state.start) > state.budget)
        || (state.batch != 0 && FAILED_BATCH.load(Ordering::Relaxed) == state.batch)
    {
        clear_quads(&mut commands, &mut state);
        cancel_warm(
            &mut commands,
            &mut images,
            &mut resolve,
            &mut state,
            &mut proof,
        );
        if let Ok(mut c) = main.single_mut() {
            c.is_active = s.active;
        }
        // Restore only board slots that actually exist; no stale cached key.
        let count = display(s, Geo::new(s)).len();
        for (slot, mut v) in &mut slots {
            *v = if slot.0 < count {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
        }
        state.failed_profile = Some(profile);
        STATUS.store(3, Ordering::Relaxed);
        publish_stats(&state);
        return;
    }
    let g = Geo::new(s);
    let poses = display(s, g);
    let needed: Vec<_> = poses
        .iter()
        .enumerate()
        .filter_map(|(i, p)| need(s, g, i, *p))
        .collect();
    // A resized/day-changed projection may need a cold batch again. A
    // normal move with at most a few missing tiles gets the short budget.
    if needed.len() != poses.iter().filter(|p| !p.tray).count() {
        STATUS.store(3, Ordering::Relaxed);
        return;
    }
    if new {
        let hit = needed
            .iter()
            .filter(|n| state.entries.iter().any(|e| e.ready && e.key == n.key))
            .count();
        HITS.fetch_add(hit as u32, Ordering::Relaxed);
        state.budget = Duration::from_secs(if needed.len().saturating_sub(hit) > 8 {
            6
        } else {
            2
        });
    }
    if state.batch != 0 {
        return;
    }
    // Core authoritative ack is never gated on the optional quality cache.
    // Once raster is visible and authoritative frame acknowledged, only
    // warm the missing entries, at most BATCH per actual render.
    let all = needed
        .iter()
        .all(|n| state.entries.iter().any(|e| e.ready && e.key == n.key));
    if all {
        if !state.started {
            state.started = true;
            state.start = now.elapsed();
        }
        if state.visible {
            return;
        }
        show_final(
            &mut commands,
            &mut state,
            &mut proof,
            &mut meshes,
            &mut main,
            &mut slots,
            g,
            s,
            &needed,
        );
        publish_stats(&state);
        return;
    }
    let mut missing = Vec::new();
    for &n in &needed {
        if !state.entries.iter().any(|e| e.key == n.key)
            && !missing.iter().any(|m: &Need| m.key == n.key)
        {
            missing.push(n);
        }
    }
    if missing.is_empty() {
        return;
    }
    let final_batch = missing.len() <= BATCH;
    // A normal move/covered reveal with at most four missing public keys
    // renders them before the main cache quads in this same actual frame.
    // The old raster remains visible until cleanup verifies every pass.
    if PRESENTED.load(Ordering::Relaxed) < s.epoch && (!final_batch || state.entries.is_empty()) {
        return;
    }
    if !final_batch {
        if let Ok(mut c) = main.single_mut() {
            c.is_active = false;
        }
    }
    missing.truncate(BATCH);
    let contact = state
        .contact_mesh
        .get_or_insert_with(|| meshes.add(raw_glyph_mesh(glyph_geometry::contact_surface())))
        .clone();
    let mut targets = Vec::new();
    for n in missing {
        let bytes = u64::from(n.key.n).pow(2) * 17;
        while state.entries.len() >= MAX_ENTRIES
            || state.entries.iter().map(Entry::bytes).sum::<u64>() + bytes > MAX_BYTES
        {
            let evict = state
                .entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.ready && !needed.iter().any(|n| n.key == e.key))
                .min_by_key(|(_, e)| e.used)
                .map(|(i, _)| i);
            let Some(i) = evict else {
                cancel_warm(
                    &mut commands,
                    &mut images,
                    &mut resolve,
                    &mut state,
                    &mut proof,
                );
                if let Ok(mut c) = main.single_mut() {
                    c.is_active = s.active;
                }
                state.failed_profile = Some(profile);
                STATUS.store(3, Ordering::Relaxed);
                publish_stats(&state);
                return;
            };
            remove_entry(
                &mut commands,
                &mut images,
                &mut resolve,
                state.entries.swap_remove(i),
            );
        }
        state.clock += 1;
        let e = spawn_entry(
            &mut commands,
            &mut images,
            &mut resolve,
            &pal,
            &contact,
            g,
            n,
            targets.len(),
            state.clock,
        );
        targets.push((e.target.id(), n.key.n * 2, e.parts.clone()));
        state.entries.push(e);
        MISSES.fetch_add(1, Ordering::Relaxed);
    }
    state.serial = state.serial.wrapping_add(1).max(1);
    state.batch = state.serial;
    proof.serial = state.batch;
    proof.batch_epoch = s.epoch;
    ACTIVE_BATCH.store(state.batch, Ordering::Relaxed);
    proof.targets = targets;
    BATCHES.fetch_add(1, Ordering::Relaxed);
    if final_batch {
        show_final(
            &mut commands,
            &mut state,
            &mut proof,
            &mut meshes,
            &mut main,
            &mut slots,
            g,
            s,
            &needed,
        );
    }
    publish_stats(&state);
}
