//! Large overlays drawn once into a texture that egui shows, as the 3D viewer
//! is: giving egui hundreds of thousands of vertices for each frame copies
//! them for each frame, and the allocator keeps what that frees.

use std::sync::Arc;

use eframe::egui::{self, Mesh, Rect};
use eframe::egui_wgpu::{RenderState, wgpu};

/// A position in points and a colour, premultiplied as egui's.
const STRIDE: u64 = 12;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

struct Target {
    view: wgpu::TextureView,
    size: [u32; 2],
    id: egui::TextureId,
}

pub struct Canvas {
    rs: RenderState,
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    /// Kept and reused while large enough.
    vertices: Option<wgpu::Buffer>,
    target: Option<Target>,
}

impl Canvas {
    pub fn new(rs: RenderState) -> Self {
        let device = &rs.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("overlay.wgsl"));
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
            label: Some("meshroom overlay view"),
            size: 16,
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
        let premultiplied = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
            operation: wgpu::BlendOperation::Add,
        };
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("meshroom overlay"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Unorm8x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: FORMAT,
                    blend: Some(wgpu::BlendState {
                        color: premultiplied,
                        alpha: premultiplied,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            rs,
            pipeline,
            uniform,
            bind,
            vertices: None,
            target: None,
        }
    }

    /// Draws the meshes, in screen points, into a texture covering `rect`;
    /// egui shows it as an image over `rect`.
    pub fn draw(
        &mut self,
        meshes: &[Arc<Mesh>],
        rect: Rect,
        pixels_per_point: f32,
    ) -> egui::TextureId {
        let size = [
            (rect.width() * pixels_per_point).round().max(1.0) as u32,
            (rect.height() * pixels_per_point).round().max(1.0) as u32,
        ];
        self.resize(size);

        // Triangles one after the other, so no index buffer.
        let count: usize = meshes.iter().map(|m| m.indices.len()).sum();
        let mut data = Vec::with_capacity(count * STRIDE as usize);
        for mesh in meshes {
            for &index in &mesh.indices {
                let vertex = &mesh.vertices[index as usize];
                let p = vertex.pos - rect.min;
                data.extend_from_slice(&p.x.to_le_bytes());
                data.extend_from_slice(&p.y.to_le_bytes());
                data.extend_from_slice(&vertex.color.to_array());
            }
        }
        if self
            .vertices
            .as_ref()
            .is_none_or(|b| b.size() < data.len() as u64)
        {
            self.vertices = Some(self.rs.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("meshroom overlay vertices"),
                size: (data.len() as u64).next_power_of_two().max(STRIDE * 1024),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        let vertices = self.vertices.as_ref().expect("a buffer");
        if !data.is_empty() {
            self.rs.queue.write_buffer(vertices, 0, &data);
        }
        let mut uniform = Vec::with_capacity(16);
        for v in [2.0 / rect.width(), 2.0 / rect.height(), 0.0, 0.0] {
            uniform.extend_from_slice(&v.to_le_bytes());
        }
        self.rs.queue.write_buffer(&self.uniform, 0, &uniform);

        let target = self.target.as_ref().expect("a target");
        let mut encoder = self.rs.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: None,
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &target.view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if count > 0 {
                pass.set_pipeline(&self.pipeline);
                pass.set_bind_group(0, &self.bind, &[]);
                pass.set_vertex_buffer(0, vertices.slice(..data.len() as u64));
                pass.draw(0..count as u32, 0..1);
            }
        }
        self.rs.queue.submit([encoder.finish()]);
        #[cfg(feature = "screenshot")]
        crate::capture::OVERLAYS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        target.id
    }

    fn resize(&mut self, size: [u32; 2]) {
        if self.target.as_ref().is_some_and(|t| t.size == size) {
            return;
        }
        let view = self
            .rs
            .device
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("meshroom overlay"),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: FORMAT,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let mut renderer = self.rs.renderer.write();
        if let Some(old) = self.target.take() {
            renderer.free_texture(&old.id);
        }
        let id =
            renderer.register_native_texture(&self.rs.device, &view, wgpu::FilterMode::Nearest);
        drop(renderer);
        self.target = Some(Target { view, size, id });
    }
}
