use bytemuck::{Pod, Zeroable};
use raw_window_handle::{
    RawDisplayHandle, RawWindowHandle, Win32WindowHandle, WindowsDisplayHandle,
};
use std::collections::HashMap;
use std::num::NonZeroIsize;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Copy, Clone, Pod, Zeroable)]
struct Uniforms {
    time: f32,
    width: f32,
    height: f32,
    scene_id: u32,
    overlay_id: u32,
    has_image: u32,
    img_aspect: f32,
    speed: f32,
}

#[derive(Debug, Clone)]
pub enum ShaderTarget {
    Scene {
        scene_id: u32,
    },
    LiveImage {
        image_path: PathBuf,
        overlay_id: u32,
    },
}

enum EngineMsg {
    SetMonitor {
        monitor_index: usize,
        hwnd: isize,
        width: u32,
        height: u32,
        target: ShaderTarget,
    },
    SetPaused {
        monitor_index: usize,
        paused: bool,
    },
    SetParams {
        fps_cap: u32,
        speed: f32,
    },
    StopMonitor {
        monitor_index: usize,
    },
    StopAll,
    Shutdown,
}

pub struct ShaderEngine {
    tx: Option<Sender<EngineMsg>>,
    playing_flags: HashMap<usize, bool>,
}

impl ShaderEngine {
    pub fn new() -> Self {
        Self {
            tx: None,
            playing_flags: HashMap::new(),
        }
    }

    fn ensure_thread(&mut self) -> &Sender<EngineMsg> {
        if self.tx.is_none() {
            let (tx, rx) = mpsc::channel::<EngineMsg>();
            thread::spawn(move || {
                run_render_loop(rx);
            });
            self.tx = Some(tx);
        }
        self.tx.as_ref().unwrap()
    }

    pub fn start_on_monitor(
        &mut self,
        monitor_index: usize,
        hwnd: isize,
        width: u32,
        height: u32,
        target: ShaderTarget,
        fps_cap: u32,
        speed: f32,
    ) -> Result<(), String> {
        let tx = self.ensure_thread();
        let _ = tx.send(EngineMsg::SetParams { fps_cap, speed });
        tx.send(EngineMsg::SetMonitor {
            monitor_index,
            hwnd,
            width: width.max(1),
            height: height.max(1),
            target,
        })
        .map_err(|e| format!("Error enviando escena a GPU: {e}"))?;
        self.playing_flags.insert(monitor_index, true);
        Ok(())
    }

    pub fn set_paused(&mut self, monitor_index: usize, paused: bool) {
        if let Some(flag) = self.playing_flags.get_mut(&monitor_index) {
            if *flag == !paused {
                return;
            }
            *flag = !paused;
        } else {
            return;
        }
        if let Some(tx) = &self.tx {
            let _ = tx.send(EngineMsg::SetPaused {
                monitor_index,
                paused,
            });
        }
    }

    pub fn is_playing(&self, monitor_index: usize) -> bool {
        self.playing_flags
            .get(&monitor_index)
            .copied()
            .unwrap_or(false)
    }

    pub fn update_params(&mut self, fps_cap: u32, speed: f32) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(EngineMsg::SetParams { fps_cap, speed });
        }
    }

    pub fn stop_monitor(&mut self, monitor_index: usize) {
        self.playing_flags.remove(&monitor_index);
        if let Some(tx) = &self.tx {
            let _ = tx.send(EngineMsg::StopMonitor { monitor_index });
        }
    }

    pub fn stop_all(&mut self) {
        self.playing_flags.clear();
        if let Some(tx) = &self.tx {
            let _ = tx.send(EngineMsg::StopAll);
        }
    }
}

impl Drop for ShaderEngine {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(EngineMsg::Shutdown);
        }
    }
}

struct MonitorSurface {
    hwnd: isize,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    uniform_buf: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    scene_id: u32,
    overlay_id: u32,
    has_image: u32,
    img_aspect: f32,
    paused: bool,
    needs_static_draw: bool,
}

struct WgpuState {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
    dummy_view: wgpu::TextureView,
    surface_format: wgpu::TextureFormat,
    monitors: HashMap<usize, MonitorSurface>,
    fps_cap: u32,
    speed: f32,
}

fn create_surface_for_hwnd(
    instance: &wgpu::Instance,
    hwnd: isize,
) -> Option<wgpu::Surface<'static>> {
    let nz = NonZeroIsize::new(hwnd)?;
    let raw_window_handle = RawWindowHandle::Win32(Win32WindowHandle::new(nz));
    let raw_display_handle = RawDisplayHandle::Windows(WindowsDisplayHandle::new());

    unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle,
                raw_window_handle,
            })
            .ok()
    }
}

/// Initializes wgpu lazily using the FIRST real monitor surface as `compatible_surface`,
/// guaranteeing the chosen GPU adapter/queue family supports presenting to our Win32 HWNDs!
fn init_wgpu_for_hwnd(first_hwnd: isize) -> Option<(WgpuState, wgpu::Surface<'static>)> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .ok()?;

    // Prefer native DX12 on Windows, falling back to Vulkan / GL if needed
    let backend_order = [
        wgpu::Backends::DX12,
        wgpu::Backends::VULKAN,
        wgpu::Backends::GL,
    ];

    let mut chosen = None;
    for force_fallback in [false, true] {
        for backend in backend_order {
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: backend,
                ..Default::default()
            });
            let Some(surface) = create_surface_for_hwnd(&instance, first_hwnd) else {
                continue;
            };
            let adapter = rt.block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: force_fallback,
            }));
            if let Some(adapter) = adapter {
                let caps = surface.get_capabilities(&adapter);
                if !caps.formats.is_empty() {
                    chosen = Some((instance, surface, adapter, caps));
                    break;
                }
            }
        }
        if chosen.is_some() {
            break;
        }
    }

    let (instance, first_surface, adapter, caps) = chosen?;

    let (device, queue) = rt
        .block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("CalmWall GPU"),
                required_features: wgpu::Features::empty(),
                required_limits: adapter.limits(),
                memory_hints: wgpu::MemoryHints::MemoryUsage,
            },
            None,
        ))
        .ok()?;

    let surface_format = caps
        .formats
        .iter()
        .copied()
        .find(|f| *f == wgpu::TextureFormat::Bgra8Unorm)
        .unwrap_or(caps.formats[0]);

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("CalmWall Shaders"),
        source: wgpu::ShaderSource::Wgsl(include_str!("shaders.wgsl").into()),
    });

    let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("CalmWall BindGroupLayout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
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
                    view_dimension: wgpu::TextureViewDimension::D2,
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

    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("CalmWall PipelineLayout"),
        bind_group_layouts: &[&bind_group_layout],
        push_constant_ranges: &[],
    });

    let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("CalmWall Pipeline"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: "vs_main",
            buffers: &[],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: "fs_main",
            targets: &[Some(wgpu::ColorTargetState {
                format: surface_format,
                blend: Some(wgpu::BlendState::REPLACE),
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    });

    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        ..Default::default()
    });

    let dummy_tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("Dummy 1x1"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &dummy_tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &[0, 0, 0, 255],
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    let dummy_view = dummy_tex.create_view(&wgpu::TextureViewDescriptor::default());

    let state = WgpuState {
        instance,
        adapter,
        device,
        queue,
        bind_group_layout,
        pipeline,
        sampler,
        dummy_view,
        surface_format,
        monitors: HashMap::new(),
        fps_cap: 30,
        speed: 1.0,
    };

    Some((state, first_surface))
}

fn load_image_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    path: &PathBuf,
) -> Option<(wgpu::TextureView, f32)> {
    let img = image::open(path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return None;
    }

    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("LiveImage"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });

    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &img,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: Some(h),
        },
        size,
    );

    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    Some((view, (w as f32) / (h as f32)))
}

fn create_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    uniform_buf: &wgpu::Buffer,
    tex_view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("CalmWall BindGroup"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform_buf.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(tex_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn configure_monitor(
    state: &mut WgpuState,
    precreated_surface: Option<wgpu::Surface<'static>>,
    monitor_index: usize,
    hwnd: isize,
    width: u32,
    height: u32,
    target: ShaderTarget,
) {
    let (scene_id, overlay_id, has_image, img_aspect, custom_view) = match target {
        ShaderTarget::Scene { scene_id } => (scene_id, 0, 0, 1.777, None),
        ShaderTarget::LiveImage {
            image_path,
            overlay_id,
        } => {
            if let Some((view, aspect)) = load_image_texture(&state.device, &state.queue, &image_path)
            {
                (0, overlay_id, 1, aspect, Some(view))
            } else {
                (0, 0, 0, 1.777, None)
            }
        }
    };

    if let Some(existing) = state.monitors.get_mut(&monitor_index) {
        if existing.hwnd == hwnd {
            let tex_ref = custom_view.as_ref().unwrap_or(&state.dummy_view);
            existing.bind_group = create_bind_group(
                &state.device,
                &state.bind_group_layout,
                &state.sampler,
                &existing.uniform_buf,
                tex_ref,
            );
            existing.scene_id = scene_id;
            existing.overlay_id = overlay_id;
            existing.has_image = has_image;
            existing.img_aspect = img_aspect;
            existing.paused = false;
            existing.needs_static_draw = true;
            return;
        }
    }

    let Some(surface) = precreated_surface.or_else(|| create_surface_for_hwnd(&state.instance, hwnd))
    else {
        return;
    };

    let caps = surface.get_capabilities(&state.adapter);
    if caps.formats.is_empty() {
        return;
    }

    let format = if caps.formats.contains(&state.surface_format) {
        state.surface_format
    } else {
        // Skip incompatible surface instead of panicking
        return;
    };

    let max_dim = state.device.limits().max_texture_dimension_2d.max(2048);
    let config = wgpu::SurfaceConfiguration {
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        format,
        width: width.clamp(1, max_dim),
        height: height.clamp(1, max_dim),
        present_mode: wgpu::PresentMode::Fifo,
        alpha_mode: caps
            .alpha_modes
            .first()
            .copied()
            .unwrap_or(wgpu::CompositeAlphaMode::Opaque),
        view_formats: vec![],
        desired_maximum_frame_latency: 2,
    };
    surface.configure(&state.device, &config);

    let uniform_buf = state.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Uniforms"),
        size: std::mem::size_of::<Uniforms>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let tex_ref = custom_view.as_ref().unwrap_or(&state.dummy_view);
    let bind_group = create_bind_group(
        &state.device,
        &state.bind_group_layout,
        &state.sampler,
        &uniform_buf,
        tex_ref,
    );

    state.monitors.insert(
        monitor_index,
        MonitorSurface {
            hwnd,
            surface,
            config,
            uniform_buf,
            bind_group,
            scene_id,
            overlay_id,
            has_image,
            img_aspect,
            paused: false,
            needs_static_draw: true,
        },
    );
}

fn run_render_loop(rx: mpsc::Receiver<EngineMsg>) {
    let start = Instant::now();
    let mut state_opt: Option<WgpuState> = None;
    let mut pending_fps: u32 = 30;
    let mut pending_speed: f32 = 1.0;

    loop {
        while let Ok(msg) = rx.try_recv() {
            match msg {
                EngineMsg::SetMonitor {
                    monitor_index,
                    hwnd,
                    width,
                    height,
                    target,
                } => {
                    let mut precreated = None;
                    if state_opt.is_none() {
                        if let Some((mut st, surf)) = init_wgpu_for_hwnd(hwnd) {
                            st.fps_cap = pending_fps;
                            st.speed = pending_speed;
                            state_opt = Some(st);
                            precreated = Some(surf);
                        }
                    }
                    if let Some(state) = state_opt.as_mut() {
                        configure_monitor(
                            state,
                            precreated,
                            monitor_index,
                            hwnd,
                            width,
                            height,
                            target,
                        );
                    }
                }
                EngineMsg::SetPaused {
                    monitor_index,
                    paused,
                } => {
                    if let Some(state) = state_opt.as_mut() {
                        if let Some(m) = state.monitors.get_mut(&monitor_index) {
                            m.paused = paused;
                        }
                    }
                }
                EngineMsg::SetParams { fps_cap, speed } => {
                    pending_fps = fps_cap;
                    pending_speed = speed.clamp(0.25, 2.0);
                    if let Some(state) = state_opt.as_mut() {
                        state.fps_cap = pending_fps;
                        state.speed = pending_speed;
                    }
                }
                EngineMsg::StopMonitor { monitor_index } => {
                    let mut should_drop = false;
                    if let Some(state) = state_opt.as_mut() {
                        state.monitors.remove(&monitor_index);
                        should_drop = state.monitors.is_empty();
                    }
                    if should_drop {
                        // Release DX12/wgpu RAM immediately when no monitor uses GPU scenes
                        state_opt = None;
                    }
                }
                EngineMsg::StopAll => {
                    state_opt = None;
                }
                EngineMsg::Shutdown => {
                    if let Some(state) = state_opt.as_mut() {
                        state.monitors.clear();
                    }
                    return;
                }
            }
        }

        let Some(state) = state_opt.as_mut() else {
            thread::sleep(Duration::from_millis(120));
            continue;
        };

        let any_active = state.monitors.values().any(|m| {
            !m.paused && (!(m.has_image == 1 && m.overlay_id == 0) || m.needs_static_draw)
        });
        if !any_active {
            thread::sleep(Duration::from_millis(120));
            continue;
        }

        let frame_start = Instant::now();
        let elapsed = start.elapsed().as_secs_f32();

        for mon in state.monitors.values_mut() {
            if mon.paused {
                continue;
            }
            let is_static_only = mon.has_image == 1 && mon.overlay_id == 0;
            if is_static_only && !mon.needs_static_draw {
                continue;
            }

            let uniforms = Uniforms {
                time: elapsed,
                width: mon.config.width as f32,
                height: mon.config.height as f32,
                scene_id: mon.scene_id,
                overlay_id: mon.overlay_id,
                has_image: mon.has_image,
                img_aspect: mon.img_aspect,
                speed: state.speed,
            };
            state
                .queue
                .write_buffer(&mon.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

            let frame = match mon.surface.get_current_texture() {
                Ok(f) => f,
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    mon.surface.configure(&state.device, &mon.config);
                    continue;
                }
                Err(_) => continue,
            };

            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = state
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("CalmWall Frame"),
                });

            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("CalmWall Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rpass.set_pipeline(&state.pipeline);
                rpass.set_bind_group(0, &mon.bind_group, &[]);
                rpass.draw(0..3, 0..1);
            }

            state.queue.submit(Some(encoder.finish()));
            frame.present();
            mon.needs_static_draw = false;
        }

        let target_fps = if state.fps_cap == 0 { 60 } else { state.fps_cap };
        let frame_budget = Duration::from_secs_f64(1.0 / (target_fps as f64));
        let spent = frame_start.elapsed();
        if spent < frame_budget {
            thread::sleep(frame_budget - spent);
        }
    }
}
