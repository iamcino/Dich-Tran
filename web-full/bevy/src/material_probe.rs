//! Cold-only actual material pipeline preparation on an isolated tiny view.
//! No game state, private code, or presentation authority in this probe.
use super::*;
use bevy::{
    asset::AssetId,
    camera::{NormalizedRenderTarget, RenderTarget, visibility::RenderLayers},
    core_pipeline::core_3d::{AlphaMask3d, Opaque3d, Transparent3d},
    render::{
        batching::NoAutomaticBatching,
        camera::ExtractedCamera,
        render_phase::{ViewBinnedRenderPhases, ViewSortedRenderPhases},
        render_resource::CachedPipelineState,
        view::{ExtractedView, RenderVisibleEntities, ViewTarget},
    },
};
const SIDE: u32 = 64;
const LAYER: usize = 11;
static STATUS: AtomicU32 = AtomicU32::new(0); // dormant, warming, verified, failed
static PARTS: AtomicU32 = AtomicU32::new(0);
static READY_MS: AtomicU32 = AtomicU32::new(0);
static CAMERA_COUNT: AtomicU32 = AtomicU32::new(0);
#[derive(Resource, Clone, Default)]
pub struct ProbeProof {
    target: Option<AssetId<Image>>,
    parts: Vec<Entity>,
}
impl ExtractResource<RenderApp> for ProbeProof {
    type Source = Self;
    fn extract_resource(s: &Self) -> Self {
        s.clone()
    }
}
#[derive(Resource, Default)]
pub struct ProbeState {
    target: Option<Handle<Image>>,
    camera: Option<Entity>,
    start: Duration,
}
pub fn allows_core_ack() -> bool {
    !cfg!(target_arch = "wasm32") || STATUS.load(Ordering::Relaxed) >= 2
}
pub fn diagnostics() -> [u32; 4] {
    [
        STATUS.load(Ordering::Relaxed),
        PARTS.load(Ordering::Relaxed),
        CAMERA_COUNT.load(Ordering::Relaxed),
        READY_MS.load(Ordering::Relaxed),
    ]
}
fn retire(
    c: &mut Commands,
    state: &mut ProbeState,
    proof: &mut ProbeProof,
    images: &mut Assets<Image>,
) {
    if let Some(e) = state.camera.take() {
        c.entity(e).despawn();
    }
    for e in proof.parts.drain(..) {
        c.entity(e).despawn();
    }
    if let Some(h) = state.target.take() {
        images.remove(h.id());
    }
    proof.target = None;
    CAMERA_COUNT.store(0, Ordering::Relaxed);
}
pub fn update_probe(
    mut commands: Commands,
    current: Res<Current>,
    palette: Option<Res<Palette>>,
    mut state: ResMut<ProbeState>,
    mut proof: ResMut<ProbeProof>,
    mut images: ResMut<Assets<Image>>,
    now: Res<Time<Real>>,
) {
    if !cfg!(target_arch = "wasm32") {
        return;
    }
    let status = STATUS.load(Ordering::Relaxed);
    if status >= 2 {
        if state.camera.is_some() {
            retire(&mut commands, &mut state, &mut proof, &mut images);
        }
        return;
    }
    let active = current.0.as_ref().is_some_and(|s| s.active);
    if !active {
        if state.camera.is_some() {
            retire(&mut commands, &mut state, &mut proof, &mut images);
            STATUS.store(0, Ordering::Relaxed);
        }
        return;
    }
    if status == 1 {
        if now.elapsed().saturating_sub(state.start) > Duration::from_secs(6) {
            retire(&mut commands, &mut state, &mut proof, &mut images);
            STATUS.store(3, Ordering::Relaxed);
        }
        return;
    }
    let Some(pal) = palette else {
        return;
    };
    let target = images.add(Image::new_target_texture(
        SIDE,
        SIDE,
        TextureFormat::Rgba8UnormSrgb,
        None,
    ));
    let layer = RenderLayers::layer(LAYER);
    let camera = commands
        .spawn((
            Camera3d::default(),
            RenderTarget::from(target.clone()),
            Camera {
                order: -10,
                clear_color: bevy::camera::ClearColorConfig::Custom(Color::NONE),
                ..default()
            },
            Tonemapping::SomewhatBoringDisplayTransform,
            DebandDither::Disabled,
            Fxaa {
                enabled: false,
                edge_threshold: Sensitivity::Low,
                edge_threshold_min: Sensitivity::Low,
            },
            Msaa::Sample4,
            Projection::from(OrthographicProjection {
                scaling_mode: ScalingMode::FixedVertical {
                    viewport_height: 9.,
                },
                ..OrthographicProjection::default_3d()
            }),
            Transform::from_xyz(0., 15., 8.).looking_at(Vec3::ZERO, Vec3::Y),
            layer.clone(),
        ))
        .id();
    let mut pairs = Vec::new();
    // Real nonporcelain meshes and actual material variants; only public
    // representative code 1 and neutral cover code 8. No hidden identities.
    for k in 1..4 {
        for code in [1, -1] {
            let id = code_idx(code);
            pairs.push((
                pal.discs[1].clone(),
                pal.body[k][usize::from(code < 0)].clone(),
            ));
            pairs.push((pal.face_meshes[1].clone(), pal.faces[k][id].clone()));
            pairs.push((pal.glyph_caps[id].clone(), pal.inks[k][id].clone()));
            pairs.push((pal.glyph_edges[id].clone(), pal.edges[k][id].clone()));
        }
        pairs.push((pal.face_meshes[1].clone(), pal.inks[k][code_idx(8)].clone()));
    }
    for (n, (mesh, material)) in pairs.into_iter().enumerate() {
        let x = (n % 6) as f32 - 2.5;
        let z = (n / 6) as f32 - 2.;
        proof.parts.push(
            commands
                .spawn((
                    Mesh3d(mesh),
                    MeshMaterial3d(material),
                    Transform::from_xyz(x, 0., z),
                    Visibility::Visible,
                    layer.clone(),
                    NoAutomaticBatching,
                ))
                .id(),
        );
    }
    proof.target = Some(target.id());
    state.target = Some(target);
    state.camera = Some(camera);
    state.start = now.elapsed();
    PARTS.store(proof.parts.len() as u32, Ordering::Relaxed);
    CAMERA_COUNT.store(1, Ordering::Relaxed);
    STATUS.store(1, Ordering::Relaxed);
}
pub fn ack_probe(
    proof: Res<ProbeProof>,
    pipelines: Res<PipelineCache>,
    views: Query<(
        &ExtractedCamera,
        &ViewTarget,
        &RenderVisibleEntities,
        &ExtractedView,
        &Msaa,
    )>,
    opaque: Res<ViewBinnedRenderPhases<Opaque3d>>,
    alpha: Res<ViewBinnedRenderPhases<AlphaMask3d>>,
    transparent: Res<ViewSortedRenderPhases<Transparent3d>>,
) {
    if STATUS.load(Ordering::Relaxed) != 1 {
        return;
    }
    let Some(target) = proof.target else {
        return;
    };
    if FAILED.load(Ordering::Relaxed) != 0
        || pipelines
            .pipelines()
            .any(|p| matches!(p.state, CachedPipelineState::Err(_)))
    {
        STATUS.store(3, Ordering::Relaxed);
        return;
    }
    if pipelines.waiting_pipelines().next().is_some() {
        return;
    }
    // The view formats and actual sample count are part of the PBR pipeline
    // key; the tiny target must warm the same variant as the real board.
    let Some((_, main_target, _, main_view, main_msaa)) = views
        .iter()
        .find(|(c, _, _, _, _)| matches!(&c.target, Some(NormalizedRenderTarget::Window(_))))
    else {
        return;
    };
    if !proof.parts.is_empty()
        && views.iter().any(|(c, probe_target, v, view, msaa)| {
            matches!(&c.target,Some(NormalizedRenderTarget::Image(t)) if t.handle.id()==target)
                && c.physical_viewport_size == Some(UVec2::splat(SIDE))
                && view.target_format == main_view.target_format
                && probe_target.main_texture_format() == main_target.main_texture_format()
                && msaa.samples() == main_msaa.samples()
                && view.invert_culling == main_view.invert_culling
                && proof.parts.iter().all(|&e| {
                    tile_cache::seen(v, e)
                        && (tile_cache::binned_has(&opaque, view, e)
                            || tile_cache::binned_has(&alpha, view, e)
                            || tile_cache::transparent_has(&transparent, view, e, &pipelines))
                })
        })
    {
        #[cfg(target_arch = "wasm32")]
        READY_MS.store(
            web_sys::window()
                .and_then(|w| w.performance())
                .map(|p| p.now().ceil() as u32)
                .unwrap_or(0),
            Ordering::Relaxed,
        );
        STATUS.store(2, Ordering::Relaxed);
    }
}
