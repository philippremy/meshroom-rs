use nalgebra::Rotation3;

use super::*;

type Scene = (
    Matrix3<f64>,
    Vector3<f64>,
    Vec<Vector3<f64>>,
    Vec<Vector3<f64>>,
);

fn scene() -> Scene {
    let r = Rotation3::from_euler_angles(0.1, -0.3, 0.05).into_inner();
    let t = Vector3::new(1.0, 0.2, -0.1).normalize();
    let points: Vec<Vector3<f64>> = (0..20)
        .map(|k| {
            let k = f64::from(k);
            Vector3::new(
                (k * 0.7).sin() * 2.0,
                (k * 1.3).cos(),
                5.0 + (k * 0.4).sin(),
            )
        })
        .collect();
    let x = points.iter().map(|p| p.normalize()).collect();
    let y = points.iter().map(|p| (r * p + t).normalize()).collect();
    (r, t, x, y)
}

#[test]
fn five_rays_give_the_essential_matrix_and_it_the_motion() {
    let (r, t, x, y) = scene();
    let mut models = Vec::new();
    crate::five_points_rays(&x[..5], &y[..5], &mut models);
    assert!(!models.is_empty());
    for e in &models {
        for (x, y) in x[..5].iter().zip(&y[..5]) {
            assert!((e * x).dot(y).abs() < 1e-8 * e.norm());
        }
    }
    let chosen: Vec<usize> = (0..x.len()).collect();
    let found = models
        .iter()
        .filter_map(|e| motion_from_essential(e, &x, &y, &chosen))
        .any(|m| {
            (m.rotation - r).norm() < 1e-8
                && (m.translation - t).norm() < 1e-8
                && m.inliers.len() == x.len()
        });
    assert!(found);
}

#[test]
fn rotation_of_rays() {
    let (r, _, x, _) = scene();
    let y: Vec<_> = x.iter().map(|x| r * x).collect();
    for count in [3, 20] {
        assert!((rotation(&x[..count], &y[..count]).unwrap() - r).norm() < 1e-10);
    }
}
