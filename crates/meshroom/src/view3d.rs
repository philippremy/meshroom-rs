//! The 3D viewer: points and cameras drawn by our own wgpu pipelines into a
//! texture that egui shows, redrawn only when something changed.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use eframe::egui::{self, Color32, RichText};
use eframe::egui_wgpu::{RenderState, wgpu};
use nalgebra::{Matrix4, Perspective3, Point3, Vector3, Vector4};

use crate::{
    icons,
    scene::{self, Camera, Scene, Vertex},
    theme::{self, Tip},
};

const STRIDE: u64 = 16;
const UNIFORM_SIZE: u64 = 80;
const COLOR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Upstream's background, `SceneRenderer`'s clear colour. The target stores
/// values as they are, as upstream's does.
const BACKGROUND: wgpu::Color = wgpu::Color {
    r: 0.15,
    g: 0.15,
    b: 0.15,
    a: 1.0,
};
const CAMERA: [u8; 4] = [200, 200, 200, 255];
const PICKED: [u8; 4] = [0x03, 0xa9, 0xf4, 255];

fn bytes(vertices: &[Vertex]) -> Vec<u8> {
    let mut out = Vec::with_capacity(vertices.len() * STRIDE as usize);
    for v in vertices {
        for p in v.position {
            out.extend_from_slice(&p.to_le_bytes());
        }
        out.extend_from_slice(&v.color);
    }
    out
}

struct Target {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: [u32; 2],
    id: egui::TextureId,
}

/// A scene on the GPU.
struct Shown {
    file: PathBuf,
    points: (wgpu::Buffer, u32),
    cameras: Vec<Camera>,
    camera_lines: (wgpu::Buffer, u32),
    /// The view whose camera is drawn picked.
    picked: Option<i64>,
    grid: (wgpu::Buffer, u32),
    center: Point3<f32>,
    radius: f32,
}

type Pending = Arc<Mutex<Option<Result<Scene, String>>>>;

pub struct View3d {
    rs: RenderState,
    points: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    target: Option<Target>,
    shown: Option<Shown>,
    loading: Option<(PathBuf, Pending)>,
    message: Option<String>,

    /// Where the camera looks, from where.
    focus: Point3<f32>,
    yaw: f32,
    pitch: f32,
    distance: f32,
    /// Upstream's "Point Size": a point's radius, in points; none at 0.
    point_size: f32,
    /// Upstream's "Camera Scale".
    camera_scale: f32,
    /// Pixels per point when last drawn.
    ppp: f32,
    show_cameras: bool,
    show_grid: bool,
    dirty: bool,
}

fn buffer(rs: &RenderState, vertices: &[Vertex]) -> (wgpu::Buffer, u32) {
    let data = bytes(vertices);
    let buffer = rs.device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("meshroom 3d vertices"),
        size: data.len().max(STRIDE as usize) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    rs.queue.write_buffer(&buffer, 0, &data);
    (buffer, vertices.len() as u32)
}

impl View3d {
    pub fn new(rs: RenderState) -> Self {
        let device = &rs.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: UNIFORM_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
        let pipeline = |entry: &str, step_mode, topology| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    buffers: &[Some(wgpu::VertexBufferLayout {
                        array_stride: STRIDE,
                        step_mode,
                        attributes: &attributes,
                    })],
                },
                primitive: wgpu::PrimitiveState {
                    topology,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(COLOR.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let points = pipeline(
            "point_vs",
            wgpu::VertexStepMode::Instance,
            wgpu::PrimitiveTopology::TriangleStrip,
        );
        let lines = pipeline(
            "line_vs",
            wgpu::VertexStepMode::Vertex,
            wgpu::PrimitiveTopology::LineList,
        );
        Self {
            points,
            lines,
            uniform,
            bind,
            target: None,
            shown: None,
            loading: None,
            message: None,
            focus: Point3::origin(),
            yaw: 0.0,
            pitch: 0.25,
            distance: 3.0,
            point_size: 1.0,
            camera_scale: 1.0,
            ppp: 1.0,
            show_cameras: true,
            show_grid: true,
            dirty: true,
            rs,
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn set_point_size(&mut self, size: f32) {
        self.point_size = size;
        self.dirty = true;
    }

    /// The file shown or being read.
    pub fn file(&self) -> Option<&Path> {
        let loading = self.loading.as_ref().map(|(file, _)| file.as_path());
        loading.or(self.shown.as_ref().map(|s| s.file.as_path()))
    }

    /// The views that have a camera in the scene shown.
    pub fn reconstructed(&self) -> Vec<i64> {
        let cameras = self.shown.iter().flat_map(|s| &s.cameras);
        cameras.map(|c| c.view_id).collect()
    }

    /// Reads a file on a thread of its own; the scene shown stays until then.
    pub fn load(&mut self, file: &Path, ctx: &egui::Context) {
        let pending: Pending = Arc::default();
        let (into, ctx, path) = (pending.clone(), ctx.clone(), file.to_owned());
        std::thread::spawn(move || {
            let result = scene::load(&path);
            *into.lock().expect("scene") = Some(result);
            ctx.request_repaint();
        });
        self.loading = Some((file.to_owned(), pending));
        self.message = None;
    }

    pub fn clear(&mut self, message: Option<String>) {
        self.shown = None;
        self.loading = None;
        self.message = message;
        self.dirty = true;
    }

    fn receive(&mut self) {
        let Some((file, pending)) = &self.loading else {
            return;
        };
        let Some(result) = pending.lock().expect("scene").take() else {
            return;
        };
        let file = file.clone();
        self.loading = None;
        match result {
            Ok(scene) => self.show(file, scene),
            Err(error) => {
                self.message = Some(format!("{}: {error}", file.display()));
            }
        }
    }

    fn show(&mut self, file: PathBuf, scene: Scene) {
        let same = self.shown.as_ref().is_some_and(|s| s.file == file);
        let picked = self.shown.as_ref().and_then(|s| s.picked);
        let (center, radius) = (Point3::from(scene.center), scene.radius);
        let mut grid = Vec::new();
        let step = radius / 5.0;
        let color = [80, 82, 86, 255];
        for i in -10..=10 {
            let (a, b) = (i as f32 * step, 10.0 * step);
            for [x, z] in [[a, -b], [a, b], [-b, a], [b, a]] {
                let position = [center.x + x, center.y - radius * 0.6, center.z + z];
                grid.push(Vertex { position, color });
            }
        }
        self.shown = Some(Shown {
            file,
            points: buffer(&self.rs, &scene.points),
            camera_lines: buffer(
                &self.rs,
                &camera_lines(&scene.cameras, picked, self.camera_scale),
            ),
            cameras: scene.cameras,
            picked,
            grid: buffer(&self.rs, &grid),
            center,
            radius,
        });
        // A file read again keeps the view.
        if !same {
            self.reset();
        }
        self.dirty = true;
    }

    fn reset(&mut self) {
        if let Some(shown) = &self.shown {
            self.focus = shown.center;
            (self.yaw, self.pitch, self.distance) = (0.0, 0.25, shown.radius * 2.6);
        }
        self.dirty = true;
    }

    /// Marks the camera of a view.
    pub fn pick(&mut self, view: Option<i64>) {
        let Some(shown) = &mut self.shown else {
            return;
        };
        if shown.picked != view {
            shown.picked = view;
            shown.camera_lines = buffer(
                &self.rs,
                &camera_lines(&shown.cameras, view, self.camera_scale),
            );
            self.dirty = true;
        }
    }

    fn view_proj(&self, aspect: f32) -> Matrix4<f32> {
        let radius = self.shown.as_ref().map_or(1.0, |s| s.radius);
        let offset = Vector3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        ) * self.distance;
        let view = Matrix4::look_at_rh(&(self.focus + offset), &self.focus, &Vector3::y());
        let near = (self.distance * 0.01).min(radius * 0.02);
        let projection = Perspective3::new(aspect, 0.8, near, self.distance + radius * 40.0);
        // nalgebra maps depth to -1..1, wgpu wants 0..1.
        #[rustfmt::skip]
        let depth = Matrix4::new(
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 0.5, 0.5,
            0.0, 0.0, 0.0, 1.0,
        );
        depth * projection.to_homogeneous() * view
    }

    fn resize(&mut self, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let texture = |format, usage| {
            self.rs
                .device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("meshroom 3d"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let color = texture(COLOR, usage);
        let depth = texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let mut renderer = self.rs.renderer.write();
        if let Some(old) = self.target.take() {
            renderer.free_texture(&old.id);
        }
        let id =
            renderer.register_native_texture(&self.rs.device, &color, wgpu::FilterMode::Linear);
        drop(renderer);
        self.target = Some(Target {
            color,
            depth,
            size,
            id,
        });
        self.dirty = true;
    }

    fn render(&mut self) {
        let Some(target) = &self.target else {
            return;
        };
        let [w, h] = target.size;
        let matrix = self.view_proj(w as f32 / h as f32);
        let mut uniform = Vec::with_capacity(UNIFORM_SIZE as usize);
        for v in matrix.as_slice() {
            uniform.extend_from_slice(&v.to_le_bytes());
        }
        // As upstream: the radius in points, over a viewport 2 wide.
        let radius = 2.0 * self.point_size * self.ppp;
        for v in [radius / w as f32, radius / h as f32, 0.0, 0.0] {
            uniform.extend_from_slice(&v.to_le_bytes());
        }
        self.rs.queue.write_buffer(&self.uniform, 0, &uniform);

        let mut encoder = self.rs.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(BACKGROUND),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &target.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if let Some(shown) = &self.shown {
                pass.set_bind_group(0, &self.bind, &[]);
                pass.set_pipeline(&self.lines);
                let lines = [
                    (self.show_grid, &shown.grid),
                    (self.show_cameras, &shown.camera_lines),
                ];
                for (on, (buffer, count)) in lines {
                    if on && *count > 0 {
                        pass.set_vertex_buffer(0, buffer.slice(..));
                        pass.draw(0..*count, 0..1);
                    }
                }
                if shown.points.1 > 0 && self.point_size > 0.0 {
                    pass.set_pipeline(&self.points);
                    pass.set_vertex_buffer(0, shown.points.0.slice(..));
                    pass.draw(0..4, 0..shown.points.1);
                }
            }
        }
        self.rs.queue.submit([encoder.finish()]);
        self.dirty = false;
        #[cfg(feature = "screenshot")]
        crate::capture::SCENES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// The view of the camera nearest to a point of the screen, if one is near.
    fn camera_at(&self, rect: egui::Rect, at: egui::Pos2) -> Option<i64> {
        let shown = self.shown.as_ref().filter(|_| self.show_cameras)?;
        let matrix = self.view_proj(rect.width() / rect.height());
        let screen = |p: [f32; 3]| {
            let clip = matrix * Vector4::new(p[0], p[1], p[2], 1.0);
            (clip.w > 0.0).then(|| {
                let (x, y) = (clip.x / clip.w, clip.y / clip.w);
                egui::pos2(
                    rect.left() + (x + 1.0) / 2.0 * rect.width(),
                    rect.top() + (1.0 - y) / 2.0 * rect.height(),
                )
            })
        };
        shown
            .cameras
            .iter()
            .map(|camera| camera.scaled(self.camera_scale))
            .filter_map(|camera| {
                let middle = camera.corners.iter().fold([0.0; 3], |sum, c| {
                    [
                        sum[0] + c[0] / 4.0,
                        sum[1] + c[1] / 4.0,
                        sum[2] + c[2] / 4.0,
                    ]
                });
                let near = [camera.apex, middle]
                    .into_iter()
                    .filter_map(&screen)
                    .map(|p| p.distance(at))
                    .fold(f32::INFINITY, f32::min);
                (near < 14.0).then_some((near, camera.view_id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, view)| view)
    }

    /// Draws the viewer; returns the view whose camera was clicked.
    pub fn ui(&mut self, ui: &mut egui::Ui) -> Option<i64> {
        self.receive();
        let (rect, response) =
            ui.allocate_exact_size(ui.available_size(), egui::Sense::click_and_drag());
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return None;
        }
        let delta = response.drag_delta();
        if response.dragged_by(egui::PointerButton::Primary) && delta != egui::Vec2::ZERO {
            self.yaw -= delta.x * 0.01;
            self.pitch = (self.pitch + delta.y * 0.01).clamp(-1.5, 1.5);
            self.dirty = true;
        } else if delta != egui::Vec2::ZERO {
            let right = Vector3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
            let upward = Vector3::new(
                -self.yaw.sin() * self.pitch.sin(),
                self.pitch.cos(),
                -self.yaw.cos() * self.pitch.sin(),
            );
            let scale = self.distance / rect.height();
            self.focus += right * (-delta.x * scale) + upward * (delta.y * scale);
            self.dirty = true;
        }
        if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta().y, i.zoom_delta()));
            if scroll != 0.0 || pinch != 1.0 {
                self.distance *= (-scroll * 0.002).exp() / pinch;
                self.dirty = true;
            }
        }
        if response.double_clicked() {
            self.reset();
        }
        let clicked = response
            .clicked()
            .then(|| response.interact_pointer_pos())
            .flatten()
            .and_then(|at| self.camera_at(rect, at));

        let ppp = ui.ctx().pixels_per_point();
        if ppp != self.ppp {
            self.ppp = ppp;
            self.dirty = true;
        }
        self.resize([
            (rect.width() * ppp).round() as u32,
            (rect.height() * ppp).round() as u32,
        ]);
        if self.dirty {
            self.render();
        }
        if let Some(target) = &self.target {
            let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(target.id, rect, uv, Color32::WHITE);
        }

        let note = if self.loading.is_some() {
            Some(("Reading…".to_owned(), theme::weak()))
        } else if let Some(message) = &self.message {
            Some((message.clone(), theme::WARNING))
        } else if self.shown.is_none() {
            let hint = "Double-click a computed node with a 3D output";
            Some((hint.to_owned(), theme::weak()))
        } else {
            None
        };
        if let Some((text, color)) = note {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::proportional(13.0),
                color,
            );
        }
        if self.shown.is_some() {
            self.toolbar(ui, rect);
        }
        clicked
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        theme::toolbar(ui, rect, true, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::CENTER_FOCUS_STRONG, "Fit"))
                    .tip("Reset the view (double-click)")
                    .clicked()
                {
                    self.reset();
                }
                let mut changed = false;
                changed |= theme::check(
                    ui,
                    &mut self.show_cameras,
                    &icons::with(icons::VIDEOCAM, "Cameras"),
                )
                .changed();
                let grid = if self.show_grid {
                    icons::GRID_ON
                } else {
                    icons::GRID_OFF
                };
                changed |=
                    theme::check(ui, &mut self.show_grid, &icons::with(grid, "Grid")).changed();
                // Upstream's sliders of an SfMData's settings.
                ui.spacing_mut().slider_width = 70.0;
                ui.label(icons::CENTER_FOCUS_STRONG).tip("Point Size");
                let size = egui::Slider::new(&mut self.point_size, 0.0..=10.0).step_by(0.01);
                changed |= ui.add(size).tip("Point Size").changed();
                ui.label(icons::VIDEOCAM).tip("Camera Scale");
                let scale = egui::Slider::new(&mut self.camera_scale, 0.0..=2.0).step_by(0.01);
                let scaled = ui.add(scale).tip("Camera Scale").changed();
                if scaled && let Some(shown) = &mut self.shown {
                    let lines = camera_lines(&shown.cameras, shown.picked, self.camera_scale);
                    shown.camera_lines = buffer(&self.rs, &lines);
                }
                changed |= scaled;
                if let Some(shown) = &self.shown {
                    let counts =
                        format!("{} points, {} cameras", shown.points.1, shown.cameras.len());
                    ui.label(RichText::new(counts).color(theme::weak()));
                }
                self.dirty |= changed;
            });
            if let Some(shown) = &self.shown {
                let name = shown.file.file_name().unwrap_or_default().to_string_lossy();
                ui.label(RichText::new(name).small().color(theme::weak()))
                    .tip(shown.file.display().to_string());
            }
        });
    }
}

fn camera_lines(cameras: &[Camera], picked: Option<i64>, scale: f32) -> Vec<Vertex> {
    let mut lines = Vec::with_capacity(cameras.len() * 16);
    // The picked camera last, so that it is drawn over the others.
    let (others, chosen): (Vec<_>, Vec<_>) =
        cameras.iter().partition(|c| Some(c.view_id) != picked);
    for camera in others {
        lines.extend(camera.scaled(scale).lines(CAMERA));
    }
    for camera in chosen {
        lines.extend(camera.scaled(scale).lines(PICKED));
    }
    lines
}
