#![cfg(not(target_os = "android"))]

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use glam::{EulerRot, Mat4, Quat, Vec2, Vec3};
use wgpu::util::DeviceExt;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{DeviceEvent, ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

use crate::game::{DrawPush, GameWorld, InputState, MagicElement, Pose};
use crate::mesh_gen::{MeshRange, StaticGeometry, Vertex};

const MAX_DRAWS: usize = 512;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DesktopCameraUbo {
    view_proj: [[f32; 4]; 4],
    eye_pos: [f32; 4],
    sun_dir: [f32; 4],
}

pub fn run_desktop() {
    let _ = env_logger::try_init();
    let event_loop = EventLoop::new().expect("Failed to create winit EventLoop");
    let mut app = DesktopApp::new();
    let _ = event_loop.run_app(&mut app);
}

struct GpuState {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    depth_view: wgpu::TextureView,
    pipeline: wgpu::RenderPipeline,
    vertex_buf: wgpu::Buffer,
    index_buf: wgpu::Buffer,
    mesh_ranges: [MeshRange; 5],
    cam_buf: wgpu::Buffer,
    cam_bg: wgpu::BindGroup,
    draw_buf: wgpu::Buffer,
    draw_bg: wgpu::BindGroup,
    draw_stride: u32,
}

impl GpuState {
    fn new(window: Arc<Window>) -> Self {
        let size = window.inner_size();
        let instance = wgpu::Instance::default();
        let surface = instance
            .create_surface(window.clone())
            .expect("Failed to create wgpu surface");
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .expect("No GPU adapter found");

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("PaperWandDesktop"),
            ..Default::default()
        }))
        .expect("Failed to create wgpu device");

        let caps = surface.get_capabilities(&adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| f.is_srgb())
            .unwrap_or(caps.formats[0]);

        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let depth_view = create_depth_view(&device, config.width, config.height);

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("paper_toon_desktop"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../shaders/paper_toon_desktop.wgsl").into()),
        });

        let cam_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("cam_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let align = device.limits().min_uniform_buffer_offset_alignment.max(256);
        let draw_size = std::mem::size_of::<DrawPush>() as u32;
        let draw_stride = ((draw_size + align - 1) / align) * align;

        let draw_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("draw_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(draw_size as u64),
                },
                count: None,
            }],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("desktop_layout"),
            bind_group_layouts: &[Some(&cam_bgl), Some(&draw_bgl)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("paper_toon_pipe"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 12,
                            shader_location: 1,
                        },
                    ],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let geom = StaticGeometry::build();
        let vertex_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("verts"),
            contents: bytemuck::cast_slice(&geom.vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("inds"),
            contents: bytemuck::cast_slice(&geom.indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let cam_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cam_ubo"),
            size: std::mem::size_of::<DesktopCameraUbo>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let cam_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("cam_bg"),
            layout: &cam_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: cam_buf.as_entire_binding(),
            }],
        });

        let draw_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("draw_ubo"),
            size: (draw_stride as u64) * (MAX_DRAWS as u64),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let draw_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("draw_bg"),
            layout: &draw_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &draw_buf,
                    offset: 0,
                    size: wgpu::BufferSize::new(draw_size as u64),
                }),
            }],
        });

        Self {
            window,
            surface,
            device,
            queue,
            config,
            depth_view,
            pipeline,
            vertex_buf,
            index_buf,
            mesh_ranges: geom.ranges,
            cam_buf,
            cam_bg,
            draw_buf,
            draw_bg,
            draw_stride,
        }
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = create_depth_view(&self.device, width, height);
        }
    }
}

fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Depth32Float,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    });
    tex.create_view(&wgpu::TextureViewDescriptor::default())
}

struct DesktopApp {
    gpu: Option<GpuState>,
    world: GameWorld,
    yaw: f32,
    pitch: f32,
    keys: HashSet<KeyCode>,
    lmb_down: bool,
    rmb_down: bool,
    pending_next: bool,
    pending_prev: bool,
    pending_reset: bool,
    last_time: Instant,
    title_timer: f32,
    staging_buf: Vec<u8>,
}

impl DesktopApp {
    fn new() -> Self {
        Self {
            gpu: None,
            world: GameWorld::new(),
            yaw: 0.0,
            pitch: -0.05,
            keys: HashSet::new(),
            lmb_down: false,
            rmb_down: false,
            pending_next: false,
            pending_prev: false,
            pending_reset: false,
            last_time: Instant::now(),
            title_timer: 0.0,
            staging_buf: Vec::new(),
        }
    }
}

impl ApplicationHandler for DesktopApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            let attrs = Window::default_attributes()
                .with_title("Paper Wand VR — Desktop Preview")
                .with_inner_size(LogicalSize::new(1280, 720));
            let window = Arc::new(event_loop.create_window(attrs).expect("create window"));
            self.gpu = Some(GpuState::new(window));
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: winit::event::DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta } = event {
            if self.rmb_down {
                self.yaw -= delta.0 as f32 * 0.0035;
                self.pitch = (self.pitch - delta.1 as f32 * 0.0035).clamp(-1.1, 1.1);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(sz) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(sz.width, sz.height);
                }
            }
            WindowEvent::MouseInput { state, button, .. } => {
                let down = state == ElementState::Pressed;
                match button {
                    MouseButton::Left => self.lmb_down = down,
                    MouseButton::Right => self.rmb_down = down,
                    _ => {}
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let y = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(p) => p.y as f32,
                };
                if y > 0.0 {
                    self.pending_next = true;
                } else if y < 0.0 {
                    self.pending_prev = true;
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(code) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        self.keys.insert(code);
                        match code {
                            KeyCode::Digit1 => self.world.stats.active_element = MagicElement::Wind,
                            KeyCode::Digit2 => self.world.stats.active_element = MagicElement::Fire,
                            KeyCode::Digit3 => self.world.stats.active_element = MagicElement::Water,
                            KeyCode::Digit4 => self.world.stats.active_element = MagicElement::Dark,
                            KeyCode::Digit5 => self.world.stats.active_element = MagicElement::Health,
                            KeyCode::KeyR => self.pending_reset = true,
                            _ => {}
                        }
                    } else {
                        self.keys.remove(&code);
                    }
                }
            }
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                let dt = (now - self.last_time).as_secs_f32().clamp(0.001, 0.05);
                self.last_time = now;

                if self.keys.contains(&KeyCode::KeyQ) || self.keys.contains(&KeyCode::ArrowLeft) {
                    self.yaw += 1.8 * dt;
                }
                if self.keys.contains(&KeyCode::KeyE) || self.keys.contains(&KeyCode::ArrowRight) {
                    self.yaw -= 1.8 * dt;
                }

                let cam_rot = Quat::from_euler(EulerRot::YXZ, self.yaw, self.pitch, 0.0);
                let eye_pos = Vec3::new(0.0, 1.65, 2.5) + self.world.player_offset;
                let fwd = (cam_rot * Vec3::NEG_Z).with_y(0.0).normalize_or(Vec3::NEG_Z);
                let right = (cam_rot * Vec3::X).with_y(0.0).normalize_or(Vec3::X);

                let mut stick = Vec2::ZERO;
                if self.keys.contains(&KeyCode::KeyW) || self.keys.contains(&KeyCode::ArrowUp) {
                    stick.y += 1.0;
                }
                if self.keys.contains(&KeyCode::KeyS) || self.keys.contains(&KeyCode::ArrowDown) {
                    stick.y -= 1.0;
                }
                if self.keys.contains(&KeyCode::KeyD) {
                    stick.x += 1.0;
                }
                if self.keys.contains(&KeyCode::KeyA) {
                    stick.x -= 1.0;
                }

                let input = InputState {
                    right_wand_pose: Pose {
                        pos: eye_pos + cam_rot * Vec3::new(0.30, -0.22, -0.40),
                        rot: cam_rot * Quat::from_euler(EulerRot::XYZ, 0.02, 0.05, 0.0),
                    },
                    right_wand_tracked: true,
                    left_grimoire_pose: Pose {
                        pos: eye_pos + cam_rot * Vec3::new(-0.34, -0.28, -0.46),
                        rot: cam_rot * Quat::from_euler(EulerRot::XYZ, 0.35, -0.25, 0.0),
                    },
                    left_grimoire_tracked: true,
                    head_forward_xz: fwd,
                    head_right_xz: right,
                    move_stick: stick,
                    cast_pressed: self.lmb_down || self.keys.contains(&KeyCode::Space),
                    empower_held: self.keys.contains(&KeyCode::ShiftLeft)
                        || self.keys.contains(&KeyCode::ShiftRight),
                    next_element: std::mem::take(&mut self.pending_next),
                    prev_element: std::mem::take(&mut self.pending_prev),
                    quick_heal: false,
                    reset_wave: std::mem::take(&mut self.pending_reset),
                };

                self.world.update(dt, &input);

                let Some(gpu) = &mut self.gpu else { return };

                self.title_timer += dt;
                if self.title_timer >= 0.15 {
                    self.title_timer = 0.0;
                    let s = &self.world.stats;
                    gpu.window.set_title(&format!(
                        "Paper Wand VR [Desktop] | Magic: {} | HP {:.0}/{:.0} | MP {:.0}/{:.0} | Lv.{} Wave {} Score {}",
                        s.active_element.name(),
                        s.hp,
                        s.max_hp,
                        s.mp,
                        s.max_mp,
                        s.level,
                        s.wave,
                        s.score
                    ));
                }

                let aspect = gpu.config.width as f32 / gpu.config.height.max(1) as f32;
                let proj = Mat4::perspective_rh(65.0_f32.to_radians(), aspect, 0.05, 160.0);
                let view = Mat4::from_rotation_translation(cam_rot, eye_pos).inverse();
                let cam_ubo = DesktopCameraUbo {
                    view_proj: (proj * view).to_cols_array_2d(),
                    eye_pos: [eye_pos.x, eye_pos.y, eye_pos.z, 1.0],
                    sun_dir: GameWorld::SUN_DIR.normalize().to_array(),
                };
                gpu.queue.write_buffer(&gpu.cam_buf, 0, bytemuck::bytes_of(&cam_ubo));

                let draw_count = self.world.draw_list.len().min(MAX_DRAWS);
                let stride = gpu.draw_stride as usize;
                let total_bytes = draw_count * stride;
                if self.staging_buf.len() < total_bytes {
                    self.staging_buf.resize(total_bytes, 0);
                }
                for (i, item) in self.world.draw_list.iter().take(draw_count).enumerate() {
                    let b = bytemuck::bytes_of(&item.push);
                    self.staging_buf[i * stride..i * stride + b.len()].copy_from_slice(b);
                }
                if total_bytes > 0 {
                    gpu.queue
                        .write_buffer(&gpu.draw_buf, 0, &self.staging_buf[..total_bytes]);
                }

                let frame = match gpu.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(f)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                    _ => return,
                };
                let view = frame
                    .texture
                    .create_view(&wgpu::TextureViewDescriptor::default());
                let mut encoder = gpu
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
                {
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("main_pass"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &view,
                            resolve_target: None,
                            depth_slice: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: GameWorld::SKY_CLEAR[0] as f64,
                                    g: GameWorld::SKY_CLEAR[1] as f64,
                                    b: GameWorld::SKY_CLEAR[2] as f64,
                                    a: 1.0,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                            view: &gpu.depth_view,
                            depth_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Clear(1.0),
                                store: wgpu::StoreOp::Discard,
                            }),
                            stencil_ops: None,
                        }),
                        ..Default::default()
                    });
                    pass.set_pipeline(&gpu.pipeline);
                    pass.set_bind_group(0, &gpu.cam_bg, &[]);
                    pass.set_vertex_buffer(0, gpu.vertex_buf.slice(..));
                    pass.set_index_buffer(gpu.index_buf.slice(..), wgpu::IndexFormat::Uint32);
                    for (i, item) in self.world.draw_list.iter().take(draw_count).enumerate() {
                        let range = gpu.mesh_ranges[item.mesh as usize];
                        let offset = (i as u32) * gpu.draw_stride;
                        pass.set_bind_group(1, &gpu.draw_bg, &[offset]);
                        pass.draw_indexed(
                            range.index_offset..range.index_offset + range.index_count,
                            0,
                            0..1,
                        );
                    }
                }
                gpu.queue.submit(Some(encoder.finish()));
                frame.present();
                gpu.window.request_redraw();
            }
            _ => {}
        }
    }
}
