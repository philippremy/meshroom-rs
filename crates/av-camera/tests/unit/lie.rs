use nalgebra::Rotation3;

use super::*;

#[test]
fn inverts_the_exponential() {
    let axis = Vector3::new(1.0, -2.0, 0.5).normalize();
    for angle in [0.0, 1e-9, 0.3, 2.0, std::f64::consts::PI - 1e-5] {
        let r = Rotation3::from_scaled_axis(axis * angle).into_inner();
        assert!(
            (rotation_exp(&(axis * angle)) - r).norm() < 1e-12,
            "{angle}"
        );
        assert!((rotation_log(&r) - axis * angle).norm() < 1e-7, "{angle}");
    }
}
