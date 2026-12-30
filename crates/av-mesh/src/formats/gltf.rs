//! glTF 2.0 and GLB: written with `gltf-json`'s types, read with `gltf`.
//!
//! As upstream asks Assimp (`aiProcess_GenNormals`), the points are not shared between
//! triangles and each has the normal of its triangle: Qt 3D shades faceted meshes correctly then.
//! With a texture file next to the mesh, a GLB carries the image inside; a glTF names it.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gltf_json as json;
use gltf_json::validation::{Checked, USize64};
use json::Index;

use av_image::to_srgb;

use crate::colored::{NONE, Surface, TextureSource, byte, texture_file};

use super::{Polygons, Scene, face_normal};

/// The buffer of a file, and the views of it so far.
struct Buffers {
    bytes: Vec<u8>,
    views: Vec<json::buffer::View>,
    accessors: Vec<json::Accessor>,
}

impl Buffers {
    fn view(
        &mut self,
        data: &[u8],
        target: Option<json::buffer::Target>,
    ) -> Index<json::buffer::View> {
        while !self.bytes.len().is_multiple_of(4) {
            self.bytes.push(0);
        }
        let offset = self.bytes.len();
        self.bytes.extend_from_slice(data);
        self.views.push(json::buffer::View {
            buffer: Index::new(0),
            byte_length: USize64(data.len() as u64),
            byte_offset: Some(USize64(offset as u64)),
            byte_stride: None,
            extensions: None,
            extras: Default::default(),
            name: None,
            target: target.map(Checked::Valid),
        });
        Index::new(self.views.len() as u32 - 1)
    }

    fn accessor(
        &mut self,
        data: &[u8],
        count: usize,
        component_type: json::accessor::ComponentType,
        kind: json::accessor::Type,
        target: json::buffer::Target,
        range: Option<(Vec<f32>, Vec<f32>)>,
    ) -> Index<json::Accessor> {
        let view = self.view(data, Some(target));
        self.accessors.push(json::Accessor {
            buffer_view: Some(view),
            byte_offset: Some(USize64(0)),
            count: USize64(count as u64),
            component_type: Checked::Valid(json::accessor::GenericComponentType(component_type)),
            extensions: None,
            extras: Default::default(),
            type_: Checked::Valid(kind),
            min: range.as_ref().map(|r| json::Value::from(r.0.clone())),
            max: range.as_ref().map(|r| json::Value::from(r.1.clone())),
            name: None,
            normalized: false,
            sparse: None,
        });
        Index::new(self.accessors.len() as u32 - 1)
    }
}

fn floats(values: impl IntoIterator<Item = f32>) -> Vec<u8> {
    values.into_iter().flat_map(f32::to_le_bytes).collect()
}

pub(super) fn write(path: &Path, scene: &Scene, binary: bool) -> std::io::Result<()> {
    let directory = path.parent().unwrap_or(Path::new("."));
    let mut buffers = Buffers {
        bytes: Vec::new(),
        views: Vec::new(),
        accessors: Vec::new(),
    };
    let mut root = json::Root {
        asset: json::Asset {
            version: "2.0".into(),
            generator: Some("AliceVision (Rust)".into()),
            ..Default::default()
        },
        ..Default::default()
    };

    // One image per texture file, whatever the number of materials that use it.
    let mut images: BTreeMap<String, Index<json::Texture>> = BTreeMap::new();
    for material in &scene.materials {
        let mut pbr = json::material::PbrMetallicRoughness {
            base_color_factor: json::material::PbrBaseColorFactor([
                material.diffuse[0],
                material.diffuse[1],
                material.diffuse[2],
                1.0,
            ]),
            metallic_factor: json::material::StrengthFactor(0.0),
            roughness_factor: json::material::StrengthFactor(1.0),
            ..Default::default()
        };
        if let Some(name) = &material.diffuse_texture {
            let texture = match images.get(name) {
                Some(texture) => *texture,
                None => {
                    let file = fs::read(directory.join(name)).ok();
                    let mime = match Path::new(name)
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                        .as_deref()
                    {
                        Some("png") => Some("image/png"),
                        Some("jpg" | "jpeg") => Some("image/jpeg"),
                        _ => None,
                    };
                    // Only a PNG or a JPEG may be inside; anything else is named.
                    let image = match (binary, file, mime) {
                        (true, Some(bytes), Some(mime)) => json::Image {
                            buffer_view: Some(buffers.view(&bytes, None)),
                            mime_type: Some(json::image::MimeType(mime.into())),
                            uri: None,
                            name: Some(name.clone()),
                            extensions: None,
                            extras: Default::default(),
                        },
                        _ => json::Image {
                            buffer_view: None,
                            mime_type: None,
                            uri: Some(name.clone()),
                            name: Some(name.clone()),
                            extensions: None,
                            extras: Default::default(),
                        },
                    };
                    root.images.push(image);
                    root.textures.push(json::Texture {
                        name: None,
                        sampler: None,
                        source: Index::new(root.images.len() as u32 - 1),
                        extensions: None,
                        extras: Default::default(),
                    });
                    let texture = Index::new(root.textures.len() as u32 - 1);
                    images.insert(name.clone(), texture);
                    texture
                }
            };
            pbr.base_color_texture = Some(json::texture::Info {
                index: texture,
                tex_coord: 0,
                extensions: None,
                extras: Default::default(),
            });
        }
        root.materials.push(json::Material {
            name: Some(material.name.clone()),
            pbr_metallic_roughness: pbr,
            ..Default::default()
        });
    }

    let mut nodes = Vec::new();
    for mesh in &scene.meshes {
        if mesh.triangles.is_empty() {
            continue;
        }
        let mut positions = Vec::with_capacity(mesh.triangles.len() * 3);
        let mut normals = Vec::with_capacity(mesh.triangles.len() * 3);
        let mut uvs = Vec::new();
        for t in &mesh.triangles {
            let corners = t.map(|i| mesh.positions[i as usize]);
            let normal = face_normal(corners[0], corners[1], corners[2]);
            for (k, corner) in corners.iter().enumerate() {
                positions.push(*corner);
                normals.push(normal);
                if !mesh.uvs.is_empty() {
                    // From the top in glTF, from the bottom elsewhere.
                    let [u, v] = mesh.uvs[t[k] as usize];
                    uvs.push([u, 1.0 - v]);
                }
            }
        }
        let bounds = |points: &[[f32; 3]]| {
            let mut low = vec![f32::INFINITY; 3];
            let mut high = vec![f32::NEG_INFINITY; 3];
            for p in points {
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            (low, high)
        };
        use json::accessor::{ComponentType, Type};
        use json::buffer::Target;
        let mut attributes = BTreeMap::new();
        attributes.insert(
            Checked::Valid(json::mesh::Semantic::Positions),
            buffers.accessor(
                &floats(positions.iter().flatten().copied()),
                positions.len(),
                ComponentType::F32,
                Type::Vec3,
                Target::ArrayBuffer,
                Some(bounds(&positions)),
            ),
        );
        attributes.insert(
            Checked::Valid(json::mesh::Semantic::Normals),
            buffers.accessor(
                &floats(normals.iter().flatten().copied()),
                normals.len(),
                ComponentType::F32,
                Type::Vec3,
                Target::ArrayBuffer,
                None,
            ),
        );
        if !uvs.is_empty() {
            attributes.insert(
                Checked::Valid(json::mesh::Semantic::TexCoords(0)),
                buffers.accessor(
                    &floats(uvs.iter().flatten().copied()),
                    uvs.len(),
                    ComponentType::F32,
                    Type::Vec2,
                    Target::ArrayBuffer,
                    None,
                ),
            );
        }
        let sequence: Vec<u8> = (0..positions.len() as u32)
            .flat_map(u32::to_le_bytes)
            .collect();
        let indices = buffers.accessor(
            &sequence,
            positions.len(),
            ComponentType::U32,
            Type::Scalar,
            Target::ElementArrayBuffer,
            None,
        );
        root.meshes.push(json::Mesh {
            extensions: None,
            extras: Default::default(),
            name: None,
            primitives: vec![json::mesh::Primitive {
                attributes,
                extensions: None,
                extras: Default::default(),
                indices: Some(indices),
                material: Some(Index::new(mesh.material as u32)),
                mode: Checked::Valid(json::mesh::Mode::Triangles),
                targets: None,
            }],
            weights: None,
        });
        root.nodes.push(json::Node {
            mesh: Some(Index::new(root.meshes.len() as u32 - 1)),
            ..Default::default()
        });
        nodes.push(Index::new(root.nodes.len() as u32 - 1));
    }
    root.scenes.push(json::Scene {
        extensions: None,
        extras: Default::default(),
        name: None,
        nodes,
    });
    root.scene = Some(Index::new(0));

    root.buffer_views = buffers.views;
    root.accessors = buffers.accessors;
    let mut bytes = buffers.bytes;
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    let mut buffer = json::Buffer {
        byte_length: USize64(bytes.len() as u64),
        extensions: None,
        extras: Default::default(),
        name: None,
        uri: None,
    };
    if !binary {
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("mesh");
        let name = format!("{stem}.bin");
        fs::write(directory.join(&name), &bytes)?;
        buffer.uri = Some(name);
    }
    root.buffers.push(buffer);

    if !binary {
        let text = json::serialize::to_string_pretty(&root).map_err(std::io::Error::other)?;
        return fs::write(path, text);
    }
    // GLB: a header, the JSON padded with spaces, the buffer padded with zeros.
    let mut text = json::serialize::to_string(&root)
        .map_err(std::io::Error::other)?
        .into_bytes();
    while !text.len().is_multiple_of(4) {
        text.push(b' ');
    }
    let total = 12 + 8 + text.len() + 8 + bytes.len();
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(b"glTF");
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&(total as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(&text);
    out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bytes);
    fs::write(path, out)
}

/// A material, whose image is a file next to the mesh or a part of a buffer.
fn surface(path: &Path, material: &gltf::Material, blobs: &[Vec<u8>]) -> Surface {
    use gltf::image::Source;
    let pbr = material.pbr_metallic_roughness();
    let texture =
        pbr.base_color_texture()
            .and_then(|info| match info.texture().source().source() {
                Source::Uri { uri, .. } if uri.starts_with("data:") => {
                    tracing::warn!("images inside the JSON (data URIs) are not read");
                    None
                }
                Source::Uri { uri, .. } => Some(texture_file(path, &uri.replace("%20", " "))),
                Source::View { view, .. } => {
                    let bytes = blobs.get(view.buffer().index())?;
                    let bytes = bytes.get(view.offset()..view.offset() + view.length())?;
                    Some(TextureSource::Embedded(bytes.to_vec()))
                }
            });
    let [r, g, b, _] = pbr.base_color_factor();
    Surface {
        color: [r, g, b].map(|v| to_srgb(v.clamp(0.0, 1.0))),
        texture,
    }
}

pub(super) fn read(path: &Path, with_look: bool) -> Result<Polygons, String> {
    let document = gltf::Gltf::open(path).map_err(|e| e.to_string())?;
    let directory = path.parent().unwrap_or(Path::new("."));
    let mut blobs: Vec<Vec<u8>> = Vec::new();
    let mut embedded = document.blob.clone();
    for buffer in document.buffers() {
        blobs.push(match buffer.source() {
            gltf::buffer::Source::Bin => embedded
                .take()
                .ok_or("the file has a binary buffer but no binary chunk")?,
            gltf::buffer::Source::Uri(uri) => {
                if uri.starts_with("data:") {
                    return Err("buffers inside the JSON (data URIs) are not read".into());
                }
                fs::read(directory.join(uri.replace("%20", " ")))
                    .map_err(|e| format!("cannot read the buffer '{uri}': {e}"))?
            }
        });
    }
    let mut polygons = Polygons::default();
    if with_look {
        let materials = document.materials().map(|m| surface(path, &m, &blobs));
        polygons.look.materials = materials.collect();
        polygons.look.materials.push(Surface::default());
    }
    for mesh in document.meshes() {
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|buffer| blobs.get(buffer.index()).map(Vec::as_slice));
            let Some(positions) = reader.read_positions() else {
                continue;
            };
            let base = polygons.vertices.len();
            polygons.vertices.extend(positions);
            let count = polygons.vertices.len() - base;
            let indices: Vec<usize> = match reader.read_indices() {
                Some(indices) => indices.into_u32().map(|i| i as usize).collect(),
                None => (0..count).collect(),
            };
            if indices.iter().any(|&i| i >= count) {
                return Err("a primitive names a vertex that does not exist".into());
            }
            use gltf::mesh::Mode;
            let corners: Vec<[usize; 3]> = match primitive.mode() {
                Mode::Triangles => indices.as_chunks::<3>().0.to_vec(),
                Mode::TriangleStrip => (2..indices.len())
                    .map(|i| {
                        if i % 2 == 0 {
                            [indices[i - 2], indices[i - 1], indices[i]]
                        } else {
                            [indices[i - 1], indices[i - 2], indices[i]]
                        }
                    })
                    .collect(),
                Mode::TriangleFan => (2..indices.len())
                    .map(|i| [indices[0], indices[i - 1], indices[i]])
                    .collect(),
                // Points and lines are no faces.
                _ => continue,
            };
            if with_look {
                let look = &mut polygons.look;
                let material = primitive.material();
                let index = material.index().unwrap_or(look.materials.len() - 1);
                let faces = look.face_materials.len() + corners.len();
                look.face_materials.resize(faces, index as u32);
                let set = (material.pbr_metallic_roughness().base_color_texture())
                    .map_or(0, |texture| texture.tex_coord());
                let corner = |values: usize, before: usize, into: &mut Vec<u32>| {
                    into.extend(corners.iter().flatten().map(|&i| match i < values {
                        true => (before + i) as u32,
                        false => NONE,
                    }));
                };
                let before = look.uvs.len();
                if let Some(uvs) = reader.read_tex_coords(set) {
                    // From the top in glTF.
                    look.uvs.extend(uvs.into_f32().map(|[u, v]| [u, 1.0 - v]));
                }
                corner(look.uvs.len() - before, before, &mut look.corner_uvs);
                let before = look.colors.len();
                if let Some(colors) = reader.read_colors(0) {
                    let colors = colors
                        .into_rgb_f32()
                        .map(|c| c.map(|v| byte(to_srgb(v.clamp(0.0, 1.0)))));
                    look.colors.extend(colors);
                }
                corner(look.colors.len() - before, before, &mut look.corner_colors);
            }
            polygons.faces.extend(
                corners
                    .into_iter()
                    .map(|c| c.iter().map(|&i| base + i).collect()),
            );
        }
    }
    Ok(polygons)
}
