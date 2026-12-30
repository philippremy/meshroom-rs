use super::*;

#[test]
fn a_homography_is_fitted_despite_outliers() {
    let truth = Matrix3::new(1.1, 0.02, 5.0, -0.03, 0.95, -4.0, 1e-5, 2e-5, 1.0);
    let points: Vec<_> = (0..60)
        .map(|k| {
            let from = Vector2::new(f64::from(k % 8) * 100.0, f64::from(k / 8) * 100.0);
            let mapped = truth * from.push(1.0);
            let mut to = mapped.xy() / mapped.z;
            if k % 10 == 0 {
                to += Vector2::new(200.0, -150.0);
            }
            (from, to)
        })
        .collect();
    let start = truth + Matrix3::new(0.002, 0.0, 1.0, 0.0, -0.002, -1.0, 0.0, 0.0, 0.0);
    let found = refine_homography(&points, start, 5.0).unwrap();
    // Close, not exact: the residual grows with the square of the distance, so each of the
    // ten iterations only halves what is left.
    assert!((found / found[(2, 2)] - truth).norm() < 0.1);
    assert!((start - truth).norm() > 1.0);
}

#[test]
fn the_derivatives_are_those_of_the_residual() {
    let cost = Transfer {
        from: Vector2::new(3.0, -2.0),
        to: Vector2::new(4.0, 1.0),
        variance: 9.0,
    };
    let h = [1.0, 0.1, 0.01, -0.2, 0.9, 0.02, 2.0, -1.0, 1.0];
    let residual = |h: &[f64]| {
        let mut r = [0.0];
        cost.evaluate(&[h], &mut r, None);
        r[0]
    };
    let mut jacobian = [0.0; 9];
    cost.evaluate(&[&h], &mut [0.0], Some(&mut [&mut jacobian]));
    for (i, &derivative) in jacobian.iter().enumerate() {
        let (mut up, mut down) = (h, h);
        up[i] += 1e-6;
        down[i] -= 1e-6;
        let numeric = (residual(&up) - residual(&down)) / 2e-6;
        assert!((derivative - numeric).abs() < 1e-7, "{i}");
    }
}
