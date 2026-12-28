//! Meshes with their colours, for the 3D viewer: texture coordinates, colours of the points and
//! materials, which the programs that take a mesh do not need.

use std::path::{Path, PathBuf};

use crate::filtering::{ReadError, read_polygons};
use crate::formats::Polygons;
use crate::mesher::Mesh;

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

/// A linear value in sRGB, both from 0 to 1.
pub(crate) fn to_srgb(v: f32) -> f32 {
    let v = v.clamp(0.0, 1.0);
    if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

pub(crate) fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use nalgebra::{Vector2, Vector3};

    use super::*;
    use crate::{Material, MeshFormat, TexturedMesh, WriteOptions};

    fn directory(name: &str) -> PathBuf {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../tmp/test-colored")
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_format_gives_back_textures_and_coordinates() {
        let dir = directory("formats");
        let names = ["texture_1001.png", "texture_1002.png"].map(str::to_owned);
        for name in &names {
            std::fs::write(dir.join(name), format!("not a picture: {name}")).unwrap();
        }
        let mesh = TexturedMesh {
            mesh: Mesh {
                points: vec![
                    Vector3::new(0.0, 0.0, 0.0),
                    Vector3::new(1.0, 0.0, 0.0),
                    Vector3::new(0.0, 2.0, 0.0),
                    Vector3::new(0.0, 0.0, 3.5),
                ],
                triangles: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]],
            },
            uvs: vec![
                Vector2::new(0.0, 0.25),
                Vector2::new(1.0, 0.0),
                Vector2::new(0.0, 1.0),
                Vector2::new(0.5, 0.5),
            ],
            triangle_uvs: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]],
            triangle_atlas: vec![0, 0, 1, 1],
            atlas_count: 2,
        };
        for format in [
            MeshFormat::Obj,
            MeshFormat::Gltf,
            MeshFormat::Glb,
            MeshFormat::Fbx,
        ] {
            let options = WriteOptions::default();
            mesh.write(&dir, "t", format, &Material::default(), &names, options)
                .unwrap();
            let again = ColoredMesh::read(&dir.join(format!("t.{format}"))).unwrap();
            assert!(again.has_colors(), "{format}");
            assert_eq!(again.mesh.triangles.len(), 4, "{format}");
            for t in 0..4 {
                let point = |k: usize| again.mesh.points[again.mesh.triangles[t][k] as usize];
                let uv = |k: usize| again.uvs[again.triangle_uvs[t][k] as usize];
                for k in 0..3 {
                    let was = mesh.triangle_uvs[t][k] as usize;
                    assert_eq!(
                        point(k),
                        mesh.mesh.points[mesh.mesh.triangles[t][k] as usize]
                    );
                    let expected = [mesh.uvs[was].x as f32, mesh.uvs[was].y as f32];
                    assert_eq!(uv(k), expected, "{format}");
                }
                let name = &names[mesh.triangle_atlas[t] as usize];
                let material = &again.materials[again.triangle_materials[t] as usize];
                let expected = match format {
                    MeshFormat::Glb => {
                        TextureSource::Embedded(format!("not a picture: {name}").into_bytes())
                    }
                    _ => TextureSource::File(dir.join(name)),
                };
                assert_eq!(material.texture.as_ref(), Some(&expected), "{format}");
            }
        }
    }

    #[test]
    fn colors_of_points() {
        let dir = directory("points");
        let obj = "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\nv 0 1 0 0 0 1\nf 1 2 3\n";
        std::fs::write(dir.join("c.obj"), obj).unwrap();
        let ply = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\n\
            property float y\nproperty float z\nproperty uchar red\nproperty uchar green\n\
            property uchar blue\nelement face 1\nproperty list uchar int vertex_indices\n\
            end_header\n0 0 0 255 0 0\n1 0 0 0 255 0\n0 1 0 0 0 255\n3 0 1 2\n";
        std::fs::write(dir.join("c.ply"), ply).unwrap();
        for file in ["c.obj", "c.ply"] {
            let mesh = ColoredMesh::read(&dir.join(file)).unwrap();
            assert!(mesh.has_colors());
            let colors = mesh.triangle_colors[0].map(|c| mesh.colors[c as usize]);
            assert_eq!(colors, [[255, 0, 0], [0, 255, 0], [0, 0, 255]], "{file}");
        }
    }

    #[test]
    fn triangles_dropped_and_polygons_split_keep_their_coordinates() {
        let dir = directory("dropped");
        // A triangle with a point twice, then a square, then a triangle with no coordinates.
        let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n\
            f 1/1 1/2 2/3\nusemtl b\nf 1/-4 2/-3 3/-2 4/-1\nf 1 2 3\n";
        std::fs::write(dir.join("d.obj"), obj).unwrap();
        let mesh = ColoredMesh::read(&dir.join("d.obj")).unwrap();
        assert_eq!(mesh.triangle_uvs, [[0, 1, 2], [0, 2, 3], [NONE; 3]]);
        assert_eq!(mesh.triangle_materials, [1, 1, 1]);
        assert!(!mesh.has_colors());
    }

    #[test]
    fn mtl_options_and_names_with_spaces() {
        let dir = directory("mtl");
        let text = "newmtl a\nKd 1 0.5 0\nmap_Kd my texture.png\n\nnewmtl b\n\
            map_Kd -s 1 1 1 C:\\elsewhere\\b.png\n";
        std::fs::write(dir.join("m.mtl"), text).unwrap();
        std::fs::write(dir.join("b.png"), "").unwrap();
        let materials = read_mtl(&dir.join("m.mtl")).unwrap();
        assert_eq!(materials[0].1.color, [1.0, 0.5, 0.0]);
        let texture = |i: usize| materials[i].1.texture.clone().unwrap();
        assert_eq!(texture(0), TextureSource::File(dir.join("my texture.png")));
        assert_eq!(texture(1), TextureSource::File(dir.join("b.png")));
    }
}
