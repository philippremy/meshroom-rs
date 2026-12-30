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

/// The reconstruction of the project upstream computed.
#[test]
#[ignore = "needs a project upstream computed"]
fn a_reconstruction() {
    let project =
        std::env::var_os("MESHROOM_REFERENCE").expect("MESHROOM_REFERENCE, the project's path");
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
