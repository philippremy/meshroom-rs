//! PLY: written by hand, as Assimp lays it out, and read through `ply-rs-bw`.
//!
//! The vertices of all meshes come first and then the faces, whose indices go on from mesh to
//! mesh. Texture coordinates are `s` and `t` (Assimp declares them as colours by mistake, which
//! no reader takes for texture coordinates).

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use ply_rs_bw::parser::Parser;
use ply_rs_bw::ply::{DefaultElement, Property};

use crate::colored::{Look, Surface, byte, texture_file};

use super::{Polygons, Scene, WriteOptions, text_number};

pub(super) fn write(path: &Path, scene: &Scene, options: WriteOptions) -> io::Result<()> {
    let vertices: usize = scene.meshes.iter().map(|m| m.positions.len()).sum();
    let faces: usize = scene.meshes.iter().map(|m| m.triangles.len()).sum();
    let uvs = scene.meshes.iter().any(|m| !m.uvs.is_empty());
    let mut file = BufWriter::new(File::create(path)?);
    writeln!(file, "ply")?;
    if options.ascii {
        writeln!(file, "format ascii 1.0")?;
    } else {
        writeln!(file, "format binary_little_endian 1.0")?;
    }
    writeln!(file, "comment Created by AliceVision (Rust)")?;
    for material in &scene.materials {
        if let Some(texture) = &material.diffuse_texture {
            writeln!(file, "comment TextureFile {texture}")?;
        }
    }
    writeln!(file, "element vertex {vertices}")?;
    for name in ["x", "y", "z"] {
        writeln!(file, "property float {name}")?;
    }
    if uvs {
        writeln!(file, "property float s\nproperty float t")?;
    }
    writeln!(file, "element face {faces}")?;
    writeln!(file, "property list uchar int vertex_index")?;
    writeln!(file, "end_header")?;

    for mesh in &scene.meshes {
        for (i, p) in mesh.positions.iter().enumerate() {
            // A mesh without texture coordinates in a scene that has some gets -1, as Assimp's.
            let uv = if uvs {
                Some(mesh.uvs.get(i).copied().unwrap_or([-1.0, -1.0]))
            } else {
                None
            };
            if options.ascii {
                write!(
                    file,
                    "{} {} {}",
                    text_number(p[0]),
                    text_number(p[1]),
                    text_number(p[2])
                )?;
                if let Some(uv) = uv {
                    write!(file, " {} {}", text_number(uv[0]), text_number(uv[1]))?;
                }
                writeln!(file)?;
            } else {
                for v in p {
                    file.write_all(&v.to_le_bytes())?;
                }
                for v in uv.iter().flatten() {
                    file.write_all(&v.to_le_bytes())?;
                }
            }
        }
    }
    let mut offset = 0u32;
    for mesh in &scene.meshes {
        for t in &mesh.triangles {
            let t = t.map(|i| i + offset);
            if options.ascii {
                writeln!(file, "3 {} {} {}", t[0], t[1], t[2])?;
            } else {
                file.write_all(&[3u8])?;
                for i in t {
                    file.write_all(&(i as i32).to_le_bytes())?;
                }
            }
        }
        offset += mesh.positions.len() as u32;
    }
    file.flush()
}

fn number(property: &Property) -> Option<f64> {
    Some(match property {
        Property::Char(v) => f64::from(*v),
        Property::UChar(v) => f64::from(*v),
        Property::Short(v) => f64::from(*v),
        Property::UShort(v) => f64::from(*v),
        Property::Int(v) => f64::from(*v),
        Property::UInt(v) => f64::from(*v),
        Property::Float(v) => f64::from(*v),
        Property::Double(v) => *v,
        _ => return None,
    })
}

/// A vertex's colour: bytes, or numbers from 0 to 1.
fn color(element: &DefaultElement) -> Option<[u8; 3]> {
    let channel = |name: &str| match element.get(name)? {
        Property::UChar(v) => Some(*v),
        Property::Float(v) => Some(byte(*v)),
        Property::Double(v) => Some(byte(*v as f32)),
        _ => None,
    };
    Some([channel("red")?, channel("green")?, channel("blue")?])
}

fn indices(property: &Property) -> Option<Vec<usize>> {
    let list: Vec<i64> = match property {
        Property::ListChar(v) => v.iter().map(|&i| i64::from(i)).collect(),
        Property::ListUChar(v) => v.iter().map(|&i| i64::from(i)).collect(),
        Property::ListShort(v) => v.iter().map(|&i| i64::from(i)).collect(),
        Property::ListUShort(v) => v.iter().map(|&i| i64::from(i)).collect(),
        Property::ListInt(v) => v.iter().map(|&i| i64::from(i)).collect(),
        Property::ListUInt(v) => v.iter().map(|&i| i64::from(i)).collect(),
        _ => return None,
    };
    list.into_iter()
        .map(|i| usize::try_from(i).ok())
        .collect::<Option<Vec<_>>>()
}

pub(super) fn read(path: &Path, with_look: bool) -> Result<Polygons, String> {
    let mut file = io::BufReader::new(File::open(path).map_err(|e| e.to_string())?);
    let ply = Parser::<DefaultElement>::new()
        .read_ply(&mut file)
        .map_err(|e| e.to_string())?;
    let vertex = ply.payload.get("vertex").ok_or("it has no vertices")?;
    let mut vertices = Vec::with_capacity(vertex.len());
    for element in vertex {
        let mut v = [0.0f32; 3];
        for (slot, name) in v.iter_mut().zip(["x", "y", "z"]) {
            let value = element
                .get(name)
                .and_then(number)
                .ok_or_else(|| format!("a vertex has no '{name}'"))?;
            *slot = value as f32;
        }
        vertices.push(v);
    }
    let mut faces = Vec::new();
    for element in ply.payload.get("face").map(Vec::as_slice).unwrap_or(&[]) {
        let list = element
            .get("vertex_indices")
            .or_else(|| element.get("vertex_index"))
            .and_then(indices)
            .ok_or("a face has no list of vertex indices")?;
        if list.iter().any(|&i| i >= vertices.len()) {
            return Err("a face names a vertex that does not exist".into());
        }
        if list.len() >= 3 {
            faces.push(list);
        }
    }
    let mut look = Look::default();
    if with_look {
        let pair = |element: &DefaultElement, names: [&str; 2]| {
            let [u, v] = names.map(|n| element.get(n).and_then(number));
            Some([u? as f32, v? as f32])
        };
        let names = [["s", "t"], ["u", "v"], ["texture_u", "texture_v"]];
        look.uvs = vertex
            .iter()
            .map_while(|e| names.iter().find_map(|n| pair(e, *n)))
            .collect();
        look.colors = vertex.iter().map_while(color).collect();
        let corners = || faces.iter().flatten().map(|&i| i as u32);
        if look.uvs.len() == vertices.len() {
            look.corner_uvs = corners().collect();
        }
        if look.colors.len() == vertices.len() {
            look.corner_colors = corners().collect();
        }
        // Nothing says which face has which texture, so only one can be shown.
        let textures: Vec<&str> = (ply.header.comments.iter())
            .filter_map(|c| c.trim().strip_prefix("TextureFile "))
            .collect();
        let texture = match textures[..] {
            [name] if !look.corner_uvs.is_empty() => Some(texture_file(path, name.trim())),
            _ => None,
        };
        look.materials = vec![Surface {
            texture,
            ..Default::default()
        }];
    }
    Ok(Polygons {
        vertices,
        faces,
        look,
    })
}
