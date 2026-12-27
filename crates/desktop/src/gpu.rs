//! wgpu presentation of the Cino UI material renderer; one texture, cached at size.
use std::sync::Arc;
use wgpu::*;
use winit::window::Window;

pub struct Gpu {
    _instance: Instance,
    surface: Surface<'static>,
    device: Device,
    queue: Queue,
    config: SurfaceConfiguration,
    pipeline: RenderPipeline,
    texture: Texture,
    group: BindGroup,
    pub adapter: String,
}
const SHADER: &str = r#"
@group(0) @binding(0) var image: texture_2d<f32>;
@vertex fn vertex(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> {
  let xy = array<vec2<f32>,3>(vec2(-1.,-1.),vec2(3.,-1.),vec2(-1.,3.));
  return vec4(xy[v],0.,1.);
}
@fragment fn fragment(@builtin(position) p: vec4<f32>) -> @location(0) vec4<f32> {
  return textureLoad(image,vec2<i32>(p.xy),0);
}
"#;
impl Gpu {
    pub async fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        // On Windows try D3D12 in isolation before the Vulkan fallback. A
        // software adapter is a final option, never an assumed discrete GPU.
        let backends = if cfg!(windows) {
            [Backends::DX12, Backends::VULKAN]
        } else {
            [Backends::VULKAN, Backends::GL]
        };
        let mut chosen = None;
        for fallback in [false, true] {
            for backend in backends {
                let mut descriptor = InstanceDescriptor::new_without_display_handle();
                descriptor.backends = backend;
                let instance = Instance::new(descriptor);
                let Ok(surface) = instance.create_surface(window.clone()) else {
                    continue;
                };
                let adapter = instance
                    .request_adapter(&RequestAdapterOptions {
                        power_preference: PowerPreference::LowPower,
                        force_fallback_adapter: fallback,
                        compatible_surface: Some(&surface),
                        apply_limit_buckets: false,
                    })
                    .await;
                if let Ok(adapter) = adapter {
                    chosen = Some((instance, surface, adapter));
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }
        let (instance, surface, adapter) = chosen.ok_or("No compatible GPU or software adapter")?;
        let info = adapter.get_info();
        let name = format!("{} / {:?}", info.name, info.backend);
        let (device, queue) = adapter
            .request_device(&DeviceDescriptor {
                label: Some("Dich-Tran"),
                required_features: Features::empty(),
                required_limits: Limits::downlevel_defaults().using_resolution(adapter.limits()),
                experimental_features: ExperimentalFeatures::disabled(),
                memory_hints: MemoryHints::MemoryUsage,
                trace: Trace::Off,
            })
            .await?;
        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("surface unsupported")?;
        let caps = surface.get_capabilities(&adapter);
        if let Some(format) = caps.formats.iter().copied().find(|f| f.is_srgb()) {
            config.format = format;
        }
        config.present_mode = PresentMode::Fifo;
        surface.configure(&device, &config);
        let shader = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Dich-Tran screen"),
            source: ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("Dich-Tran present"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: PrimitiveState::default(),
            depth_stencil: None,
            multisample: MultisampleState::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: PipelineCompilationOptions::default(),
                targets: &[Some(ColorTargetState {
                    format: config.format,
                    blend: None,
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let (texture, group) = Self::make_texture(&device, &pipeline, &config);
        Ok(Self {
            _instance: instance,
            surface,
            device,
            queue,
            config,
            pipeline,
            texture,
            group,
            adapter: name,
        })
    }
    fn make_texture(
        device: &Device,
        pipeline: &RenderPipeline,
        config: &SurfaceConfiguration,
    ) -> (Texture, BindGroup) {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("board RGBA"),
            size: Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: if config.format.is_srgb() {
                TextureFormat::Rgba8UnormSrgb
            } else {
                TextureFormat::Rgba8Unorm
            },
            usage: TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&TextureViewDescriptor::default());
        let group = device.create_bind_group(&BindGroupDescriptor {
            label: Some("board screen"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&view),
            }],
        });
        (texture, group)
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 || (self.config.width, self.config.height) == (w, h) {
            return;
        }
        self.config.width = w;
        self.config.height = h;
        self.surface.configure(&self.device, &self.config);
        (self.texture, self.group) = Self::make_texture(&self.device, &self.pipeline, &self.config);
    }
    pub fn present(&mut self, frame: &dt_render::Canvas) -> Result<bool, String> {
        if self.config.width != frame.width() || self.config.height != frame.height() {
            return Ok(false);
        }
        let output = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(s) | CurrentSurfaceTexture::Suboptimal(s) => s,
            CurrentSurfaceTexture::Outdated => {
                self.surface.configure(&self.device, &self.config);
                return Ok(false);
            }
            CurrentSurfaceTexture::Timeout | CurrentSurfaceTexture::Occluded => return Ok(false),
            CurrentSurfaceTexture::Lost => {
                return Err("GPU surface lost; reopen application".into())
            }
            CurrentSurfaceTexture::Validation => return Err("GPU surface validation failed".into()),
        };
        self.queue.write_texture(
            TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            frame.rgba(),
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width() * 4),
                rows_per_image: Some(frame.height()),
            },
            Extent3d {
                width: frame.width(),
                height: frame.height(),
                depth_or_array_layers: 1,
            },
        );
        let view = output
            .texture
            .create_view(&TextureViewDescriptor::default());
        let mut encoder = self
            .device
            .create_command_encoder(&CommandEncoderDescriptor {
                label: Some("board frame"),
            });
        {
            let attachments = [Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color::BLACK),
                    store: StoreOp::Store,
                },
            })];
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("board frame"),
                color_attachments: &attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(output);
        Ok(true)
    }
}
