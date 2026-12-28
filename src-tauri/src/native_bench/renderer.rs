use super::geometry::{
    build_fur_torus, build_geometry_knot, build_hud_font_atlas, build_material_texture_layer,
    build_pbr_grid, geometry_knot_core_index_count, material_texture_spec, InstanceData, Mat4,
    Vertex3D,
};
use super::shaders::{
    FUR_TORUS_WGSL, HUD_OVERLAY_WGSL, PBR_MESH_WGSL, SHADER_TUNNEL_WGSL, UPSCALER_WGSL,
};
use super::{
    emit_event, wgpu_backend_display_name, write_frames_csv, BenchScene, CsvMeta, FrameSample,
    NativeBenchConfig, NativeBenchEvent, NativeBenchResult, UpscalerMode,
};
use crate::stats::compute_gaming_summary;
use bytemuck::{Pod, Zeroable};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use wgpu::util::DeviceExt;

const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const TS_SLOTS: usize = 4;

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct SceneUniform {
    view_proj: [[f32; 4]; 4],
    model: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    time_quality: [f32; 4],
    resolution: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct UpscaleUniform {
    dims: [f32; 4],
    params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, Pod, Zeroable)]
struct HudUniform {
    metrics: [f32; 4],
    lines: [[u32; 4]; 16],
}

#[derive(Debug, Clone)]
pub struct HudUpdate {
    pub lines: [String; 4],
    pub progress_frac: f32,
}

fn pack_hud_lines(lines: &[String; 4]) -> [[u32; 4]; 16] {
    let mut packed = [[0u32; 4]; 16];
    for (line_idx, text) in lines.iter().enumerate() {
        let upper = text.to_ascii_uppercase();
        let bytes = upper.as_bytes();
        for col in 0..64usize {
            let ch = bytes.get(col).copied().unwrap_or(b' ');
            let sanitized = if (32..=95).contains(&ch) { ch } else { b' ' };
            let vec_idx = line_idx * 4 + (col / 16);
            let lane = (col / 4) % 4;
            let shift = (col % 4) * 8;
            packed[vec_idx][lane] |= (sanitized as u32) << shift;
        }
    }
    packed
}

struct TimestampSlot {
    resolve_buf: wgpu::Buffer,
    read_buf: wgpu::Buffer,
    /// 0 = idle, 1 = waiting for map callback, 2 = mapped ready, 3 = map error
    state: Arc<AtomicU8>,
    frame_id: Option<u64>,
}

struct TimestampRing {
    query_set: wgpu::QuerySet,
    period_ns: f64,
    slots: Vec<TimestampSlot>,
    next_slot: usize,
}

impl TimestampRing {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let query_set = device.create_query_set(&wgpu::QuerySetDescriptor {
            label: Some("tach_frame_timestamps"),
            ty: wgpu::QueryType::Timestamp,
            count: (TS_SLOTS * 2) as u32,
        });
        let slots = (0..TS_SLOTS)
            .map(|i| TimestampSlot {
                resolve_buf: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("tach_ts_resolve_{i}")),
                    size: 16,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                read_buf: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some(&format!("tach_ts_read_{i}")),
                    size: 16,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                state: Arc::new(AtomicU8::new(0)),
                frame_id: None,
            })
            .collect();
        Self {
            query_set,
            period_ns: queue.get_timestamp_period() as f64,
            slots,
            next_slot: 0,
        }
    }

    fn harvest_ready(&mut self, device: &wgpu::Device) -> Vec<(u64, f64)> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut ready = Vec::new();
        for slot in &mut self.slots {
            let st = slot.state.load(Ordering::Acquire);
            if st == 2 {
                if let Ok(data) = slot.read_buf.slice(..).get_mapped_range() {
                    if data.len() >= 16 {
                        let t0 = u64::from_le_bytes(data[0..8].try_into().unwrap_or([0; 8]));
                        let t1 = u64::from_le_bytes(data[8..16].try_into().unwrap_or([0; 8]));
                        if t1 >= t0 && self.period_ns > 0.0 {
                            let ms = ((t1 - t0) as f64 * self.period_ns) / 1_000_000.0;
                            if ms.is_finite() && (0.0..10_000.0).contains(&ms) {
                                if let Some(fid) = slot.frame_id {
                                    ready.push((fid, ms));
                                }
                            }
                        }
                    }
                    drop(data);
                }
                slot.read_buf.unmap();
                slot.frame_id = None;
                slot.state.store(0, Ordering::Release);
            } else if st == 3 {
                slot.frame_id = None;
                slot.state.store(0, Ordering::Release);
            }
        }
        ready
    }

    fn try_begin_slot(&mut self, frame_id: u64) -> Option<(usize, u32, u32)> {
        let idx = self.next_slot;
        let slot = &mut self.slots[idx];
        if slot.state.load(Ordering::Acquire) != 0 {
            return None;
        }
        slot.frame_id = Some(frame_id);
        self.next_slot = (self.next_slot + 1) % self.slots.len();
        let q0 = (idx * 2) as u32;
        Some((idx, q0, q0 + 1))
    }

    fn resolve_and_copy(&self, encoder: &mut wgpu::CommandEncoder, slot_idx: usize, q0: u32) {
        let slot = &self.slots[slot_idx];
        encoder.resolve_query_set(&self.query_set, q0..(q0 + 2), &slot.resolve_buf, 0);
        encoder.copy_buffer_to_buffer(&slot.resolve_buf, 0, &slot.read_buf, 0, 16);
    }

    fn schedule_map(&self, slot_idx: usize) {
        let slot = &self.slots[slot_idx];
        slot.state.store(1, Ordering::Release);
        let flag = slot.state.clone();
        slot.read_buf
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |res| {
                flag.store(if res.is_ok() { 2 } else { 3 }, Ordering::Release);
            });
    }
}

/// Applies harvested `(frame_id, gpu_active_ms)` timings onto their originating `FrameSample` entries.
pub fn apply_gpu_timings(
    samples: &mut [FrameSample],
    frame_to_sample: &HashMap<u64, usize>,
    timings: &[(u64, f64)],
) {
    for &(fid, ms) in timings {
        if let Some(&idx) = frame_to_sample.get(&fid) {
            if let Some(sample) = samples.get_mut(idx) {
                sample.gpu_active_ms = Some(ms);
            }
        }
    }
}

pub struct NativeRenderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub config: NativeBenchConfig,
    pub render_w: u32,
    pub render_h: u32,
    pub target_w: u32,
    pub target_h: u32,
    pub effective_msaa: u32,
    pub supports_timestamps: bool,
    target_format: wgpu::TextureFormat,
    target_is_srgb: bool,

    // Scene resources
    scene_uniform_buf: wgpu::Buffer,
    _material_tex: wgpu::Texture,
    material_layer_count: u32,
    scene_bind_group: wgpu::BindGroup,
    scene_pipeline: wgpu::RenderPipeline,
    vertex_buf: Option<wgpu::Buffer>,
    index_buf: Option<wgpu::Buffer>,
    instance_buf: Option<wgpu::Buffer>,
    total_index_count: u32,
    knot_core_index_count: u32,
    instance_count: u32,

    // Offscreen render targets
    _scene_tex: wgpu::Texture,
    scene_view: wgpu::TextureView,
    _msaa_tex: Option<wgpu::Texture>,
    msaa_view: Option<wgpu::TextureView>,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,

    // Upscaler & present blit resources
    _easu_tex: Option<wgpu::Texture>,
    easu_view: Option<wgpu::TextureView>,
    _output_tex: wgpu::Texture,
    output_view: wgpu::TextureView,

    _easu_uniform_buf: wgpu::Buffer,
    easu_bind_group: Option<wgpu::BindGroup>,
    upscale_uniform_buf: wgpu::Buffer,
    upscale_bind_group: wgpu::BindGroup,
    blit_uniform_buf: wgpu::Buffer,
    blit_bind_group: wgpu::BindGroup,

    easu_pipeline: Option<wgpu::RenderPipeline>,
    upscale_pipeline_offscreen: wgpu::RenderPipeline,
    upscale_pipeline_swap: wgpu::RenderPipeline,
    present_blit_pipeline: wgpu::RenderPipeline,

    // GPU HUD overlay
    hud_uniform_buf: wgpu::Buffer,
    hud_bind_group: wgpu::BindGroup,
    hud_pipeline: wgpu::RenderPipeline,
    _font_tex: wgpu::Texture,

    timestamps: Option<TimestampRing>,
}

fn resolve_effective_msaa(
    requested_msaa: u32,
    msaa4_supported: bool,
    adapter_name: &str,
) -> Result<u32, String> {
    if requested_msaa >= 4 {
        if !msaa4_supported {
            return Err(format!(
                "Selected GPU adapter '{adapter_name}' does not support 4x MSAA for benchmark render targets; switch MSAA to 1x (Off) or select another graphics API."
            ));
        }
        Ok(4)
    } else {
        Ok(1)
    }
}

impl NativeRenderer {
    pub fn new(
        adapter: &wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
        config: NativeBenchConfig,
        target_format: wgpu::TextureFormat,
        supports_timestamps: bool,
    ) -> Result<Self, String> {
        let max_dim = device.limits().max_texture_dimension_2d.clamp(320, 8192);
        let (target_w, target_h) = config.compute_output_resolution(max_dim);
        let (render_w, render_h) = config.compute_internal_resolution(max_dim);

        let color_flags = adapter.get_texture_format_features(OFFSCREEN_FORMAT).flags;
        let depth_flags = adapter.get_texture_format_features(DEPTH_FORMAT).flags;
        let adapter_info = adapter.get_info();
        let msaa4_ok = (cfg!(test) && adapter_info.backend == wgpu::Backend::Noop)
            || (color_flags.sample_count_supported(4) && depth_flags.sample_count_supported(4));
        let effective_msaa = resolve_effective_msaa(config.msaa, msaa4_ok, &adapter_info.name)?;
        let target_is_srgb = matches!(
            target_format,
            wgpu::TextureFormat::Rgba8UnormSrgb | wgpu::TextureFormat::Bgra8UnormSrgb
        );

        // --- Offscreen textures ---
        let scene_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tach_scene_color"),
            size: wgpu::Extent3d {
                width: render_w,
                height: render_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let scene_view = scene_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let (msaa_tex, msaa_view) = if effective_msaa > 1 {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("tach_scene_msaa"),
                size: wgpu::Extent3d {
                    width: render_w,
                    height: render_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: effective_msaa,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(tex), Some(view))
        } else {
            (None, None)
        };

        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tach_scene_depth"),
            size: wgpu::Extent3d {
                width: render_w,
                height: render_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: effective_msaa,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let output_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tach_output_color"),
            size: wgpu::Extent3d {
                width: target_w,
                height: target_h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output_view = output_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let (easu_tex, easu_view) = if config.upscaler == UpscalerMode::Fsr1 {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("tach_fsr1_easu"),
                size: wgpu::Extent3d {
                    width: target_w,
                    height: target_h,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: OFFSCREEN_FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(tex), Some(view))
        } else {
            (None, None)
        };

        // --- Scene pipeline ---
        let limits = device.limits();
        let (mat_dim, material_layer_count) = material_texture_spec(
            config.quality,
            limits.max_texture_dimension_2d,
            limits.max_texture_array_layers,
        );
        let material_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tach_material_tex_array"),
            size: wgpu::Extent3d {
                width: mat_dim,
                height: mat_dim,
                depth_or_array_layers: material_layer_count,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: Some(wgpu::TextureViewDimension::D2Array),
        });
        for layer in 0..material_layer_count {
            let pixels = build_material_texture_layer(mat_dim, layer);
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &material_tex,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(mat_dim * 4),
                    rows_per_image: Some(mat_dim),
                },
                wgpu::Extent3d {
                    width: mat_dim,
                    height: mat_dim,
                    depth_or_array_layers: 1,
                },
            );
        }
        let material_view = material_tex.create_view(&wgpu::TextureViewDescriptor {
            dimension: Some(wgpu::TextureViewDimension::D2Array),
            array_layer_count: Some(material_layer_count),
            ..Default::default()
        });
        let material_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tach_material_sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let scene_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tach_scene_uniform"),
            contents: bytemuck::bytes_of(&SceneUniform {
                view_proj: Mat4::identity().0,
                model: Mat4::identity().0,
                camera_pos: [0.0, 0.0, 5.0, 1.0],
                time_quality: [
                    0.0,
                    config.quality.level_u32() as f32,
                    material_layer_count as f32,
                    0.0,
                ],
                resolution: [render_w as f32, render_h as f32, target_w as f32, target_h as f32],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let scene_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tach_scene_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2Array,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let scene_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tach_scene_bg"),
            layout: &scene_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: scene_uniform_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&material_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&material_sampler),
                },
            ],
        });
        let scene_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tach_scene_pl"),
            bind_group_layouts: &[Some(&scene_bgl)],
            immediate_size: 0,
        });

        let (shader_src, vertex_entry, cull_mode, use_buffers) = match config.scene {
            BenchScene::FurTorus => (FUR_TORUS_WGSL, "vs_main", None, true),
            BenchScene::GeometryKnot | BenchScene::PbrGrid => {
                (PBR_MESH_WGSL, "vs_main", Some(wgpu::Face::Back), true)
            }
            BenchScene::ShaderTunnel => (SHADER_TUNNEL_WGSL, "vs_fullscreen", None, false),
        };
        let scene_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tach_scene_shader"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let vertex_buffers_storage = [Some(Vertex3D::LAYOUT), Some(InstanceData::LAYOUT)];
        let vertex_buffers: &[Option<wgpu::VertexBufferLayout<'_>>] = if use_buffers {
            &vertex_buffers_storage
        } else {
            &[]
        };

        let scene_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tach_scene_pipeline"),
            layout: Some(&scene_pl),
            vertex: wgpu::VertexState {
                module: &scene_shader,
                entry_point: Some(vertex_entry),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: vertex_buffers,
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH_FORMAT,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState {
                count: effective_msaa,
                mask: !0,
                alpha_to_coverage_enabled: false,
            },
            fragment: Some(wgpu::FragmentState {
                module: &scene_shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: OFFSCREEN_FORMAT,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let (vertex_buf, index_buf, instance_buf, total_index_count, knot_core_index_count, instance_count) =
            match config.scene {
                BenchScene::FurTorus => {
                    let (v, i, inst) = build_fur_torus(config.quality);
                    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_fur_vb"),
                        contents: bytemuck::cast_slice(&v),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_fur_ib"),
                        contents: bytemuck::cast_slice(&i),
                        usage: wgpu::BufferUsages::INDEX,
                    });
                    let instb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_fur_inst"),
                        contents: bytemuck::cast_slice(&inst),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (Some(vb), Some(ib), Some(instb), i.len() as u32, 0, inst.len() as u32)
                }
                BenchScene::GeometryKnot => {
                    let (v, i, inst) = build_geometry_knot(config.quality);
                    let core = geometry_knot_core_index_count(config.quality);
                    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_knot_vb"),
                        contents: bytemuck::cast_slice(&v),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_knot_ib"),
                        contents: bytemuck::cast_slice(&i),
                        usage: wgpu::BufferUsages::INDEX,
                    });
                    let instb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_knot_inst"),
                        contents: bytemuck::cast_slice(&inst),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (Some(vb), Some(ib), Some(instb), i.len() as u32, core, inst.len() as u32)
                }
                BenchScene::PbrGrid => {
                    let (v, i, inst) = build_pbr_grid(config.quality);
                    let vb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_grid_vb"),
                        contents: bytemuck::cast_slice(&v),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    let ib = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_grid_ib"),
                        contents: bytemuck::cast_slice(&i),
                        usage: wgpu::BufferUsages::INDEX,
                    });
                    let instb = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("tach_grid_inst"),
                        contents: bytemuck::cast_slice(&inst),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    (Some(vb), Some(ib), Some(instb), i.len() as u32, 0, inst.len() as u32)
                }
                BenchScene::ShaderTunnel => (None, None, None, 0, 0, 0),
            };

        // --- Upscaler / blit pipelines ---
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tach_linear_sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });

        let upscale_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tach_upscale_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let upscale_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tach_upscale_pl"),
            bind_group_layouts: &[Some(&upscale_bgl)],
            immediate_size: 0,
        });
        let upscale_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tach_upscale_shader"),
            source: wgpu::ShaderSource::Wgsl(UPSCALER_WGSL.into()),
        });

        let mk_fs_pipeline = |label: &str, entry: &str, format: wgpu::TextureFormat, blend: Option<wgpu::BlendState>| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&upscale_pl),
                vertex: wgpu::VertexState {
                    module: &upscale_shader,
                    entry_point: Some("vs_fullscreen"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &upscale_shader,
                    entry_point: Some(entry),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let main_entry = match config.upscaler {
            UpscalerMode::None => "fs_blit",
            UpscalerMode::Bilinear => "fs_bilinear",
            UpscalerMode::Bicubic => "fs_bicubic",
            UpscalerMode::Cas => "fs_cas",
            UpscalerMode::Fsr1 => "fs_fsr1_rcas",
        };

        let easu_pipeline = (config.upscaler == UpscalerMode::Fsr1)
            .then(|| mk_fs_pipeline("tach_easu", "fs_fsr1_easu", OFFSCREEN_FORMAT, None));
        let upscale_pipeline_offscreen =
            mk_fs_pipeline("tach_upscale_off", main_entry, OFFSCREEN_FORMAT, None);
        let upscale_pipeline_swap =
            mk_fs_pipeline("tach_upscale_swap", main_entry, target_format, None);
        let present_blit_pipeline =
            mk_fs_pipeline("tach_present_blit", "fs_blit", target_format, None);

        let easu_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tach_easu_u"),
            contents: bytemuck::bytes_of(&UpscaleUniform {
                dims: [render_w as f32, render_h as f32, target_w as f32, target_h as f32],
                params: [config.sharpness, 0.0, 1.0, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let easu_bind_group = (config.upscaler == UpscalerMode::Fsr1).then(|| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("tach_easu_bg"),
                layout: &upscale_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&scene_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: easu_uniform_buf.as_entire_binding(),
                    },
                ],
            })
        });

        let upscale_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tach_upscale_u"),
            contents: bytemuck::bytes_of(&UpscaleUniform {
                dims: if config.upscaler == UpscalerMode::Fsr1 {
                    [target_w as f32, target_h as f32, target_w as f32, target_h as f32]
                } else {
                    [render_w as f32, render_h as f32, target_w as f32, target_h as f32]
                },
                params: [config.sharpness, 0.0, 1.0, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let upscale_src_view = easu_view.as_ref().unwrap_or(&scene_view);
        let upscale_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tach_upscale_bg"),
            layout: &upscale_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(upscale_src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: upscale_uniform_buf.as_entire_binding(),
                },
            ],
        });

        let blit_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tach_blit_u"),
            contents: bytemuck::bytes_of(&UpscaleUniform {
                dims: [target_w as f32, target_h as f32, target_w as f32, target_h as f32],
                params: [0.0, if target_is_srgb { 1.0 } else { 0.0 }, 1.0, 1.0],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let blit_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tach_blit_bg"),
            layout: &upscale_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&output_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: blit_uniform_buf.as_entire_binding(),
                },
            ],
        });

        // --- GPU HUD overlay pipeline ---
        let (fw, fh, font_pixels) = build_hud_font_atlas();
        let font_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("tach_hud_font"),
            size: wgpu::Extent3d {
                width: fw,
                height: fh,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::R8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &font_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &font_pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(fw),
                rows_per_image: Some(fh),
            },
            wgpu::Extent3d {
                width: fw,
                height: fh,
                depth_or_array_layers: 1,
            },
        );
        let font_view = font_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let font_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("tach_hud_sampler"),
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        let hud_uniform_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("tach_hud_u"),
            contents: bytemuck::bytes_of(&HudUniform {
                metrics: [target_w as f32, target_h as f32, 0.0, if target_is_srgb { 1.0 } else { 0.0 }],
                lines: [[0; 4]; 16],
            }),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let hud_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("tach_hud_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        multisampled: false,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let hud_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("tach_hud_bg"),
            layout: &hud_bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&font_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&font_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: hud_uniform_buf.as_entire_binding(),
                },
            ],
        });
        let hud_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("tach_hud_pl"),
            bind_group_layouts: &[Some(&hud_bgl)],
            immediate_size: 0,
        });
        let hud_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("tach_hud_shader"),
            source: wgpu::ShaderSource::Wgsl(HUD_OVERLAY_WGSL.into()),
        });
        let hud_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("tach_hud_pipeline"),
            layout: Some(&hud_pl),
            vertex: wgpu::VertexState {
                module: &hud_shader,
                entry_point: Some("vs_fullscreen"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &hud_shader,
                entry_point: Some("fs_hud"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let timestamps = supports_timestamps.then(|| TimestampRing::new(&device, &queue));

        Ok(Self {
            device,
            queue,
            config,
            render_w,
            render_h,
            target_w,
            target_h,
            effective_msaa,
            supports_timestamps,
            target_format,
            target_is_srgb,
            scene_uniform_buf,
            _material_tex: material_tex,
            material_layer_count,
            scene_bind_group,
            scene_pipeline,
            vertex_buf,
            index_buf,
            instance_buf,
            total_index_count,
            knot_core_index_count,
            instance_count,
            _scene_tex: scene_tex,
            scene_view,
            _msaa_tex: msaa_tex,
            msaa_view,
            _depth_tex: depth_tex,
            depth_view,
            _easu_tex: easu_tex,
            easu_view,
            _output_tex: output_tex,
            output_view,
            _easu_uniform_buf: easu_uniform_buf,
            easu_bind_group,
            upscale_uniform_buf,
            upscale_bind_group,
            blit_uniform_buf,
            blit_bind_group,
            easu_pipeline,
            upscale_pipeline_offscreen,
            upscale_pipeline_swap,
            present_blit_pipeline,
            hud_uniform_buf,
            hud_bind_group,
            hud_pipeline,
            _font_tex: font_tex,
            timestamps,
        })
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    fn update_scene_uniform(&self, elapsed_s: f32) {
        let aspect = self.target_w as f32 / self.target_h.max(1) as f32;
        let (eye, target, model) = match self.config.scene {
            BenchScene::FurTorus => {
                let cam = [0.0, 1.35 + (elapsed_s * 0.4).sin() * 0.28, 4.95];
                let m = Mat4::rotate_y(elapsed_s * 0.85).multiply(Mat4::rotate_x(elapsed_s * 0.48 + 0.55));
                (cam, [0.0, 0.0, 0.0], m)
            }
            BenchScene::GeometryKnot => {
                let cam = [
                    (elapsed_s * 0.35).sin() * 5.1,
                    1.6 + (elapsed_s * 0.4).sin() * 0.6,
                    (elapsed_s * 0.35).cos() * 5.1,
                ];
                let m = Mat4::rotate_y(elapsed_s * 0.55).multiply(Mat4::rotate_z(elapsed_s * 0.22));
                (cam, [0.0, 0.0, 0.0], m)
            }
            BenchScene::PbrGrid => {
                let cam = [
                    (elapsed_s * 0.28).sin() * 8.2,
                    4.4 + (elapsed_s * 0.35).cos() * 0.65,
                    (elapsed_s * 0.28).cos() * 8.2,
                ];
                let m = Mat4::identity();
                (cam, [0.0, -0.35, 0.0], m)
            }
            BenchScene::ShaderTunnel => ([0.0, 0.0, -3.2], [0.0, 0.0, 0.0], Mat4::identity()),
        };

        let proj = Mat4::perspective_rh(52.0f32.to_radians(), aspect, 0.1, 64.0);
        let view = Mat4::look_at_rh(eye, target, [0.0, 1.0, 0.0]);
        let uniform = SceneUniform {
            view_proj: proj.multiply(view).0,
            model: model.0,
            camera_pos: [eye[0], eye[1], eye[2], 1.0],
            time_quality: [
                elapsed_s,
                self.config.quality.level_u32() as f32,
                self.material_layer_count as f32,
                0.0,
            ],
            resolution: [
                self.render_w as f32,
                self.render_h as f32,
                self.target_w as f32,
                self.target_h as f32,
            ],
        };
        self.queue
            .write_buffer(&self.scene_uniform_buf, 0, bytemuck::bytes_of(&uniform));
    }

    pub fn update_hud(&self, swap_w: u32, swap_h: u32, hud: &HudUpdate) {
        let uniform = HudUniform {
            metrics: [
                swap_w as f32,
                swap_h as f32,
                hud.progress_frac.clamp(0.0, 1.0),
                if self.target_is_srgb { 1.0 } else { 0.0 },
            ],
            lines: pack_hud_lines(&hud.lines),
        };
        self.queue
            .write_buffer(&self.hud_uniform_buf, 0, bytemuck::bytes_of(&uniform));
    }

    /// Blocks briefly for any in-flight GPU timestamp readbacks and harvests all ready timings.
    pub fn drain_timestamps(&mut self) -> Vec<(u64, f64)> {
        if let Some(ring) = self.timestamps.as_mut() {
            let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
            ring.harvest_ready(&self.device)
        } else {
            Vec::new()
        }
    }

    /// Executes all render passes for one frame (Scene -> Upscaler -> Optional Blit -> Optional HUD).
    /// Returns all ready `(frame_id, gpu_active_ms)` timings harvested from ring-buffered submissions.
    pub fn render_frame(
        &mut self,
        target_view: &wgpu::TextureView,
        swap_w: u32,
        swap_h: u32,
        elapsed_s: f32,
        hud_update: Option<&HudUpdate>,
        frame_id: u64,
    ) -> Vec<(u64, f64)> {
        let harvested_timings = self
            .timestamps
            .as_mut()
            .map(|ring| ring.harvest_ready(&self.device))
            .unwrap_or_default();

        self.update_scene_uniform(elapsed_s);
        if let Some(hud) = hud_update {
            self.update_hud(swap_w, swap_h, hud);
        }

        let direct_to_swap = swap_w == self.target_w && swap_h == self.target_h;
        let out_srgb_flag = if direct_to_swap && self.target_is_srgb {
            1.0
        } else {
            0.0
        };
        let upscale_dims = if self.config.upscaler == UpscalerMode::Fsr1 {
            [self.target_w as f32, self.target_h as f32, self.target_w as f32, self.target_h as f32]
        } else {
            [self.render_w as f32, self.render_h as f32, self.target_w as f32, self.target_h as f32]
        };
        let up_uniform = UpscaleUniform {
            dims: upscale_dims,
            params: [self.config.sharpness, out_srgb_flag, 1.0, 1.0],
        };
        self.queue
            .write_buffer(&self.upscale_uniform_buf, 0, bytemuck::bytes_of(&up_uniform));

        if !direct_to_swap {
            let src_aspect = self.target_w as f32 / self.target_h.max(1) as f32;
            let dst_aspect = swap_w as f32 / swap_h.max(1) as f32;
            let (sx, sy) = if src_aspect > dst_aspect {
                (1.0, dst_aspect / src_aspect)
            } else {
                (src_aspect / dst_aspect, 1.0)
            };
            let blit_u = UpscaleUniform {
                dims: [self.target_w as f32, self.target_h as f32, swap_w as f32, swap_h as f32],
                params: [0.0, if self.target_is_srgb { 1.0 } else { 0.0 }, sx, sy],
            };
            self.queue
                .write_buffer(&self.blit_uniform_buf, 0, bytemuck::bytes_of(&blit_u));
        }

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("tach_frame_encoder"),
            });

        let ts_slot = self
            .timestamps
            .as_mut()
            .and_then(|ring| ring.try_begin_slot(frame_id));

        let end_on_hud = self.config.show_overlay;
        let end_on_blit = !end_on_hud && !direct_to_swap;
        let end_on_upscale = !end_on_hud && direct_to_swap;

        // Pass 1: 3D scene rasterization at exact internal render resolution
        {
            let ts_writes = ts_slot.and_then(|(_, q0, _)| {
                self.timestamps.as_ref().map(|ring| wgpu::RenderPassTimestampWrites {
                    query_set: &ring.query_set,
                    beginning_of_pass_write_index: Some(q0),
                    end_of_pass_write_index: None,
                })
            });
            let (color_view, resolve_target) = match self.msaa_view.as_ref() {
                Some(mv) => (mv, Some(&self.scene_view)),
                None => (&self.scene_view, None),
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tach_scene_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color_view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.025,
                            g: 0.032,
                            b: 0.052,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.scene_pipeline);
            pass.set_bind_group(0, &self.scene_bind_group, &[]);
            match self.config.scene {
                BenchScene::ShaderTunnel => {
                    pass.draw(0..3, 0..1);
                }
                BenchScene::GeometryKnot => {
                    if let (Some(vb), Some(ib), Some(instb)) =
                        (&self.vertex_buf, &self.index_buf, &self.instance_buf)
                    {
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_vertex_buffer(1, instb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..self.knot_core_index_count, 0, 0..1);
                        if self.instance_count > 1 {
                            pass.draw_indexed(
                                self.knot_core_index_count..self.total_index_count,
                                0,
                                1..self.instance_count,
                            );
                        }
                    }
                }
                BenchScene::FurTorus | BenchScene::PbrGrid => {
                    if let (Some(vb), Some(ib), Some(instb)) =
                        (&self.vertex_buf, &self.index_buf, &self.instance_buf)
                    {
                        pass.set_vertex_buffer(0, vb.slice(..));
                        pass.set_vertex_buffer(1, instb.slice(..));
                        pass.set_index_buffer(ib.slice(..), wgpu::IndexFormat::Uint32);
                        pass.draw_indexed(0..self.total_index_count, 0, 0..self.instance_count);
                    }
                }
            }
        }

        // Pass 2A: Optional FSR1 EASU pass
        if let (Some(easu_pipe), Some(easu_bg), Some(easu_v)) = (
            self.easu_pipeline.as_ref(),
            self.easu_bind_group.as_ref(),
            self.easu_view.as_ref(),
        ) {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tach_easu_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: easu_v,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(easu_pipe);
            pass.set_bind_group(0, easu_bg, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 2B: Upscaler / sharpening / blit pass
        {
            let ts_writes = if end_on_upscale {
                ts_slot.and_then(|(_, _, q1)| {
                    self.timestamps.as_ref().map(|ring| wgpu::RenderPassTimestampWrites {
                        query_set: &ring.query_set,
                        beginning_of_pass_write_index: None,
                        end_of_pass_write_index: Some(q1),
                    })
                })
            } else {
                None
            };
            let (dst_view, pipe) = if direct_to_swap {
                (target_view, &self.upscale_pipeline_swap)
            } else {
                (&self.output_view, &self.upscale_pipeline_offscreen)
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tach_upscale_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: dst_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(pipe);
            pass.set_bind_group(0, &self.upscale_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 3: Aspect-preserving blit when monitor swapchain size differs from target resolution
        if !direct_to_swap {
            let ts_writes = if end_on_blit {
                ts_slot.and_then(|(_, _, q1)| {
                    self.timestamps.as_ref().map(|ring| wgpu::RenderPassTimestampWrites {
                        query_set: &ring.query_set,
                        beginning_of_pass_write_index: None,
                        end_of_pass_write_index: Some(q1),
                    })
                })
            } else {
                None
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tach_present_blit_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.present_blit_pipeline);
            pass.set_bind_group(0, &self.blit_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        // Pass 4: Optional GPU HUD overlay
        if self.config.show_overlay {
            let ts_writes = if end_on_hud {
                ts_slot.and_then(|(_, _, q1)| {
                    self.timestamps.as_ref().map(|ring| wgpu::RenderPassTimestampWrites {
                        query_set: &ring.query_set,
                        beginning_of_pass_write_index: None,
                        end_of_pass_write_index: Some(q1),
                    })
                })
            } else {
                None
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("tach_hud_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: ts_writes,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.hud_pipeline);
            pass.set_bind_group(0, &self.hud_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }

        if let (Some(ring), Some((slot_idx, q0, _))) = (self.timestamps.as_ref(), ts_slot) {
            ring.resolve_and_copy(&mut encoder, slot_idx, q0);
        }

        self.queue.submit(Some(encoder.finish()));

        if let (Some(ring), Some((slot_idx, _, _))) = (self.timestamps.as_ref(), ts_slot) {
            ring.schedule_map(slot_idx);
        }

        harvested_timings
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build_hud_lines(
    api_name: &str,
    scene_name: &str,
    render_w: u32,
    render_h: u32,
    target_w: u32,
    target_h: u32,
    upscaler: &str,
    phase: &str,
    fps: f64,
    ft_ms: f64,
    elapsed_s: f64,
    total_s: f64,
) -> [String; 4] {
    [
        format!("TACH RASTER BENCH | {api_name} | {scene_name}"),
        format!("RENDER {render_w}X{render_h} -> {target_w}X{target_h} | {upscaler}"),
        format!("FPS {fps:6.1} | FT {ft_ms:5.2} MS | {phase}"),
        format!("ELAPSED {elapsed_s:4.1}S / {total_s:4.1}S | ESC TO ABORT"),
    ]
}

/// Runs the native benchmark renderer completely offscreen (used for CLI smoke tests and CI verification).
pub fn run_headless_worker(
    config: NativeBenchConfig,
    csv_path: &Path,
    out_path: &Path,
    max_frames: Option<u64>,
) -> Result<NativeBenchResult, String> {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = config.api.to_wgpu_backends();
    desc.flags = wgpu::InstanceFlags::empty();
    let instance = wgpu::Instance::new(desc);

    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        apply_limit_buckets: false,
    }))
    .or_else(|_| {
        // Fallback allows headless Linux VMs with Mesa lavapipe/llvmpipe to execute smoke checks.
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: true,
            apply_limit_buckets: false,
        }))
    })
    .map_err(|e| format!("No compatible {} GPU adapter found: {e}", config.api.display_name()))?;

    let info = adapter.get_info();
    let supports_ts = adapter.features().contains(wgpu::Features::TIMESTAMP_QUERY);
    let required_features = if supports_ts {
        wgpu::Features::TIMESTAMP_QUERY
    } else {
        wgpu::Features::empty()
    };

    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("tach_headless_device"),
        required_features,
        required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
        experimental_features: wgpu::ExperimentalFeatures::default(),
        memory_hints: wgpu::MemoryHints::Performance,
        trace: wgpu::Trace::Off,
        default_queue: wgpu::QueueDescriptor::default(),
    }))
    .map_err(|e| format!("Failed creating wgpu device: {e}"))?;

    let mut renderer = NativeRenderer::new(
        &adapter,
        device,
        queue,
        config.clone(),
        OFFSCREEN_FORMAT,
        supports_ts,
    )?;

    let target_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("tach_headless_target"),
        size: wgpu::Extent3d {
            width: renderer.target_w,
            height: renderer.target_h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: OFFSCREEN_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let api_name = wgpu_backend_display_name(info.backend).to_string();
    let upscaler_label = config.upscaler_summary_label();
    emit_event(&NativeBenchEvent::Started {
        api: api_name.clone(),
        adapter: info.name.clone(),
        render_resolution: format!("{}x{}", renderer.render_w, renderer.render_h),
        output_resolution: format!("{}x{}", renderer.target_w, renderer.target_h),
        upscaler: upscaler_label.clone(),
        warmup_s: config.warmup_s,
        duration_s: config.duration_s,
    });

    let start = Instant::now();
    let mut last_frame_end = Instant::now();
    let mut last_emit = Instant::now();
    let mut samples: Vec<FrameSample> = Vec::new();
    let mut frame_to_sample: HashMap<u64, usize> = HashMap::new();
    let mut measuring_started_emitted = false;
    let mut total_frames = 0u64;
    let mut next_frame_id = 0u64;
    let target_frames = max_frames.unwrap_or(u64::MAX);
    let warmup_dur = if max_frames.is_some() {
        Duration::ZERO
    } else {
        Duration::from_secs(config.warmup_s as u64)
    };
    let measure_dur = Duration::from_secs(config.duration_s as u64);

    loop {
        let elapsed = start.elapsed();
        let in_warmup = elapsed < warmup_dur;
        if !in_warmup && !measuring_started_emitted {
            measuring_started_emitted = true;
            emit_event(&NativeBenchEvent::MeasuringStarted);
        }
        let phase = if in_warmup { "WARMUP" } else { "MEASURING" };
        let measured_elapsed = elapsed.saturating_sub(warmup_dur);
        let prog = if in_warmup {
            0.0
        } else {
            (measured_elapsed.as_secs_f64() / measure_dur.as_secs_f64().max(1.0)).clamp(0.0, 1.0)
        } as f32;

        let rolling_fps = samples
            .last()
            .map(|s| if s.frame_time_ms > 0.0 { 1000.0 / s.frame_time_ms } else { 0.0 })
            .unwrap_or(0.0);
        let rolling_ft = samples.last().map(|s| s.frame_time_ms).unwrap_or(0.0);
        let hud = HudUpdate {
            lines: build_hud_lines(
                &api_name,
                config.scene.display_name(),
                renderer.render_w,
                renderer.render_h,
                renderer.target_w,
                renderer.target_h,
                &upscaler_label,
                phase,
                rolling_fps,
                rolling_ft,
                measured_elapsed.as_secs_f64(),
                config.duration_s as f64,
            ),
            progress_frac: prog,
        };

        let frame_id = next_frame_id;
        next_frame_id += 1;
        let timings = renderer.render_frame(
            &target_view,
            renderer.target_w,
            renderer.target_h,
            elapsed.as_secs_f32(),
            Some(&hud),
            frame_id,
        );
        apply_gpu_timings(&mut samples, &frame_to_sample, &timings);
        let _ = renderer.device.poll(wgpu::PollType::wait_indefinitely());

        let now = Instant::now();
        let dt_ms = now.duration_since(last_frame_end).as_secs_f64() * 1000.0;
        last_frame_end = now;
        total_frames += 1;

        if !in_warmup && dt_ms.is_finite() && dt_ms > 0.0 {
            let sample_idx = samples.len();
            samples.push(FrameSample {
                frame_time_ms: dt_ms,
                gpu_active_ms: None,
            });
            frame_to_sample.insert(frame_id, sample_idx);
        }

        if now.duration_since(last_emit) >= Duration::from_millis(250) {
            last_emit = now;
            emit_event(&NativeBenchEvent::Progress {
                phase: phase.to_ascii_lowercase(),
                elapsed_s: measured_elapsed.as_secs_f64(),
                total_s: config.duration_s as f64,
                fps: rolling_fps,
                frame_time_ms: rolling_ft,
                frames: samples.len() as u64,
            });
        }

        if total_frames >= target_frames || (!in_warmup && measured_elapsed >= measure_dur) {
            break;
        }
    }

    let final_timings = renderer.drain_timestamps();
    apply_gpu_timings(&mut samples, &frame_to_sample, &final_timings);

    let meta = CsvMeta {
        api_name: api_name.clone(),
        scene_key: config.scene.as_key().to_string(),
        present_mode: "Headless".to_string(),
        sync_interval: 0,
        render_width: renderer.render_w,
        render_height: renderer.render_h,
        output_width: renderer.target_w,
        output_height: renderer.target_h,
        upscaler_label,
    };
    write_frames_csv(csv_path, &meta, &samples)?;

    let fts: Vec<f64> = samples.iter().map(|s| s.frame_time_ms).collect();
    let gpu_acts: Vec<f64> = samples
        .iter()
        .map(|s| s.gpu_active_ms.unwrap_or(f64::NAN))
        .collect();
    let summary = compute_gaming_summary(&fts, &gpu_acts, 0.0);
    let result = NativeBenchResult::from_summary(
        &config,
        &meta,
        &info.name,
        &info.driver_info,
        supports_ts,
        renderer.effective_msaa,
        false,
        csv_path,
        &summary,
    );
    if let Some(parent) = out_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating output directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(&result)
        .map_err(|e| format!("Failed serializing result JSON: {e}"))?;
    std::fs::write(out_path, json).map_err(|e| format!("Failed writing result JSON: {e}"))?;

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::native_bench::QualityTier;

    #[test]
    fn validates_all_scenes_upscalers_msaa_and_hud_on_noop_backend() {
        let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
        desc.backends = wgpu::Backends::NOOP;
        desc.backend_options.noop = wgpu::NoopBackendOptions {
            enable: true,
            ..Default::default()
        };
        let instance = wgpu::Instance::new(desc);
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .expect("noop adapter should be available");

        let scenes = [
            BenchScene::FurTorus,
            BenchScene::GeometryKnot,
            BenchScene::ShaderTunnel,
            BenchScene::PbrGrid,
        ];
        let upscalers = [
            UpscalerMode::None,
            UpscalerMode::Bilinear,
            UpscalerMode::Bicubic,
            UpscalerMode::Cas,
            UpscalerMode::Fsr1,
        ];

        for scene in scenes {
            for upscaler in upscalers {
                for msaa in [1u32, 4u32] {
                    let (device, queue) =
                        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                            label: Some("tach_test_device"),
                            required_features: wgpu::Features::empty(),
                            required_limits: wgpu::Limits::downlevel_defaults(),
                            experimental_features: wgpu::ExperimentalFeatures::default(),
                            memory_hints: wgpu::MemoryHints::Performance,
                            trace: wgpu::Trace::Off,
                            default_queue: wgpu::QueueDescriptor::default(),
                        }))
                        .expect("noop device");

                    let cfg = NativeBenchConfig {
                        scene,
                        quality: QualityTier::Low,
                        resolution: "640x360".to_string(),
                        render_scale_pct: if upscaler == UpscalerMode::None { 100 } else { 67 },
                        upscaler,
                        msaa,
                        show_overlay: true,
                        ..Default::default()
                    };

                    let mut renderer = NativeRenderer::new(
                        &adapter,
                        device,
                        queue,
                        cfg,
                        wgpu::TextureFormat::Rgba8UnormSrgb,
                        false,
                    )
                    .expect("renderer init should compile all WGSL shaders cleanly");

                    let target_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("tach_test_target"),
                        size: wgpu::Extent3d {
                            width: 640,
                            height: 360,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());
                    let hud = HudUpdate {
                        lines: build_hud_lines(
                            "Vulkan",
                            scene.display_name(),
                            renderer.render_w,
                            renderer.render_h,
                            640,
                            360,
                            "TEST",
                            "MEASURING",
                            120.0,
                            8.33,
                            1.0,
                            10.0,
                        ),
                        progress_frac: 0.25,
                    };
                    let _ = renderer.render_frame(&view, 640, 360, 0.5, Some(&hud), 0);
                    // Also exercise the aspect-preserving Present Blit path (swap != target)
                    let blit_tex = renderer.device.create_texture(&wgpu::TextureDescriptor {
                        label: Some("tach_test_blit_target"),
                        size: wgpu::Extent3d {
                            width: 800,
                            height: 450,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: wgpu::TextureFormat::Rgba8UnormSrgb,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                        view_formats: &[],
                        texture_binding_view_dimension: None,
                    });
                    let blit_view = blit_tex.create_view(&wgpu::TextureViewDescriptor::default());
                    let _ = renderer.render_frame(&blit_view, 800, 450, 0.75, Some(&hud), 1);
                }
            }
        }
    }

    #[test]
    fn applies_gpu_timings_by_frame_id_preserving_nan_pairing() {
        let mut samples = vec![
            FrameSample {
                frame_time_ms: 10.0,
                gpu_active_ms: None,
            },
            FrameSample {
                frame_time_ms: 20.0,
                gpu_active_ms: None,
            },
            FrameSample {
                frame_time_ms: 40.0,
                gpu_active_ms: None,
            },
        ];
        let mut frame_to_sample = HashMap::new();
        frame_to_sample.insert(10, 0);
        frame_to_sample.insert(11, 1);
        frame_to_sample.insert(12, 2);

        // Delayed timing arrives for frame 12 (40ms frame, 20ms GPU = 50% busy), frame 11 missing.
        apply_gpu_timings(&mut samples, &frame_to_sample, &[(99, 5.0), (12, 20.0)]);
        assert_eq!(samples[0].gpu_active_ms, None);
        assert_eq!(samples[1].gpu_active_ms, None);
        assert_eq!(samples[2].gpu_active_ms, Some(20.0));

        let fts: Vec<f64> = samples.iter().map(|s| s.frame_time_ms).collect();
        let gpu_acts: Vec<f64> = samples
            .iter()
            .map(|s| s.gpu_active_ms.unwrap_or(f64::NAN))
            .collect();
        let summary = compute_gaming_summary(&fts, &gpu_acts, 200.0);
        assert!((summary.gpu_busy_pct - 50.0).abs() < 0.01);
    }

    #[test]
    fn rejects_unsupported_4x_msaa_instead_of_silently_downgrading() {
        assert!(resolve_effective_msaa(4, false, "TestGL").is_err());
        assert_eq!(resolve_effective_msaa(4, true, "TestVK").unwrap(), 4);
        assert_eq!(resolve_effective_msaa(1, false, "TestGL").unwrap(), 1);
    }
}
