use super::*;
use nalgebra::Vector3;

#[test]
#[allow(clippy::excessive_precision)]
fn numbers_are_printed_as_cpp_prints_them() {
    assert_eq!(format_g9(0.6), "0.600000024");
    assert_eq!(format_g9(0.1), "0.100000001");
    assert_eq!(format_g9(0.0), "0");
    assert_eq!(format_g9(-0.0), "-0");
    assert_eq!(format_g9(1.0), "1");
    assert_eq!(format_g9(1.17980313), "1.17980313");
    assert_eq!(format_g9(-0.7902174), "-0.7902174");
    assert_eq!(format_g9(f32::from_bits(0x3727_c5ac)), "9.99999975e-06");
    assert_eq!(format_g9(2147483648.0), "2.14748365e+09");
    assert_eq!(format_g9(123456789.0), "123456792");
    assert_eq!(format_g9(0.001), "0.00100000005");
}

#[test]
fn two_atlases_are_written_with_their_materials() {
    let mesh = Mesh {
        points: vec![
            Vector3::new(0.0, 0.0, 0.0),
            Vector3::new(1.0, 0.0, 0.0),
            Vector3::new(0.0, 1.0, 0.0),
            Vector3::new(1.0, 1.0, 0.0),
        ],
        triangles: vec![[0, 1, 2], [1, 3, 2]],
    };
    // The second triangle shares two points with the first but is in another atlas, with
    // coordinates of its own.
    let textured = TexturedMesh {
        mesh,
        uvs: vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(0.5, 0.0),
            Vector2::new(0.0, 0.5),
            Vector2::new(1.0, 0.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(0.0, 1.0),
        ],
        triangle_uvs: vec![[0, 1, 2], [3, 4, 5]],
        triangle_atlas: vec![0, 1],
        atlas_count: 2,
    };
    let dir = std::env::current_dir()
        .unwrap()
        .join("../../tmp/test-textured");
    std::fs::create_dir_all(&dir).unwrap();
    let names = vec!["texture_1001.exr".to_owned(), "texture_1002.exr".to_owned()];
    textured
        .write_obj(&dir, "t", &Material::default(), &names)
        .unwrap();
    let obj = std::fs::read_to_string(dir.join("t.obj")).unwrap();
    assert!(obj.contains("mtllib t.mtl"));
    assert!(obj.contains("# 6 vertex positions"));
    assert!(obj.contains("# 6 UV coordinates"));
    assert!(obj.contains("usemtl material_1001\nf  1/1 2/2 3/3\n"));
    assert!(obj.contains("usemtl material_1002\nf  4/4 5/5 6/6\n"));
    // y and z are negated.
    assert!(obj.contains("v 0 -1 -0\n"));
    let mtl = std::fs::read_to_string(dir.join("t.mtl")).unwrap();
    assert!(mtl.contains("newmtl material_1002\nKd 0.600000024 0.600000024 0.600000024\n"));
    assert!(mtl.contains("illum 1\nmap_Kd texture_1002.exr\n"));
    std::fs::remove_file(dir.join("t.obj")).unwrap();
    std::fs::remove_file(dir.join("t.mtl")).unwrap();
}
