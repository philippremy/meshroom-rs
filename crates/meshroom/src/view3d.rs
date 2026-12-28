//! The 3D viewer: what files hold, SfMData and meshes, drawn by our own wgpu pipelines into a
//! texture that egui shows, redrawn only when something changed.
//!
//! As upstream's, it shows a list of items: opening a node adds its 3D outputs, and each can
//! be hidden, removed or, for a mesh, drawn otherwise. Files are read, and their buffers made,
//! on a thread of their own, so that a mesh of millions of triangles holds up nothing.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use av_mesh::TextureSource;
use eframe::egui::{self, Color32, RichText};
use eframe::egui_wgpu::{RenderState, wgpu};
use nalgebra::{Matrix4, Perspective3, Point3, Vector3, Vector4};

use crate::{
    icons, images,
    scene::{self, Camera, Content, MeshScene, Vertex},
    theme::{self, Tip},
};

const STRIDE: u64 = 16;
/// Bytes of a vertex's colours: texture coordinates and RGBA8.
const LOOK_STRIDE: u64 = 12;
/// The most a mesh's textures take on the GPU; larger ones are made smaller.
const TEXTURE_MEMORY: u64 = 2 << 30;
/// Rows of a texture sent at once.
const BAND: u32 = 1024;
const UNIFORM_SIZE: u64 = 96;
const MESH_UNIFORM_SIZE: u64 = 48;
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
/// A mesh's colour when shaded, a light grey as upstream's default material.
const MESH: [f32; 3] = [0.7, 0.7, 0.7];

/// How a mesh is coloured: upstream's first two shading modes, and its own colours, without
/// light where they are of photos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shading {
    Textured,
    Shaded,
    Normal,
}

impl Shading {
    const ALL: [(Shading, &'static str); 3] = [
        (Shading::Textured, "Textured"),
        (Shading::Shaded, "Shaded"),
        (Shading::Normal, "Normal"),
    ];

    /// This, if the mesh has what it needs.
    fn for_mesh(self, has_colors: bool) -> Self {
        match self {
            Shading::Textured if !has_colors => Shading::Shaded,
            shading => shading,
        }
    }
}

/// Whether a mesh's triangles are filled, outlined or both, as upstream's wireframe mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum WireframeMode {
    Solid,
    SolidAndWireframe,
    Wireframe,
}

impl WireframeMode {
    const ALL: [(WireframeMode, &'static str); 3] = [
        (WireframeMode::Solid, "Solid"),
        (WireframeMode::SolidAndWireframe, "Solid + Wireframe"),
        (WireframeMode::Wireframe, "Wireframe"),
    ];
}

/// A buffer and how many items it holds.
type Counted = (wgpu::Buffer, u32);

/// An SfMData on the GPU.
struct Sfm {
    points: Counted,
    cameras: Vec<Camera>,
    camera_lines: Counted,
}

/// Triangles of a mesh, and the number of their material.
struct Part {
    indices: wgpu::Buffer,
    count: u32,
    material: usize,
}

/// A mesh's colours on the GPU.
struct Looks {
    vertices: wgpu::Buffer,
    /// Each material's texture; none if it cannot be read, and the part is drawn shaded.
    textures: Vec<Option<wgpu::BindGroup>>,
    /// What went wrong with them.
    problems: Vec<String>,
}

/// A mesh on the GPU: its points, and its triangles in parts small enough for a buffer.
struct Mesh {
    vertices: wgpu::Buffer,
    /// What it is when textured, if it has colours.
    looks: Option<Looks>,
    parts: Vec<Part>,
    point_count: usize,
    triangle_count: usize,
    shading: Shading,
    wireframe: WireframeMode,
    opacity: f32,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

enum Kind {
    Sfm(Sfm),
    Mesh(Mesh),
}

/// An item of the list: a file and what it shows.
struct Layer {
    /// When it was asked for: the list keeps that order, whichever is read first.
    order: u64,
    file: PathBuf,
    label: String,
    visible: bool,
    center: Point3<f32>,
    radius: f32,
    kind: Kind,
}

/// What a thread made of a file, buffers included.
enum Made {
    Sfm {
        points: Counted,
        cameras: Vec<Camera>,
    },
    Mesh {
        vertices: wgpu::Buffer,
        looks: Option<Looks>,
        parts: Vec<Part>,
        point_count: usize,
        triangle_count: usize,
    },
}

struct Ready {
    made: Made,
    center: [f32; 3],
    radius: f32,
}

type Pending = Arc<Mutex<Option<Result<Ready, String>>>>;

struct Loading {
    order: u64,
    file: PathBuf,
    label: String,
    pending: Pending,
}

struct Target {
    color: wgpu::TextureView,
    depth: wgpu::TextureView,
    size: [u32; 2],
    id: egui::TextureId,
}

struct Pipelines {
    points: wgpu::RenderPipeline,
    lines: wgpu::RenderPipeline,
    /// A mesh's triangles filled, written to the depth buffer.
    fill: wgpu::RenderPipeline,
    /// Filled, see-through: blended, not written to the depth buffer.
    fill_blend: wgpu::RenderPipeline,
    /// Their edges, where the GPU draws triangles as lines.
    edges: Option<wgpu::RenderPipeline>,
    mesh_layout: wgpu::BindGroupLayout,
    /// Filled in the mesh's own colours.
    look: wgpu::RenderPipeline,
    look_blend: wgpu::RenderPipeline,
    texturing: Texturing,
}

/// How a texture is bound.
#[derive(Clone)]
struct Texturing {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
}

pub struct View3d {
    rs: RenderState,
    pipelines: Pipelines,
    uniform: wgpu::Buffer,
    bind: wgpu::BindGroup,
    target: Option<Target>,
    layers: Vec<Layer>,
    loading: Vec<Loading>,
    message: Option<String>,
    /// The view whose camera is drawn picked.
    picked: Option<i64>,
    /// The grid, under the first item shown, and where it is.
    grid: Option<(Counted, Point3<f32>, f32)>,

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
    show_layers: bool,
    /// How a mesh newly read is drawn.
    drawing: (Shading, WireframeMode, f32),
    /// How many items were asked for.
    asked: u64,
    dirty: bool,
}

/// Writes a mapped buffer a piece at a time: mapped memory takes copies, not writes of a
/// value at a time.
struct Writer<'a> {
    view: &'a mut wgpu::BufferViewMut,
    at: usize,
    piece: Vec<u8>,
}

impl Writer<'_> {
    const PIECE: usize = 1 << 20;

    fn put(&mut self, bytes: &[u8]) {
        self.piece.extend_from_slice(bytes);
        if self.piece.len() >= Self::PIECE {
            self.flush();
        }
    }

    fn flush(&mut self) {
        let end = self.at + self.piece.len();
        self.view.slice(self.at..end).copy_from_slice(&self.piece);
        self.at = end;
        self.piece.clear();
    }
}

/// A buffer for vertices or indices, written as it is made: no copy of all the data is kept.
fn mapped(
    device: &wgpu::Device,
    usage: wgpu::BufferUsages,
    size: u64,
    write: impl FnOnce(&mut Writer),
) -> wgpu::Buffer {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("meshroom 3d"),
        size: size
            .max(STRIDE)
            .next_multiple_of(wgpu::COPY_BUFFER_ALIGNMENT),
        usage,
        mapped_at_creation: true,
    });
    {
        let mut view = buffer
            .slice(..)
            .get_mapped_range_mut()
            .expect("mapped at creation");
        let mut writer = Writer {
            view: &mut view,
            at: 0,
            piece: Vec::with_capacity(Writer::PIECE + 64),
        };
        write(&mut writer);
        writer.flush();
        debug_assert_eq!(writer.at as u64, size);
    }
    buffer.unmap();
    buffer
}

/// A position and four bytes, as the vertex layouts read them.
fn put_vertex(out: &mut Writer, position: [f32; 3], extra: [u8; 4]) {
    let mut bytes = [0u8; STRIDE as usize];
    for (p, slot) in position.iter().zip(bytes.as_chunks_mut::<4>().0) {
        slot.copy_from_slice(&p.to_le_bytes());
    }
    bytes[12..].copy_from_slice(&extra);
    out.put(&bytes);
}

fn buffer(device: &wgpu::Device, vertices: &[Vertex]) -> Counted {
    let size = vertices.len() as u64 * STRIDE;
    let buffer = mapped(device, wgpu::BufferUsages::VERTEX, size, |out| {
        for v in vertices {
            put_vertex(out, v.position, v.color);
        }
    });
    (buffer, vertices.len() as u32)
}

/// A mesh's buffers: its points, and its triangles in parts no larger than the GPU allows.
fn mesh_buffers(rs: &RenderState, texturing: &Texturing, mesh: MeshScene) -> Result<Made, String> {
    let device = &rs.device;
    let limit = device.limits().max_buffer_size;
    let size = mesh.vertices.len() as u64 * STRIDE;
    if size > limit {
        return Err(format!(
            "{} points take {} MB, more than this GPU holds in a buffer ({} MB)",
            mesh.vertices.len(),
            size >> 20,
            limit >> 20
        ));
    }
    let vertices = mapped(device, wgpu::BufferUsages::VERTEX, size, |out| {
        for v in &mesh.vertices {
            put_vertex(out, v.position, v.normal.map(|n| n as u8));
        }
    });
    let per_part = ((limit / 12) as usize).clamp(1, 1 << 24);
    let parts = (mesh.parts.iter().enumerate())
        .flat_map(|(material, triangles)| triangles.chunks(per_part).map(move |p| (material, p)))
        .map(|(material, part)| {
            let size = part.len() as u64 * 12;
            let indices = mapped(device, wgpu::BufferUsages::INDEX, size, |out| {
                for i in part.iter().flatten() {
                    out.put(&i.to_le_bytes());
                }
            });
            Part {
                indices,
                count: part.len() as u32 * 3,
                material,
            }
        })
        .collect();
    let looks = (!mesh.looks.is_empty()).then(|| {
        let size = mesh.looks.len() as u64 * LOOK_STRIDE;
        let vertices = mapped(device, wgpu::BufferUsages::VERTEX, size, |out| {
            for look in &mesh.looks {
                let [u, v] = look.uv.map(f32::to_le_bytes);
                let [r, g, b] = look.color;
                out.put(&u);
                out.put(&v);
                out.put(&[r, g, b, if look.lit { 255 } else { 0 }]);
            }
        });
        let mut problems = Vec::new();
        Looks {
            textures: textures(rs, texturing, &mesh.textures, &mut problems),
            vertices,
            problems,
        }
    });
    Ok(Made::Mesh {
        vertices,
        looks,
        parts,
        point_count: mesh.point_count,
        triangle_count: mesh.parts.iter().map(Vec::len).sum(),
    })
}

/// The largest side the textures of a mesh may have, so that they fit in `TEXTURE_MEMORY` with
/// their smaller copies.
fn texture_side(count: usize, largest: u32) -> u32 {
    let mut side = largest;
    while side > 256 && count as u64 * u64::from(side).pow(2) * 4 * 4 / 3 > TEXTURE_MEMORY {
        side /= 2;
    }
    side
}

/// The textures of the materials, white for one that has none; nothing where it cannot be read.
fn textures(
    rs: &RenderState,
    texturing: &Texturing,
    sources: &[Option<TextureSource>],
    problems: &mut Vec<String>,
) -> Vec<Option<wgpu::BindGroup>> {
    let mut different: Vec<&TextureSource> = Vec::new();
    for source in sources.iter().flatten() {
        if !different.contains(&source) {
            different.push(source);
        }
    }
    let largest = rs.device.limits().max_texture_dimension_2d;
    let side = texture_side(different.len(), largest);
    let white = texture(
        rs,
        texturing,
        image::RgbaImage::from_pixel(1, 1, image::Rgba([255; 4])),
    );
    let made: Vec<Option<wgpu::BindGroup>> = different
        .iter()
        .map(|source| {
            let pixels = match source {
                TextureSource::File(file) => images::pixels(file, side)
                    .map(|(pixels, _)| pixels)
                    .map_err(|error| format!("{}: {error}", file.display())),
                TextureSource::Embedded(bytes) => images::pixels_of(bytes, side)
                    .map_err(|error| format!("a texture in the file: {error}")),
            };
            match pixels {
                Ok(pixels) if pixels.width() > 0 && pixels.height() > 0 => {
                    Some(texture(rs, texturing, pixels))
                }
                Ok(_) => None,
                Err(problem) => {
                    tracing::warn!("cannot read a mesh's texture: {problem}");
                    problems.push(problem);
                    None
                }
            }
        })
        .collect();
    let of = |source: &Option<TextureSource>| {
        let at = different.iter().position(|d| Some(*d) == source.as_ref());
        at.map_or(Some(white.clone()), |at| made[at].clone())
    };
    sources.iter().map(of).collect()
}

/// A texture and its smaller copies, each half the size, that it is drawn with from afar.
fn texture(rs: &RenderState, texturing: &Texturing, image: image::RgbaImage) -> wgpu::BindGroup {
    let (width, height) = image.dimensions();
    let levels = width.max(height).ilog2() + 1;
    let texture = rs.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("meshroom mesh texture"),
        size: wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let mut image = image;
    for level in 0..levels {
        if level > 0 {
            image = halved(&image);
        }
        let (width, height) = image.dimensions();
        let row = width as usize * 4;
        // A band at a time: each is copied once more on its way.
        for (band, rows) in image.as_raw().chunks(row * BAND as usize).enumerate() {
            rs.queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &texture,
                    mip_level: level,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: band as u32 * BAND,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                rows,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row as u32),
                    rows_per_image: None,
                },
                wgpu::Extent3d {
                    width,
                    height: (rows.len() / row) as u32,
                    depth_or_array_layers: 1,
                },
            );
            if height > BAND {
                rs.queue.submit([]);
            }
        }
    }
    rs.device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &texturing.layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &texture.create_view(&Default::default()),
                ),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&texturing.sampler),
            },
        ],
    })
}

/// An image of half the size, each pixel the mean of four.
fn halved(image: &image::RgbaImage) -> image::RgbaImage {
    let (width, height) = image.dimensions();
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    let from = image.as_raw();
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(w as usize * h as usize * 4);
    for y in 0..h {
        let upper = 2 * y as usize * row;
        let lower = (2 * y + 1).min(height - 1) as usize * row;
        for x in 0..w {
            let left = 2 * x as usize * 4;
            let right = (2 * x + 1).min(width - 1) as usize * 4;
            for c in 0..4 {
                let four = [upper + left, upper + right, lower + left, lower + right];
                let sum: u32 = four.iter().map(|at| u32::from(from[at + c])).sum();
                out.push(((sum + 2) / 4) as u8);
            }
        }
    }
    image::RgbaImage::from_raw(w, h, out).expect("four bytes a pixel")
}

/// Reads a file and makes its buffers.
fn make(rs: &RenderState, texturing: &Texturing, file: &Path) -> Result<Ready, String> {
    let device = &rs.device;
    let content = scene::load(file)?;
    let (center, radius) = content.extent();
    let made = match content {
        Content::Sfm(scene) => Made::Sfm {
            points: buffer(device, &scene.points),
            cameras: scene.cameras,
        },
        Content::Mesh(mesh) => mesh_buffers(rs, texturing, mesh)?,
    };
    Ok(Ready {
        made,
        center,
        radius,
    })
}

/// The smallest sphere around two.
fn merge(a: (Point3<f32>, f32), b: (Point3<f32>, f32)) -> (Point3<f32>, f32) {
    let between = b.0 - a.0;
    let distance = between.norm();
    if distance + b.1 <= a.1 {
        return a;
    }
    if distance + a.1 <= b.1 {
        return b;
    }
    let radius = (distance + a.1 + b.1) / 2.0;
    (a.0 + between * ((radius - a.1) / distance), radius)
}

impl View3d {
    pub fn new(rs: RenderState) -> Self {
        let device = &rs.device;
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let uniform_layout = |visibility| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            })
        };
        let layout = uniform_layout(wgpu::ShaderStages::VERTEX_FRAGMENT);
        let mesh_layout = uniform_layout(wgpu::ShaderStages::FRAGMENT);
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
        let scene_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let mesh_pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout), Some(&mesh_layout)],
            immediate_size: 0,
        });
        let texturing = Texturing {
            layout: device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: None,
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                ],
            }),
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                ..Default::default()
            }),
        };
        let look_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout), Some(&mesh_layout), Some(&texturing.layout)],
            immediate_size: 0,
        });
        let look_attributes = wgpu::vertex_attr_array![2 => Float32x2, 3 => Unorm8x4];
        let colored = wgpu::vertex_attr_array![0 => Float32x3, 1 => Unorm8x4];
        let normals = wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm8x4];
        let blend = Some(wgpu::BlendState::ALPHA_BLENDING);

        struct Spec<'a> {
            layout: &'a wgpu::PipelineLayout,
            vertex: &'a str,
            fragment: &'a str,
            step_mode: wgpu::VertexStepMode,
            attributes: &'a [wgpu::VertexAttribute],
            primitive: wgpu::PrimitiveState,
            depth_write: bool,
            depth_compare: wgpu::CompareFunction,
            bias: wgpu::DepthBiasState,
            blend: Option<wgpu::BlendState>,
            /// Those of a second buffer.
            looks: Option<&'a [wgpu::VertexAttribute]>,
        }
        let pipeline = |spec: Spec| {
            let mut buffers = vec![Some(wgpu::VertexBufferLayout {
                array_stride: STRIDE,
                step_mode: spec.step_mode,
                attributes: spec.attributes,
            })];
            buffers.extend(spec.looks.map(|attributes| {
                Some(wgpu::VertexBufferLayout {
                    array_stride: LOOK_STRIDE,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes,
                })
            }));
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(spec.layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some(spec.vertex),
                    compilation_options: Default::default(),
                    buffers: &buffers,
                },
                primitive: spec.primitive,
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(spec.depth_write),
                    depth_compare: Some(spec.depth_compare),
                    stencil: Default::default(),
                    bias: spec.bias,
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(spec.fragment),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: COLOR,
                        blend: spec.blend,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let base = |vertex, fragment, topology| Spec {
            layout: &scene_layout,
            vertex,
            fragment,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &colored,
            primitive: wgpu::PrimitiveState {
                topology,
                ..Default::default()
            },
            depth_write: true,
            depth_compare: wgpu::CompareFunction::Less,
            bias: Default::default(),
            blend: None,
            looks: None,
        };
        let points = pipeline(Spec {
            step_mode: wgpu::VertexStepMode::Instance,
            ..base("point_vs", "fs", wgpu::PrimitiveTopology::TriangleStrip)
        });
        let lines = pipeline(base("line_vs", "fs", wgpu::PrimitiveTopology::LineList));
        let mesh = |fragment, polygon_mode, depth_write, blend| Spec {
            layout: &mesh_pipeline_layout,
            attributes: &normals,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                polygon_mode,
                ..Default::default()
            },
            depth_write,
            blend,
            ..base("mesh_vs", fragment, wgpu::PrimitiveTopology::TriangleList)
        };
        let fill = pipeline(mesh("mesh_fs", wgpu::PolygonMode::Fill, true, None));
        let fill_blend = pipeline(mesh("mesh_fs", wgpu::PolygonMode::Fill, false, blend));
        let look = |depth_write, blend| Spec {
            layout: &look_layout,
            vertex: "look_vs",
            looks: Some(&look_attributes),
            ..mesh("look_fs", wgpu::PolygonMode::Fill, depth_write, blend)
        };
        let (look, look_blend) = (pipeline(look(true, None)), pipeline(look(false, blend)));
        // Edges over their own triangles: drawn where the depth is equal, pulled forward.
        let edges = device
            .features()
            .contains(wgpu::Features::POLYGON_MODE_LINE)
            .then(|| {
                pipeline(Spec {
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    bias: wgpu::DepthBiasState {
                        constant: -2,
                        slope_scale: -1.0,
                        clamp: 0.0,
                    },
                    ..mesh("wire_fs", wgpu::PolygonMode::Line, false, blend)
                })
            });
        Self {
            pipelines: Pipelines {
                points,
                lines,
                fill,
                fill_blend,
                edges,
                mesh_layout,
                look,
                look_blend,
                texturing,
            },
            uniform,
            bind,
            target: None,
            layers: Vec::new(),
            loading: Vec::new(),
            message: None,
            picked: None,
            grid: None,
            focus: Point3::origin(),
            yaw: 0.0,
            pitch: 0.25,
            distance: 3.0,
            point_size: 1.0,
            camera_scale: 1.0,
            ppp: 1.0,
            show_cameras: true,
            show_grid: true,
            show_layers: true,
            drawing: (Shading::Textured, WireframeMode::Solid, 1.0),
            asked: 0,
            dirty: true,
            rs,
        }
    }

    #[cfg(feature = "screenshot")]
    pub fn set_point_size(&mut self, size: f32) {
        self.point_size = size;
        self.dirty = true;
    }

    /// Draws every mesh so, those read after too.
    #[cfg(feature = "screenshot")]
    pub fn set_mesh_drawing(&mut self, shading: Shading, wireframe: WireframeMode, opacity: f32) {
        self.drawing = (shading, wireframe, opacity);
        for layer in &mut self.layers {
            if let Kind::Mesh(mesh) = &mut layer.kind {
                let shading = shading.for_mesh(mesh.looks.is_some());
                (mesh.shading, mesh.wireframe, mesh.opacity) = (shading, wireframe, opacity);
            }
        }
        self.dirty = true;
    }

    /// The views that have a camera in the items shown.
    pub fn reconstructed(&self) -> Vec<i64> {
        self.sfm_layers()
            .flat_map(|sfm| &sfm.cameras)
            .map(|c| c.view_id)
            .collect()
    }

    fn sfm_layers(&self) -> impl Iterator<Item = &Sfm> {
        self.layers
            .iter()
            .filter(|l| l.visible)
            .filter_map(|l| match &l.kind {
                Kind::Sfm(sfm) => Some(sfm),
                Kind::Mesh(_) => None,
            })
    }

    /// Adds a file to the items, read on a thread of its own; one already there is read again
    /// and keeps its place and settings.
    pub fn add(&mut self, file: &Path, label: &str, ctx: &egui::Context) {
        if self.loading.iter().any(|l| l.file == file) {
            return;
        }
        let pending: Pending = Arc::default();
        let (into, ctx, path) = (pending.clone(), ctx.clone(), file.to_owned());
        let (rs, texturing) = (self.rs.clone(), self.pipelines.texturing.clone());
        std::thread::spawn(move || {
            let result = make(&rs, &texturing, &path);
            *into.lock().expect("scene") = Some(result);
            ctx.request_repaint();
        });
        // One already there keeps its place.
        let order = match self.layers.iter().find(|l| l.file == file) {
            Some(layer) => layer.order,
            None => {
                self.asked += 1;
                self.asked
            }
        };
        self.loading.push(Loading {
            order,
            file: file.to_owned(),
            label: label.to_owned(),
            pending,
        });
        self.message = None;
    }

    /// Shows only the items of these files.
    pub fn show_only(&mut self, files: &[PathBuf]) {
        for layer in &mut self.layers {
            layer.visible = files.contains(&layer.file);
        }
        self.dirty = true;
    }

    /// Reads every item again.
    pub fn reload(&mut self, ctx: &egui::Context) {
        let files: Vec<(PathBuf, String)> = self
            .layers
            .iter()
            .map(|l| (l.file.clone(), l.label.clone()))
            .collect();
        for (file, label) in files {
            self.add(&file, &label, ctx);
        }
    }

    pub fn clear(&mut self, message: Option<String>) {
        self.layers.clear();
        self.loading.clear();
        self.grid = None;
        self.message = message;
        self.dirty = true;
    }

    fn receive(&mut self) {
        let mut index = 0;
        while index < self.loading.len() {
            let result = self.loading[index].pending.lock().expect("scene").take();
            let Some(result) = result else {
                index += 1;
                continue;
            };
            let loading = self.loading.remove(index);
            match result {
                Ok(ready) => self.show(loading.order, loading.file, loading.label, ready),
                Err(error) => {
                    self.message = Some(format!("{}: {error}", loading.file.display()));
                }
            }
        }
    }

    fn show(&mut self, order: u64, file: PathBuf, label: String, ready: Ready) {
        let kind = match ready.made {
            Made::Sfm { points, cameras } => {
                let lines = camera_lines(&cameras, self.picked, self.camera_scale);
                Kind::Sfm(Sfm {
                    points,
                    camera_lines: buffer(&self.rs.device, &lines),
                    cameras,
                })
            }
            Made::Mesh {
                vertices,
                looks,
                parts,
                point_count,
                triangle_count,
            } => {
                let uniform = self.rs.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: MESH_UNIFORM_SIZE,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let bind = self
                    .rs
                    .device
                    .create_bind_group(&wgpu::BindGroupDescriptor {
                        label: None,
                        layout: &self.pipelines.mesh_layout,
                        entries: &[wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform.as_entire_binding(),
                        }],
                    });
                // A mesh read again is drawn as it was.
                let before = self.layers.iter().find_map(|l| match &l.kind {
                    Kind::Mesh(m) if l.file == file => Some((m.shading, m.wireframe, m.opacity)),
                    _ => None,
                });
                let (shading, wireframe, opacity) = before.unwrap_or(self.drawing);
                let shading = shading.for_mesh(looks.is_some());
                Kind::Mesh(Mesh {
                    vertices,
                    looks,
                    parts,
                    point_count,
                    triangle_count,
                    shading,
                    wireframe,
                    opacity,
                    uniform,
                    bind,
                })
            }
        };
        let layer = Layer {
            order,
            file,
            label,
            visible: true,
            center: Point3::from(ready.center),
            radius: ready.radius,
            kind,
        };
        match self.layers.iter_mut().find(|l| l.file == layer.file) {
            Some(old) => {
                let visible = old.visible;
                *old = Layer { visible, ..layer };
            }
            None => {
                let at = self.layers.partition_point(|l| l.order < layer.order);
                self.layers.insert(at, layer);
            }
        }
        // The first item sets the grid and the view; those added after leave them.
        if self.grid.is_none() {
            let (center, radius) = self.extent();
            self.grid = Some((self.grid_lines(center, radius), center, radius));
            self.reset();
        }
        self.dirty = true;
    }

    fn grid_lines(&self, center: Point3<f32>, radius: f32) -> Counted {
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
        buffer(&self.rs.device, &grid)
    }

    /// Around the items shown, or all of them when none is.
    fn extent(&self) -> (Point3<f32>, f32) {
        let around = |visible_only: bool| {
            self.layers
                .iter()
                .filter(|l| l.visible || !visible_only)
                .map(|l| (l.center, l.radius))
                .reduce(merge)
        };
        around(true)
            .or_else(|| around(false))
            .unwrap_or((Point3::origin(), 1.0))
    }

    fn reset(&mut self) {
        let (center, radius) = self.extent();
        self.focus = center;
        (self.yaw, self.pitch, self.distance) = (0.0, 0.25, radius * 2.6);
        self.dirty = true;
    }

    /// Marks the camera of a view.
    pub fn pick(&mut self, view: Option<i64>) {
        if self.picked == view {
            return;
        }
        self.picked = view;
        self.camera_lines_changed();
    }

    fn camera_lines_changed(&mut self) {
        for layer in &mut self.layers {
            if let Kind::Sfm(sfm) = &mut layer.kind {
                let lines = camera_lines(&sfm.cameras, self.picked, self.camera_scale);
                sfm.camera_lines = buffer(&self.rs.device, &lines);
            }
        }
        self.dirty = true;
    }

    fn view_proj(&self, aspect: f32) -> Matrix4<f32> {
        let radius = self.extent().1;
        let view = Matrix4::look_at_rh(&self.eye(), &self.focus, &Vector3::y());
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

    fn eye(&self) -> Point3<f32> {
        let offset = Vector3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        ) * self.distance;
        self.focus + offset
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
        let mut put = |values: &[f32]| {
            for v in values {
                uniform.extend_from_slice(&v.to_le_bytes());
            }
        };
        put(matrix.as_slice());
        // As upstream: the radius in points, over a viewport 2 wide.
        let radius = 2.0 * self.point_size * self.ppp;
        put(&[radius / w as f32, radius / h as f32, 0.0, 0.0]);
        let eye = self.eye();
        put(&[eye.x, eye.y, eye.z, 1.0]);
        self.rs.queue.write_buffer(&self.uniform, 0, &uniform);
        for layer in &self.layers {
            if let Kind::Mesh(mesh) = &layer.kind {
                let mut data = Vec::with_capacity(MESH_UNIFORM_SIZE as usize);
                let alpha = mesh.opacity;
                // Edges darker over the surface, lighter alone.
                let edge = match mesh.wireframe {
                    WireframeMode::Wireframe => 0.75,
                    _ => 0.2,
                };
                for v in [MESH[0], MESH[1], MESH[2], alpha, edge, edge, edge, alpha] {
                    data.extend_from_slice(&v.to_le_bytes());
                }
                let mode: u32 = match mesh.shading {
                    // Textured, it is drawn otherwise.
                    Shading::Shaded | Shading::Textured => 0,
                    Shading::Normal => 1,
                };
                for v in [mode, 0, 0, 0] {
                    data.extend_from_slice(&v.to_le_bytes());
                }
                self.rs.queue.write_buffer(&mesh.uniform, 0, &data);
            }
        }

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
            pass.set_bind_group(0, &self.bind, &[]);
            let visible = || self.layers.iter().filter(|l| l.visible);
            let draw_lines = |pass: &mut wgpu::RenderPass, (buffer, count): &Counted| {
                if *count > 0 {
                    pass.set_vertex_buffer(0, buffer.slice(..));
                    pass.draw(0..*count, 0..1);
                }
            };
            pass.set_pipeline(&self.pipelines.lines);
            if self.show_grid
                && let Some((grid, ..)) = &self.grid
            {
                draw_lines(&mut pass, grid);
            }
            let sfms = || {
                visible().filter_map(|l| match &l.kind {
                    Kind::Sfm(sfm) => Some(sfm),
                    Kind::Mesh(_) => None,
                })
            };
            if self.show_cameras {
                for sfm in sfms() {
                    draw_lines(&mut pass, &sfm.camera_lines);
                }
            }
            if self.point_size > 0.0 {
                pass.set_pipeline(&self.pipelines.points);
                for sfm in sfms().filter(|s| s.points.1 > 0) {
                    pass.set_vertex_buffer(0, sfm.points.0.slice(..));
                    pass.draw(0..4, 0..sfm.points.1);
                }
            }
            let meshes = || {
                visible().filter_map(|l| match &l.kind {
                    Kind::Mesh(mesh) if mesh.opacity > 0.0 => Some(mesh),
                    _ => None,
                })
            };
            let draw_mesh = |pass: &mut wgpu::RenderPass, mesh: &Mesh| {
                pass.set_bind_group(1, &mesh.bind, &[]);
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                for part in &mesh.parts {
                    pass.set_index_buffer(part.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..part.count, 0, 0..1);
                }
            };
            let fill = |pass: &mut wgpu::RenderPass, mesh: &Mesh, plain, textured| {
                let looks = mesh.looks.as_ref();
                let Some(looks) = looks.filter(|_| mesh.shading == Shading::Textured) else {
                    pass.set_pipeline(plain);
                    return draw_mesh(pass, mesh);
                };
                pass.set_bind_group(1, &mesh.bind, &[]);
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_vertex_buffer(1, looks.vertices.slice(..));
                for part in &mesh.parts {
                    match &looks.textures[part.material] {
                        Some(texture) => {
                            pass.set_pipeline(textured);
                            pass.set_bind_group(2, texture, &[]);
                        }
                        None => pass.set_pipeline(plain),
                    }
                    pass.set_index_buffer(part.indices.slice(..), wgpu::IndexFormat::Uint32);
                    pass.draw_indexed(0..part.count, 0, 0..1);
                }
            };
            let pipelines = &self.pipelines;
            // The opaque first, then the edges over them, then what is seen through.
            let filled = |mesh: &&Mesh| mesh.wireframe != WireframeMode::Wireframe;
            for mesh in meshes().filter(filled).filter(|m| m.opacity >= 1.0) {
                fill(&mut pass, mesh, &pipelines.fill, &pipelines.look);
            }
            if let Some(edges) = &self.pipelines.edges {
                pass.set_pipeline(edges);
                for mesh in meshes().filter(|m| m.wireframe != WireframeMode::Solid) {
                    draw_mesh(&mut pass, mesh);
                }
            }
            for mesh in meshes().filter(filled).filter(|m| m.opacity < 1.0) {
                fill(
                    &mut pass,
                    mesh,
                    &pipelines.fill_blend,
                    &pipelines.look_blend,
                );
            }
        }
        self.rs.queue.submit([encoder.finish()]);
        self.dirty = false;
        #[cfg(feature = "screenshot")]
        crate::capture::SCENES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    /// The view of the camera nearest to a point of the screen, if one is near.
    fn camera_at(&self, rect: egui::Rect, at: egui::Pos2) -> Option<i64> {
        if !self.show_cameras {
            return None;
        }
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
        self.sfm_layers()
            .flat_map(|sfm| &sfm.cameras)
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

        let note = if !self.loading.is_empty() && self.layers.is_empty() {
            Some(("Reading…".to_owned(), theme::weak()))
        } else if let Some(message) = &self.message {
            Some((message.clone(), theme::WARNING))
        } else if self.layers.is_empty() {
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
        if !self.layers.is_empty() || !self.loading.is_empty() {
            if self.show_layers {
                self.layer_list(ui, rect);
            }
            self.toolbar(ui, rect);
        }
        clicked
    }

    /// Upstream's list of what is shown, over the top left: each item with its settings.
    fn layer_list(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let area = egui::Rect::from_min_size(
            rect.left_top() + egui::vec2(6.0, 6.0),
            egui::vec2(290.0_f32.min(rect.width() - 12.0), rect.height() - 60.0),
        );
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let lines_available = self.pipelines.edges.is_some();
        let mut remove = None;
        let mut changed = false;
        egui::Frame::NONE
            .fill(theme::palette().toolbar.gamma_multiply(0.92))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(6))
            .show(&mut child, |ui| {
                theme::flat(ui);
                ui.set_width(area.width() - 12.0);
                egui::ScrollArea::vertical()
                    .max_height(area.height() - 12.0)
                    .show(ui, |ui| {
                        for (index, layer) in self.layers.iter_mut().enumerate() {
                            if index > 0 {
                                ui.separator();
                            }
                            ui.horizontal(|ui| {
                                changed |= ui.checkbox(&mut layer.visible, "").changed();
                                let mut counts = match &layer.kind {
                                    Kind::Sfm(sfm) => format!(
                                        "{} points, {} cameras",
                                        sfm.points.1,
                                        sfm.cameras.len()
                                    ),
                                    Kind::Mesh(mesh) => format!(
                                        "{} points, {} triangles",
                                        mesh.point_count, mesh.triangle_count
                                    ),
                                };
                                let looks = match &layer.kind {
                                    Kind::Mesh(mesh) => mesh.looks.as_ref(),
                                    Kind::Sfm(_) => None,
                                };
                                for problem in looks.iter().flat_map(|l| &l.problems) {
                                    counts += &format!("\nCannot read {problem}");
                                }
                                // The name fills the row, up to the button.
                                let height = ui.spacing().interact_size.y;
                                let width = ui.available_width() - height - 4.0;
                                ui.allocate_ui_with_layout(
                                    egui::vec2(width, height),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_width(width);
                                        ui.add(egui::Label::new(&layer.label).truncate())
                                            .tip(format!("{}\n{counts}", layer.file.display()));
                                    },
                                );
                                if ui
                                    .small_button(icons::CLEAR)
                                    .tip("Remove from the viewer")
                                    .clicked()
                                {
                                    remove = Some(index);
                                }
                            });
                            if let Kind::Mesh(mesh) = &mut layer.kind {
                                changed |= mesh_settings(ui, index, mesh, lines_available);
                            }
                        }
                        for loading in &self.loading {
                            ui.label(
                                RichText::new(format!("{}: reading…", loading.label))
                                    .color(theme::weak()),
                            );
                        }
                    });
            });
        if let Some(index) = remove {
            self.layers.remove(index);
            if self.layers.is_empty() {
                self.grid = None;
            }
            changed = true;
        }
        self.dirty |= changed;
    }

    fn toolbar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        theme::toolbar(ui, rect, true, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(icons::with(icons::CENTER_FOCUS_STRONG, "Fit"))
                    .tip("Show everything (double-click)")
                    .clicked()
                {
                    self.reset();
                }
                theme::check(
                    ui,
                    &mut self.show_layers,
                    &icons::with(icons::LIST, "Layers"),
                );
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
                if ui.add(scale).tip("Camera Scale").changed() {
                    self.camera_lines_changed();
                }
                self.dirty |= changed;
            });
        });
    }
}

/// A mesh's settings, as upstream's: shading, wireframe and opacity.
fn mesh_settings(ui: &mut egui::Ui, index: usize, mesh: &mut Mesh, lines: bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        let has_colors = mesh.looks.is_some();
        let names = Shading::ALL.iter();
        let shading = (names.clone().find(|(s, _)| *s == mesh.shading)).map_or("", |(_, n)| n);
        egui::ComboBox::from_id_salt(("shading", index))
            .selected_text(shading)
            .width(80.0)
            .show_ui(ui, |ui| {
                for &(value, name) in names.filter(|(s, _)| s.for_mesh(has_colors) == *s) {
                    changed |= ui
                        .selectable_value(&mut mesh.shading, value, name)
                        .changed();
                }
            })
            .response
            .tip("Shading");
        if lines {
            let name = WireframeMode::ALL
                .iter()
                .find(|(w, _)| *w == mesh.wireframe)
                .map_or("", |(_, n)| n);
            egui::ComboBox::from_id_salt(("wireframe", index))
                .selected_text(name)
                .width(120.0)
                .show_ui(ui, |ui| {
                    for (value, name) in WireframeMode::ALL {
                        changed |= ui
                            .selectable_value(&mut mesh.wireframe, value, name)
                            .changed();
                    }
                })
                .response
                .tip("Wireframe");
        }
    });
    ui.horizontal(|ui| {
        ui.add_space(24.0);
        ui.label(RichText::new("Opacity").color(theme::weak()));
        ui.spacing_mut().slider_width = 120.0;
        changed |= ui
            .add(egui::Slider::new(&mut mesh.opacity, 0.0..=1.0).step_by(0.01))
            .changed();
    });
    changed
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn textures_fit_in_memory() {
        assert_eq!(texture_side(1, 16384), 16384);
        assert_eq!(texture_side(6, 16384), 8192);
        assert_eq!(texture_side(7, 16384), 4096);
        assert_eq!(texture_side(0, 8192), 8192);
    }

    #[test]
    fn halved_images() {
        let image = image::RgbaImage::from_fn(5, 2, |x, y| image::Rgba([(x * 10 + y) as u8; 4]));
        let half = halved(&image);
        assert_eq!(half.dimensions(), (2, 1));
        // The mean of 0, 10, 1 and 11, rounded.
        assert_eq!(half.get_pixel(0, 0).0, [6; 4]);
        assert_eq!(halved(&half).dimensions(), (1, 1));
        assert_eq!(
            halved(&halved(&half)).get_pixel(0, 0),
            halved(&half).get_pixel(0, 0)
        );
    }

    #[test]
    fn spheres_merged() {
        let a = (Point3::new(0.0, 0.0, 0.0), 1.0);
        let inside = (Point3::new(0.5, 0.0, 0.0), 0.2);
        assert_eq!(merge(a, inside), a);
        assert_eq!(merge(inside, a), a);
        let (center, radius) = merge(a, (Point3::new(4.0, 0.0, 0.0), 1.0));
        assert_eq!((center, radius), (Point3::new(2.0, 0.0, 0.0), 3.0));
    }
}
