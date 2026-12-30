use super::*;

#[test]
fn a_list_of_upstream_is_read() {
    let text = r#"[{"sfmPath":"/a/sfm_0.abc","subMeshPath":"","bbMin":[-1E0,2.5E0,0E0],"bbMax":[1E0,3E0,4E0]}]"#;
    let parts: Vec<Part> = serde_json::from_str(text).unwrap();
    assert_eq!(parts[0].bb_min, [-1.0, 2.5, 0.0]);
    assert_eq!(parts[0].region().max, Vector3::new(1.0, 3.0, 4.0));
    let again: Vec<Part> = serde_json::from_slice(&serde_json::to_vec(&parts).unwrap()).unwrap();
    assert_eq!(parts, again);
}
