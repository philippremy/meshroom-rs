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
