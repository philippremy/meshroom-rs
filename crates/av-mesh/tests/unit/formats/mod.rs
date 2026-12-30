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
