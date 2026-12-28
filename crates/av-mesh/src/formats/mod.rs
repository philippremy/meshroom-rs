//! The mesh file formats other than OBJ: STL, PLY, glTF, GLB and FBX.
//!
//! Upstream hands every mesh it saves to Assimp, as a scene of meshes and materials, and Assimp
//! writes the format the file's extension names. `Scene` is that scene here and each module
//! writes it in one format. Reading goes the other way: each module gives the polygons of the
//! file, and `Mesh::from_polygons` makes the triangles of them as Assimp's post-processing does.
//!
//! STL and PLY are written in binary, where Assimp writes text: a text STL of a mesh of seven
//! million triangles is more than a gigabyte. `WriteOptions::ascii` turns text on.

use std::io;
use std::path::Path;

use crate::colored::Look;
use crate::mesher::Mesh;
use crate::textured::{Material, TexturedMesh, format_g9};

mod fbx;
mod gltf;
mod ply;
mod stl;

av_core::named_enum! {
    /// A mesh file format, as upstream's `--outputMeshFileType` names them.
    MeshFormat as "mesh file type" {
        Obj = "obj",
        Fbx = "fbx",
        Gltf = "gltf",
        Glb = "glb",
        Stl = "stl",
        Ply = "ply",
    }
}

impl MeshFormat {
    /// The format a file's extension names.
    pub fn of_path(path: &Path) -> Option<Self> {
        path.extension()?.to_str()?.parse().ok()
    }
}

/// The colours, and the colour texture, of a material.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneMaterial {
    pub name: String,
    pub diffuse: [f32; 3],
    pub ambient: [f32; 3],
    pub specular: [f32; 3],
    pub shininess: f32,
    /// The file name of the colour texture, relative to the mesh file.
    pub diffuse_texture: Option<String>,
}

impl SceneMaterial {
    fn new(name: &str, material: &Material, texture: Option<String>) -> Self {
        Self {
            name: name.to_string(),
            diffuse: material.diffuse,
            ambient: material.ambient,
            specular: material.specular,
            shininess: material.shininess,
            diffuse_texture: texture,
        }
    }
}

/// A triangle mesh whose points have their texture coordinates, as Assimp wants it: a point
/// that has two texture coordinates is two points.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneMesh {
    pub positions: Vec<[f32; 3]>,
    /// One for each position, or none at all.
    pub uvs: Vec<[f32; 2]>,
    pub triangles: Vec<[u32; 3]>,
    pub material: usize,
}

/// Meshes and the materials they refer to.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    pub meshes: Vec<SceneMesh>,
    pub materials: Vec<SceneMaterial>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct WriteOptions {
    /// Text instead of binary, for STL and PLY. Assimp writes text.
    pub ascii: bool,
}

impl Mesh {
    /// The scene upstream's `Mesh::save` gives Assimp: one mesh, one default material, and the
    /// points turned into Assimp's frame, `(x, -y, -z)` in single precision.
    pub fn to_scene(&self) -> Scene {
        Scene {
            meshes: vec![SceneMesh {
                positions: self
                    .points
                    .iter()
                    .map(|p| [p.x as f32, -p.y as f32, -p.z as f32])
                    .collect(),
                uvs: Vec::new(),
                triangles: self.triangles.clone(),
                material: 0,
            }],
            materials: vec![SceneMaterial::new("material", &Material::default(), None)],
        }
    }

    /// Writes the mesh in `format`; OBJ is the writer of `write_obj`.
    pub fn write(&self, path: &Path, format: MeshFormat, options: WriteOptions) -> io::Result<()> {
        match format {
            MeshFormat::Obj => self.write_obj(path),
            _ => write_scene(path, format, &self.to_scene(), options),
        }
    }
}

impl TexturedMesh {
    /// The scene upstream's `Texturing::saveAs` gives Assimp: a mesh and a material for each
    /// atlas. `textures` is the file name of each atlas's colour texture. A point is as many
    /// points as it has texture coordinates in an atlas, numbered by (point, coordinate).
    pub fn to_scene(&self, material: &Material, textures: &[String]) -> Scene {
        let mut scene = Scene::default();
        for (atlas, triangles) in self.atlases().iter().enumerate() {
            let mut pairs: Vec<(u32, u32)> = triangles
                .iter()
                .flat_map(|&t| {
                    let (points, uvs) = (
                        self.mesh.triangles[t as usize],
                        self.triangle_uvs[t as usize],
                    );
                    (0..3).map(move |k| (points[k], uvs[k]))
                })
                .collect();
            pairs.sort_unstable();
            pairs.dedup();
            let mut mesh = SceneMesh {
                material: atlas,
                ..Default::default()
            };
            for &(point, uv) in &pairs {
                let p = self.mesh.points[point as usize];
                mesh.positions.push([p.x as f32, -p.y as f32, -p.z as f32]);
                let uv = self.uvs[uv as usize];
                mesh.uvs.push([uv.x as f32, uv.y as f32]);
            }
            for &t in triangles {
                let (points, uvs) = (
                    self.mesh.triangles[t as usize],
                    self.triangle_uvs[t as usize],
                );
                let local = |k: usize| {
                    pairs
                        .binary_search(&(points[k], uvs[k]))
                        .expect("every pair was collected") as u32
                };
                mesh.triangles.push([local(0), local(1), local(2)]);
            }
            scene.meshes.push(mesh);
            scene.materials.push(SceneMaterial::new(
                &format!("material_{}", crate::textured::texture_id(atlas)),
                material,
                textures.get(atlas).cloned(),
            ));
        }
        scene
    }

    /// Writes the mesh and its materials in `format`, as `<basename>.<format>` in `directory`;
    /// OBJ also writes its material file.
    pub fn write(
        &self,
        directory: &Path,
        basename: &str,
        format: MeshFormat,
        material: &Material,
        textures: &[String],
        options: WriteOptions,
    ) -> io::Result<()> {
        if format == MeshFormat::Obj {
            return self.write_obj(directory, basename, material, textures);
        }
        if self.atlases().is_empty() {
            return Err(io::Error::other(
                "No texture atlases available. Cannot save mesh.",
            ));
        }
        let path = directory.join(format!("{basename}.{format}"));
        write_scene(&path, format, &self.to_scene(material, textures), options)
    }
}

/// Writes `scene` in `format`. OBJ is not written from a scene: see `Mesh::write`.
pub fn write_scene(
    path: &Path,
    format: MeshFormat,
    scene: &Scene,
    options: WriteOptions,
) -> io::Result<()> {
    match format {
        MeshFormat::Obj => Err(io::Error::other("an OBJ file is not written from a scene")),
        MeshFormat::Stl => stl::write(path, scene, options),
        MeshFormat::Ply => ply::write(path, scene, options),
        MeshFormat::Gltf => gltf::write(path, scene, false),
        MeshFormat::Glb => gltf::write(path, scene, true),
        MeshFormat::Fbx => fbx::write(path, scene),
    }
}

/// The polygons of a mesh file: its points, for each face the points it joins, and their
/// colours.
#[derive(Debug, Default)]
pub(crate) struct Polygons {
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<Vec<usize>>,
    pub look: Look,
}

/// Reads the polygons of a file in a format other than OBJ.
pub(crate) fn read_polygons(
    path: &Path,
    format: MeshFormat,
    with_look: bool,
) -> Result<Polygons, String> {
    match format {
        MeshFormat::Obj => Err("an OBJ file is read by its own reader".into()),
        MeshFormat::Stl => stl::read(path),
        MeshFormat::Ply => ply::read(path, with_look),
        MeshFormat::Gltf | MeshFormat::Glb => gltf::read(path, with_look),
        MeshFormat::Fbx => fbx::read(path, with_look),
    }
}

/// The unit normal of a triangle, as Assimp's `GenFaceNormals` makes it: from the cross product
/// of the first two edges, and zero if the triangle has no area.
pub(crate) fn face_normal(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f32; 3] {
    let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        e1[1] * e2[2] - e1[2] * e2[1],
        e1[2] * e2[0] - e1[0] * e2[2],
        e1[0] * e2[1] - e1[1] * e2[0],
    ];
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length == 0.0 {
        [0.0; 3]
    } else {
        n.map(|v| v / length)
    }
}

/// A number as C++'s `ostream` with nine significant digits writes it.
pub(crate) fn text_number(value: f32) -> String {
    format_g9(value)
}

#[cfg(test)]
mod tests {
    use nalgebra::Vector3;

    use super::*;

    fn tetrahedron() -> Mesh {
        Mesh {
            points: vec![
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(1.0, 0.0, 0.0),
                Vector3::new(0.0, 2.0, 0.0),
                Vector3::new(0.0, 0.0, 3.5),
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]],
        }
    }

    fn directory(name: &str) -> std::path::PathBuf {
        let dir = std::env::current_dir()
            .unwrap()
            .join("../../tmp/test-formats")
            .join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn every_format_reads_what_it_wrote() {
        let dir = directory("round-trip");
        let mesh = tetrahedron();
        for format in MeshFormat::ALL {
            for ascii in [false, true] {
                let path = dir.join(format!("m{ascii}.{format}"));
                mesh.write(&path, *format, WriteOptions { ascii }).unwrap();
                let again = Mesh::read(&path).unwrap();
                assert_eq!(again.points, mesh.points, "{format} ascii={ascii}");
                assert_eq!(again.triangles, mesh.triangles, "{format} ascii={ascii}");
            }
        }
    }

    #[test]
    fn a_textured_mesh_has_a_mesh_and_a_material_for_each_atlas() {
        let mesh = TexturedMesh {
            mesh: tetrahedron(),
            uvs: vec![
                nalgebra::Vector2::new(0.0, 0.0),
                nalgebra::Vector2::new(1.0, 0.0),
                nalgebra::Vector2::new(0.0, 1.0),
                nalgebra::Vector2::new(0.5, 0.5),
            ],
            triangle_uvs: vec![[0, 1, 2], [0, 2, 3], [0, 3, 1], [1, 3, 2]],
            triangle_atlas: vec![0, 0, 1, 1],
            atlas_count: 2,
        };
        let names = vec![
            "texture_1001.png".to_string(),
            "texture_1002.png".to_string(),
        ];
        let scene = mesh.to_scene(&Material::default(), &names);
        assert_eq!(scene.meshes.len(), 2);
        assert_eq!(scene.materials[1].name, "material_1002");
        assert_eq!(scene.meshes[0].triangles.len(), 2);
        assert_eq!(scene.meshes[0].uvs.len(), scene.meshes[0].positions.len());
        let dir = directory("textured");
        for format in [
            MeshFormat::Gltf,
            MeshFormat::Glb,
            MeshFormat::Fbx,
            MeshFormat::Ply,
        ] {
            mesh.write(
                &dir,
                "t",
                format,
                &Material::default(),
                &names,
                WriteOptions::default(),
            )
            .unwrap();
            let again = Mesh::read(&dir.join(format!("t.{format}"))).unwrap();
            assert_eq!(again.triangles.len(), 4, "{format}");
        }
    }
}
