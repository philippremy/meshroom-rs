use nalgebra::Rotation3;

use super::*;

#[test]
fn a_similarity_is_found_despite_outliers() {
    let truth = Similarity {
        scale: 2.5,
        rotation: Rotation3::from_euler_angles(0.3, -0.2, 1.1).into_inner(),
        translation: Vector3::new(4.0, -1.0, 2.0),
    };
    let from: Vec<_> = (0..40)
        .map(|k| {
            let k = f64::from(k);
            Vector3::new((k * 0.7).sin() * 3.0, (k * 1.3).cos() * 2.0, k * 0.1)
        })
        .collect();
    let mut to: Vec<_> = from.iter().map(|&p| truth.apply(p)).collect();
    for point in to.iter_mut().step_by(7) {
        *point += Vector3::new(5.0, 5.0, -3.0);
    }
    let found = estimate(&from, &to, &mut Mt19937::new(Mt19937::DEFAULT_SEED)).unwrap();
    assert!((found.scale - truth.scale).abs() < 1e-12);
    assert!((found.rotation - truth.rotation).norm() < 1e-12);
    assert!((found.translation - truth.translation).norm() < 1e-12);
}

#[test]
fn a_mirror_image_is_not_fitted_by_a_reflection() {
    let from: [Vector3<f64>; 4] = [Vector3::x(), Vector3::y(), Vector3::z(), Vector3::zeros()];
    let to = from.map(|p| Vector3::new(-p.x, p.y, p.z));
    let found = fit(&from, &to, true).unwrap();
    assert!((found.rotation.determinant() - 1.0).abs() < 1e-12);
}
