//! A mesh with texture coordinates, split into atlases, and its OBJ + MTL files as Assimp's
//! exporter writes them: upstream's `Texturing::saveAs` and `Material`.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, Write};
use std::path::Path;

use av_core::format_g;
use nalgebra::Vector2;

use crate::mesh::Mesh;

/// A number as C++'s `ostream` prints a float with precision 9 (`%.9g`): nine significant
/// digits, no trailing zeros, and the exponent form only below 1e-4 or from 1e9.
pub fn format_g9(value: f32) -> String {
    format_g(f64::from(value), 9)
}

/// The colours of the material every atlas has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    pub diffuse: [f32; 3],
    pub ambient: [f32; 3],
    pub specular: [f32; 3],
    pub shininess: f32,
}

impl Default for Material {
    fn default() -> Self {
        Self {
            diffuse: [0.6; 3],
            ambient: [0.1; 3],
            specular: [0.0; 3],
            shininess: 0.0,
        }
    }
}

/// The part of a texture's name that tells the atlas: UDIM tiles start at 1001.
pub fn texture_id(atlas: usize) -> String {
    (1001 + atlas).to_string()
}

/// A mesh whose triangles each have texture coordinates and belong to one atlas.
#[derive(Debug, Clone, Default)]
pub struct TexturedMesh {
    pub mesh: Mesh,
    pub uvs: Vec<Vector2<f64>>,
    /// For each triangle, the texture coordinates of its three corners.
    pub triangle_uvs: Vec<[u32; 3]>,
    /// For each triangle, the atlas it is in, or -1 if it is in none and is not written.
    pub triangle_atlas: Vec<i32>,
    /// How many atlases there are, each with a material of its own.
    pub atlas_count: usize,
}

/// A position or texture coordinate as a key: positive and negative zero are one value.
fn key(values: [f32; 3]) -> [u32; 3] {
    values.map(|v| if v == 0.0 { 0 } else { v.to_bits() })
}

impl TexturedMesh {
    /// For each atlas, its triangles by index (upstream's `updateAtlases`).
    pub fn atlases(&self) -> Vec<Vec<u32>> {
        let mut atlases = vec![Vec::new(); self.atlas_count];
        for (t, &a) in self.triangle_atlas.iter().enumerate() {
            if a >= 0 {
                atlases[a as usize].push(t as u32);
            }
        }
        atlases
    }

    /// Writes `<basename>.obj` and `<basename>.mtl` in `directory`. `textures` is the file name
    /// of each atlas's colour texture. Points are numbered by first use in the faces, as
    /// Assimp's exporter does, and a point has as many copies as it has distinct texture
    /// coordinates in an atlas.
    pub fn write_obj(
        &self,
        directory: &Path,
        basename: &str,
        material: &Material,
        textures: &[String],
    ) -> io::Result<()> {
        let atlas_triangles = self.atlases();
        if atlas_triangles.is_empty() {
            return Err(io::Error::other(
                "No texture atlases available. Cannot save mesh.",
            ));
        }
        let obj_path = directory.join(format!("{basename}.obj"));
        let mtl_path = directory.join(format!("{basename}.mtl"));
        let header = "# File produced by AliceVision (Rust)\n\n";

        // Each atlas is a mesh of its own: its points are the distinct (point, texture
        // coordinate) pairs, by point.
        let mut positions: Vec<[f32; 3]> = Vec::new();
        let mut position_index: HashMap<([u32; 3], usize), usize> = HashMap::new();
        let mut coordinates: Vec<[f32; 3]> = Vec::new();
        let mut coordinate_index: HashMap<[u32; 3], usize> = HashMap::new();
        let mut meshes: Vec<Vec<[(usize, usize); 3]>> = Vec::with_capacity(atlas_triangles.len());
        for atlas in &atlas_triangles {
            let pairs: BTreeSet<(u32, u32)> = atlas
                .iter()
                .flat_map(|&t| {
                    let (points, uvs) = (
                        self.mesh.triangles[t as usize],
                        self.triangle_uvs[t as usize],
                    );
                    (0..3).map(move |k| (points[k], uvs[k]))
                })
                .collect();
            let local: HashMap<(u32, u32), usize> =
                pairs.iter().enumerate().map(|(i, &p)| (p, i)).collect();
            let mut faces = Vec::with_capacity(atlas.len());
            for &t in atlas {
                let (points, uvs) = (
                    self.mesh.triangles[t as usize],
                    self.triangle_uvs[t as usize],
                );
                let mut face = [(0, 0); 3];
                for k in 0..3 {
                    let at = local[&(points[k], uvs[k])];
                    let p = self.mesh.points[points[k] as usize];
                    let position = [p.x as f32, -p.y as f32, -p.z as f32];
                    let next = positions.len();
                    let vp = *position_index
                        .entry((key(position), at))
                        .or_insert_with(|| {
                            positions.push(position);
                            next
                        });
                    let uv = self.uvs[uvs[k] as usize];
                    let coordinate = [uv.x as f32, uv.y as f32, 0.0];
                    let next = coordinates.len();
                    let vt = *coordinate_index.entry(key(coordinate)).or_insert_with(|| {
                        coordinates.push(coordinate);
                        next
                    });
                    face[k] = (vp, vt);
                }
                faces.push(face);
            }
            meshes.push(faces);
        }

        let mut obj = io::BufWriter::new(std::fs::File::create(&obj_path)?);
        write!(obj, "{header}")?;
        writeln!(obj, "mtllib {basename}.mtl\n")?;
        writeln!(obj, "# {} vertex positions", positions.len())?;
        for p in &positions {
            writeln!(
                obj,
                "v {} {} {}",
                format_g9(p[0]),
                format_g9(p[1]),
                format_g9(p[2])
            )?;
        }
        writeln!(obj, "\n# {} UV coordinates", coordinates.len())?;
        for c in &coordinates {
            writeln!(
                obj,
                "vt {} {} {}",
                format_g9(c[0]),
                format_g9(c[1]),
                format_g9(c[2])
            )?;
        }
        writeln!(obj, "\n# 0 vertex normals\n")?;
        for (atlas, faces) in meshes.iter().enumerate() {
            writeln!(obj, "# Mesh '' with {} faces", faces.len())?;
            writeln!(obj, "usemtl material_{}", texture_id(atlas))?;
            for face in faces {
                writeln!(
                    obj,
                    "f  {}/{} {}/{} {}/{}",
                    face[0].0 + 1,
                    face[0].1 + 1,
                    face[1].0 + 1,
                    face[1].1 + 1,
                    face[2].0 + 1,
                    face[2].1 + 1
                )?;
            }
            writeln!(obj)?;
        }
        obj.flush()?;

        let mut mtl = io::BufWriter::new(std::fs::File::create(&mtl_path)?);
        write!(mtl, "{header}")?;
        let colour = |c: [f32; 3]| c.map(format_g9).join(" ");
        for atlas in 0..atlas_triangles.len() {
            writeln!(mtl, "newmtl material_{}", texture_id(atlas))?;
            writeln!(mtl, "Kd {}", colour(material.diffuse))?;
            writeln!(mtl, "Ka {}", colour(material.ambient))?;
            writeln!(mtl, "Ks {}", colour(material.specular))?;
            let mut illum = 1;
            if material.shininess != 0.0 {
                writeln!(mtl, "Ns {}", format_g9(material.shininess))?;
                illum = 2;
            }
            writeln!(mtl, "illum {illum}")?;
            if let Some(texture) = textures.get(atlas) {
                writeln!(mtl, "map_Kd {texture}")?;
            }
            writeln!(mtl)?;
        }
        mtl.flush()
    }
}

#[cfg(test)]
#[path = "../tests/unit/textured.rs"]
mod tests;
