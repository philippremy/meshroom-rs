use nalgebra::Rotation3;

use super::*;

#[test]
fn exact_rays_meet_in_their_point() {
    let point = Vector3::new(0.3, -0.2, 5.0);
    let mut rays = Vec::new();
    let mut cameras = Vec::new();
    for k in 0..4 {
        let k = f64::from(k);
        let r = Rotation3::from_euler_angles(0.02 * k, -0.1 * k, 0.01).into_inner();
        let t = Vector3::new(0.4 * k, -0.1 * k, 0.05 * k);
        rays.push((r * point + t).normalize());
        cameras.push(Matrix3x4::from_columns(&[
            r.column(0).into_owned(),
            r.column(1).into_owned(),
            r.column(2).into_owned(),
            t,
        ]));
    }
    let weights = [1.0, 2.0, 0.5, 3.0];
    for weights in [None, Some(&weights[..])] {
        let h = point_from_rays(&rays, &cameras, &[0, 1, 2, 3], weights).unwrap();
        assert!((h.xyz() / h.w - point).norm() < 1e-9);
    }
}
