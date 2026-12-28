//! What the 3D viewer shows of a file, made ready for the GPU: the points and cameras of an
//! SfMData, or the triangles of a mesh.

use std::{collections::HashMap, path::Path};

use av_mesh::{ColoredMesh, TextureSource};
use av_sfmdata::{Pose, SfmData};
use nalgebra::{Matrix3, Vector3};

/// Position and RGBA8 colour, as the shaders read them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vertex {
    pub position: [f32; 3],
    pub color: [u8; 4],
}

/// A camera drawn as a pyramid: its position and the corners of its picture.
#[derive(Clone, Debug)]
pub struct Camera {
    pub view_id: i64,
    pub apex: [f32; 3],
    pub corners: [[f32; 3]; 4],
}

impl Camera {
    /// Its picture this many times as far from its position.
    pub fn scaled(&self, scale: f32) -> Camera {
        let apex = self.apex;
        let corners = self
            .corners
            .map(|c| [0, 1, 2].map(|i| apex[i] + (c[i] - apex[i]) * scale));
        Camera {
            view_id: self.view_id,
            apex,
            corners,
        }
    }

    /// Its lines, two vertices each.
    pub fn lines(&self, color: [u8; 4]) -> [Vertex; 16] {
        let at = |position| Vertex { position, color };
        let c = self.corners;
        let ends = [
            self.apex, c[0], self.apex, c[1], self.apex, c[2], self.apex, c[3], c[0], c[1], c[1],
            c[2], c[2], c[3], c[3], c[0],
        ];
        ends.map(at)
    }
}

pub struct Scene {
    pub points: Vec<Vertex>,
    pub cameras: Vec<Camera>,
    pub center: [f32; 3],
    /// Holds most of the points.
    pub radius: f32,
}

/// A mesh's corner: its position and its normal, packed as `Snorm8x4`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeshVertex {
    pub position: [f32; 3],
    pub normal: [i8; 4],
}

/// The colour at a mesh's corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LookVertex {
    /// With the texture's origin at the top left.
    pub uv: [f32; 2],
    pub color: [u8; 3],
    /// Whether light falls on it: on plain colours, to see the shape. Photos have theirs.
    pub lit: bool,
}

pub struct MeshScene {
    pub vertices: Vec<MeshVertex>,
    /// One for each vertex, or none if the mesh has no colours.
    pub looks: Vec<LookVertex>,
    /// The triangles of each material.
    pub parts: Vec<Vec<[u32; 3]>>,
    pub textures: Vec<Option<TextureSource>>,
    /// Those of the file; a point is a vertex for each colour or texture coordinate it has.
    pub point_count: usize,
    pub center: [f32; 3],
    pub radius: f32,
}

/// What a file holds for the viewer.
pub enum Content {
    Sfm(Scene),
    Mesh(MeshScene),
}

impl Content {
    pub fn extent(&self) -> ([f32; 3], f32) {
        match self {
            Content::Sfm(scene) => (scene.center, scene.radius),
            Content::Mesh(mesh) => (mesh.center, mesh.radius),
        }
    }
}

/// The extensions of the mesh files the viewer reads; `ply` is a mesh when it has faces.
pub const MESH_EXTENSIONS: [&str; 6] = ["obj", "fbx", "gltf", "glb", "stl", "ply"];

/// AliceVision's cameras look along +z with y down; the viewer has y up.
fn up(p: Vector3<f64>) -> [f32; 3] {
    [p.x as f32, -p.y as f32, -p.z as f32]
}

/// Reads a file: a mesh by its extension, else an SfMData. A PLY file is a mesh when it has
/// triangles, and else the points of an SfMData.
pub fn load(path: &Path) -> Result<Content, String> {
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    if MESH_EXTENSIONS.contains(&extension.as_str()) {
        let mesh = ColoredMesh::read(path).map_err(|e| e.to_string());
        match mesh {
            Ok(mesh) if !mesh.mesh.triangles.is_empty() || extension != "ply" => {
                return Ok(Content::Mesh(mesh_scene(mesh)));
            }
            Err(error) if extension != "ply" => return Err(error),
            _ => {}
        }
    }
    let data = av_sfmdata::load(path).map_err(|e| e.to_string())?;
    Ok(Content::Sfm(build(&data)))
}

/// A mesh in the viewer's frame, each point with the normal of the triangles around it,
/// weighted by their areas.
pub fn mesh_scene(colored: ColoredMesh) -> MeshScene {
    let has_colors = colored.has_colors();
    let mesh = &colored.mesh;
    let positions: Vec<[f32; 3]> = mesh.points.iter().map(|&p| up(p)).collect();
    let mut sums = vec![Vector3::<f32>::zeros(); positions.len()];
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| Vector3::from(positions[i as usize]));
        // Twice the area, along the normal.
        let normal = (b - a).cross(&(c - a));
        for &i in t {
            sums[i as usize] += normal;
        }
    }
    let pack = |n: Vector3<f32>| {
        let n = n.try_normalize(1e-20).unwrap_or_else(Vector3::y);
        [n.x, n.y, n.z, 0.0].map(|v| (v * 127.0).round() as i8)
    };
    let vertices: Vec<MeshVertex> = positions
        .iter()
        .zip(&sums)
        .map(|(&position, &sum)| MeshVertex {
            position,
            normal: pack(sum),
        })
        .collect();
    let (center, radius) = extent(&positions);
    let scene = MeshScene {
        point_count: vertices.len(),
        vertices,
        looks: Vec::new(),
        parts: Vec::new(),
        textures: vec![None],
        center,
        radius,
    };
    match has_colors {
        true => with_looks(scene, colored),
        false => MeshScene {
            parts: vec![colored.mesh.triangles],
            ..scene
        },
    }
}

/// The mesh with its colours: a point becomes a vertex for each that it has.
fn with_looks(scene: MeshScene, colored: ColoredMesh) -> MeshScene {
    let materials = &colored.materials;
    let mut vertices = Vec::with_capacity(scene.vertices.len());
    let mut looks = Vec::with_capacity(scene.vertices.len());
    let mut parts = vec![Vec::new(); materials.len().max(1)];
    let mut known: HashMap<(u32, [u32; 2], [u8; 4]), u32> = HashMap::new();
    for (t, points) in colored.mesh.triangles.iter().enumerate() {
        let part = (colored.triangle_materials[t] as usize).min(parts.len() - 1);
        let material = materials.get(part);
        let textured = material.is_some_and(|m| m.texture.is_some());
        parts[part].push([0, 1, 2].map(|k| {
            let uv = match colored.uvs.get(colored.triangle_uvs[t][k] as usize) {
                Some(&[u, v]) if textured => [u, 1.0 - v],
                _ => [0.0; 2],
            };
            let own = colored.colors.get(colored.triangle_colors[t][k] as usize);
            let color = match (own, material) {
                _ if textured => [255; 3],
                (Some(&color), _) => color,
                (None, Some(m)) => m.color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8),
                (None, None) => [255; 3],
            };
            let lit = !textured && own.is_none();
            let [r, g, b] = color;
            let key = (points[k], uv.map(f32::to_bits), [r, g, b, lit.into()]);
            *known.entry(key).or_insert_with(|| {
                vertices.push(scene.vertices[points[k] as usize]);
                looks.push(LookVertex { uv, color, lit });
                (vertices.len() - 1) as u32
            })
        }));
    }
    let textures = (0..parts.len())
        .map(|i| materials.get(i).and_then(|m| m.texture.clone()))
        .collect();
    MeshScene {
        vertices,
        looks,
        parts,
        textures,
        ..scene
    }
}

/// Where a view's camera is: its own pose, or its rig's moved by its place in the rig.
pub fn camera_pose(data: &SfmData, view: &av_sfmdata::View) -> Option<Pose> {
    let pose = &data.poses.get(&view.pose?)?.pose;
    let Some(member) = view.rig.filter(|_| !view.is_pose_independent()) else {
        return Some(pose.clone());
    };
    let sub = &data
        .rigs
        .get(&member.rig)?
        .sub_poses
        .get(member.sub_pose as usize)?
        .pose;
    let rotation: Matrix3<f64> = sub.rotation * pose.rotation;
    Some(Pose {
        rotation,
        center: pose.center + pose.rotation.transpose() * sub.center,
    })
}

pub fn build(data: &SfmData) -> Scene {
    let points: Vec<Vertex> = data
        .landmarks
        .values()
        .map(|l| Vertex {
            position: up(l.position),
            color: [l.color[0], l.color[1], l.color[2], 255],
        })
        .collect();
    let poses: HashMap<i64, Pose> = data
        .views
        .values()
        .filter_map(|v| Some((i64::from(v.id), camera_pose(data, v)?)))
        .collect();

    // Around the points, or the cameras when there are none.
    let mut around: Vec<[f32; 3]> = points.iter().map(|v| v.position).collect();
    if around.is_empty() {
        around = poses.values().map(|p| up(p.center)).collect();
    }
    let (center, radius) = extent(&around);

    let size = f64::from(radius) * 0.08;
    let mut cameras: Vec<Camera> = data
        .views
        .values()
        .filter_map(|view| {
            let pose = poses.get(&i64::from(view.id))?;
            let to_world = pose.rotation.transpose();
            let aspect = view.image.width as f64 / view.image.height.max(1) as f64;
            let aspect = if aspect.is_finite() && aspect > 0.0 {
                aspect
            } else {
                1.5
            };
            let corner = |x: f64, y: f64| {
                up(pose.center + to_world * Vector3::new(x * aspect, y, 1.6) * (size * 0.5))
            };
            Some(Camera {
                view_id: i64::from(view.id),
                apex: up(pose.center),
                corners: [
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                ],
            })
        })
        .collect();
    cameras.sort_by_key(|c| c.view_id);
    Scene {
        points,
        cameras,
        center,
        radius,
    }
}

/// The median point, and the distance from it that holds 95 % of them.
fn extent(points: &[[f32; 3]]) -> ([f32; 3], f32) {
    if points.is_empty() {
        return ([0.0; 3], 1.0);
    }
    let median = |axis: usize| {
        let mut values: Vec<f32> = points.iter().map(|p| p[axis]).collect();
        values.sort_by(f32::total_cmp);
        values[values.len() / 2]
    };
    let center = [median(0), median(1), median(2)];
    let mut distances: Vec<f32> = points
        .iter()
        .map(|p| (Vector3::from(*p) - Vector3::from(center)).norm())
        .collect();
    distances.sort_by(f32::total_cmp);
    let radius = distances[(distances.len() * 95 / 100).min(distances.len() - 1)];
    (center, radius.max(1e-3))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_scaled_around_their_position() {
        let camera = Camera {
            view_id: 1,
            apex: [1.0, 2.0, 3.0],
            corners: [
                [3.0, 2.0, 3.0],
                [1.0, 4.0, 3.0],
                [1.0, 2.0, 5.0],
                [-1.0, 2.0, 3.0],
            ],
        };
        let half = camera.scaled(0.5);
        assert_eq!(half.apex, camera.apex);
        assert_eq!(half.corners[0], [2.0, 2.0, 3.0]);
        assert_eq!(half.corners[3], [0.0, 2.0, 3.0]);
        assert_eq!(camera.scaled(0.0).corners, [camera.apex; 4]);
    }

    #[test]
    fn extent_of_points() {
        let (center, radius) = extent(&[[0.0; 3], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]]);
        assert_eq!(center, [1.0, 0.0, 0.0]);
        assert_eq!(radius, 1.0);
        assert_eq!(extent(&[]), ([0.0; 3], 1.0));
    }

    #[test]
    fn meshes_in_the_viewers_frame_with_smooth_normals() {
        // Two triangles of the plane z = 1 in AliceVision's frame, facing -z there.
        let mesh = av_mesh::Mesh {
            points: vec![
                Vector3::new(0.0, 0.0, 1.0),
                Vector3::new(0.0, 1.0, 1.0),
                Vector3::new(1.0, 0.0, 1.0),
                Vector3::new(1.0, 1.0, 1.0),
            ],
            triangles: vec![[0, 1, 2], [2, 1, 3]],
        };
        let triangles = mesh.triangles.clone();
        let scene = mesh_scene(ColoredMesh {
            mesh,
            ..Default::default()
        });
        assert_eq!(scene.parts, [triangles]);
        assert!(scene.looks.is_empty());
        // y and z turned over, as the points of an SfMData.
        assert_eq!(scene.vertices[3].position, [1.0, -1.0, -1.0]);
        // The normal turns with them: -z there is +z here.
        for vertex in &scene.vertices {
            assert_eq!(vertex.normal, [0, 0, 127, 0]);
        }
    }

    #[test]
    fn a_point_is_a_vertex_for_each_color_it_has() {
        let square = [[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [1.0, 1.0]];
        let photo = av_mesh::Surface {
            texture: Some(TextureSource::File("photo.png".into())),
            ..Default::default()
        };
        let scene = mesh_scene(ColoredMesh {
            mesh: av_mesh::Mesh {
                points: square.map(|[x, y]| Vector3::new(x, y, 1.0)).to_vec(),
                triangles: vec![[0, 1, 2], [2, 1, 3], [0, 1, 3]],
            },
            uvs: vec![[0.0, 0.0], [0.0, 1.0], [1.0, 0.0], [0.5, 0.25]],
            triangle_uvs: vec![[0, 1, 2], [2, 1, 3], [0, 1, 3]],
            triangle_colors: vec![[av_mesh::NO_COLOR; 3]; 3],
            triangle_materials: vec![1, 1, 0],
            materials: vec![Default::default(), photo],
            ..Default::default()
        });
        assert_eq!(scene.point_count, 4);
        // The two of the texture share an edge; the third is of the plain material.
        assert_eq!(scene.parts, [vec![[4, 5, 6]], vec![[0, 1, 2], [2, 1, 3]]]);
        assert_eq!(scene.vertices.len(), 7);
        assert_eq!(scene.looks[3].uv, [0.5, 0.75]);
        assert!(!scene.looks[3].lit);
        assert_eq!(scene.looks[4].color, [153; 3]);
        assert!(scene.looks[4].lit);
        assert!(scene.textures[0].is_none() && scene.textures[1].is_some());
    }

    #[test]
    fn a_ply_without_faces_is_an_sfm() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/scene-test");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("points.ply");
        std::fs::write(
            &file,
            "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\n\
             property float z\nend_header\n0 0 0\n1 2 3\n",
        )
        .unwrap();
        let content = load(&file);
        std::fs::remove_dir_all(&folder).unwrap();
        match content {
            Ok(Content::Sfm(scene)) => assert_eq!(scene.points.len(), 2),
            Ok(Content::Mesh(_)) => panic!("read as a mesh"),
            Err(error) => panic!("{error}"),
        }
    }

    /// The reconstruction of the project upstream computed, when it is there.
    #[test]
    fn a_reconstruction() {
        let Some(project) = std::env::var_os("MESHROOM_REFERENCE") else {
            println!("skipped: MESHROOM_REFERENCE is not set");
            return;
        };
        let document = crate::model::Document::open(Path::new(&project)).unwrap();
        let node = document
            .default_scene_node()
            .expect("a computed reconstruction");
        let (_, file) = document.scene_files(node).into_iter().next().unwrap();
        let Content::Sfm(scene) = load(&file).unwrap() else {
            panic!("an SfMData");
        };
        let views = document.viewpoints(document.camera_inits()[0]);
        assert_eq!(scene.cameras.len(), views.len());
        for camera in &scene.cameras {
            assert!(views.iter().any(|v| v.view_id == camera.view_id));
        }
        assert!(scene.points.len() > 1000);
    }
}
