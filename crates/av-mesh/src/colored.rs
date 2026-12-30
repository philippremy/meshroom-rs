//! Meshes with their colours, for the 3D viewer: texture coordinates, colours of the points and
//! materials, which the programs that take a mesh do not need.

use std::path::{Path, PathBuf};

use crate::filtering::{ReadError, read_polygons};
use crate::formats::Polygons;
use crate::mesh::Mesh;

/// No texture coordinate, or no colour, at a corner.
pub const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, PartialEq)]
pub enum TextureSource {
    File(PathBuf),
    /// An image file inside the mesh file.
    Embedded(Vec<u8>),
}

/// What a material shows without light.
#[derive(Debug, Clone, PartialEq)]
pub struct Surface {
    /// In sRGB, from 0 to 1.
    pub color: [f32; 3],
    pub texture: Option<TextureSource>,
}

impl Default for Surface {
    fn default() -> Self {
        Self {
            color: [0.6; 3],
            texture: None,
        }
    }
}

/// The colours of `Polygons`. The corners are those of all faces, one face after the other.
#[derive(Debug, Default)]
pub(crate) struct Look {
    /// With the texture's origin at the bottom left, as OBJ has it.
    pub uvs: Vec<[f32; 2]>,
    pub corner_uvs: Vec<u32>,
    pub colors: Vec<[u8; 3]>,
    pub corner_colors: Vec<u32>,
    pub face_materials: Vec<u32>,
    pub materials: Vec<Surface>,
}

/// A mesh as `Mesh::read` gives it, and the colours of its triangles.
#[derive(Debug, Default)]
pub struct ColoredMesh {
    pub mesh: Mesh,
    /// With the texture's origin at the bottom left.
    pub uvs: Vec<[f32; 2]>,
    /// In sRGB.
    pub colors: Vec<[u8; 3]>,
    /// For each corner of a triangle, one of `uvs` or `NONE`.
    pub triangle_uvs: Vec<[u32; 3]>,
    /// For each corner of a triangle, one of `colors` or `NONE`.
    pub triangle_colors: Vec<[u32; 3]>,
    pub triangle_materials: Vec<u32>,
    pub materials: Vec<Surface>,
}

impl ColoredMesh {
    /// Reads a mesh in any of the formats of `Mesh::read`. A texture is only named, not opened.
    pub fn read(path: &Path) -> Result<Self, ReadError> {
        Ok(Self::from_polygons(read_polygons(path, true)?))
    }

    fn from_polygons(polygons: Polygons) -> Self {
        let Polygons {
            vertices,
            faces,
            look,
        } = polygons;
        let mesh = Mesh::from_polygons(&vertices, &faces);
        let mut colored = Self {
            uvs: look.uvs,
            colors: look.colors,
            materials: look.materials,
            ..Default::default()
        };
        // The triangles `Mesh::from_polygons` makes: without those that have a point twice.
        let at = |i: usize| vertices[i].map(|c| if c == 0.0 { 0 } else { c.to_bits() });
        let mut start = 0;
        for (index, face) in faces.iter().enumerate() {
            let of = |list: &[u32], k: usize| list.get(start + k).copied().unwrap_or(NONE);
            for k in 1..face.len() - 1 {
                let corners = [0, k, k + 1];
                let [a, b, c] = corners.map(|k| at(face[k]));
                if a == b || b == c || c == a {
                    continue;
                }
                (colored.triangle_uvs).push(corners.map(|k| of(&look.corner_uvs, k)));
                (colored.triangle_colors).push(corners.map(|k| of(&look.corner_colors, k)));
                let material = look.face_materials.get(index).copied().unwrap_or(0);
                colored.triangle_materials.push(material);
            }
            start += face.len();
        }
        assert_eq!(colored.triangle_uvs.len(), mesh.triangles.len());
        colored.mesh = mesh;
        colored
    }

    /// Whether the file says more than one colour for all: a texture, colours of the points, or
    /// materials that differ.
    pub fn has_colors(&self) -> bool {
        !self.colors.is_empty()
            || self.materials.iter().any(|m| m.texture.is_some())
            || self.materials.windows(2).any(|m| m[0].color != m[1].color)
    }
}

/// Where a mesh file's texture is: relative to the mesh as named, or else next to it, as for
/// the absolute paths of another computer.
pub(crate) fn texture_file(mesh: &Path, name: &str) -> TextureSource {
    let directory = mesh.parent().unwrap_or(Path::new("."));
    let name = name.replace('\\', "/");
    let named = directory.join(&name);
    if !named.exists()
        && let Some(last) = name.rsplit('/').next()
        && directory.join(last).exists()
    {
        return TextureSource::File(directory.join(last));
    }
    TextureSource::File(named)
}

/// The materials of an MTL file, in its order.
pub(crate) fn read_mtl(path: &Path) -> std::io::Result<Vec<(String, Surface)>> {
    let bytes = std::fs::read(path)?;
    let mut materials: Vec<(String, Surface)> = Vec::new();
    for line in String::from_utf8_lossy(&bytes).lines() {
        let line = line.trim();
        let (key, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let rest = rest.trim();
        if key == "newmtl" {
            materials.push((rest.to_owned(), Surface::default()));
        }
        let Some((_, surface)) = materials.last_mut() else {
            continue;
        };
        match key {
            "Kd" => {
                let values: Vec<f32> = rest
                    .split_whitespace()
                    .map_while(|w| w.parse().ok())
                    .collect();
                if let [r, g, b, ..] = values[..] {
                    surface.color = [r, g, b];
                }
            }
            "map_Kd" => {
                // Options come before the name, which may have spaces if there are none.
                let name = match rest.starts_with('-') {
                    true => rest.split_whitespace().last().unwrap_or(rest),
                    false => rest,
                };
                if !name.is_empty() {
                    surface.texture = Some(texture_file(path, name));
                }
            }
            _ => {}
        }
    }
    Ok(materials)
}

pub(crate) fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
#[path = "../tests/unit/colored.rs"]
mod tests;
