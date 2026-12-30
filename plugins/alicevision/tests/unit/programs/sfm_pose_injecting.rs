use super::*;

#[test]
fn a_pose_goes_from_a_world_with_y_up_to_one_with_y_down() {
    let text = r#"[{"frame_no": 3, "tx": 1, "ty": 2.5, "tz": 3, "rx": -20, "ry": 90, "rz": 0}]"#;
    let read: Vec<Placed> = serde_json::from_str(text).unwrap();
    let pose = read[0].pose();
    assert_eq!(pose.center, Vector3::new(1.0, -2.5, -3.0));
    // Turned to the left by 90 degrees it looks along -x, and down by 20.
    let (sin, cos) = 20f64.to_radians().sin_cos();
    let ahead = pose.rotation.transpose() * Vector3::z();
    assert!(
        (ahead - Vector3::new(-cos, sin, 0.0)).norm() < 1e-12,
        "{ahead}"
    );
    assert!((pose.rotation.determinant() - 1.0).abs() < 1e-12);
}
