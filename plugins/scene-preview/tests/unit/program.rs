use super::is_scene;

#[test]
fn scenes_are_told_from_meshes() {
    assert!(is_scene("/cache/NodalSfM/sfm.usda") && is_scene("points.ABC"));
    assert!(!is_scene("mesh.obj") && !is_scene("mesh.ply") && !is_scene(""));
}
