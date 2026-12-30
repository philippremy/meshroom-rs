use super::*;

#[test]
fn a_box_goes_through_a_hexahedron_and_back() {
    let b = BoundingBox {
        translation: Vector3::new(1.0, -2.0, 3.0),
        rotation: Vector3::new(10.0, 20.0, 30.0),
        scale: Vector3::new(2.0, 3.0, 4.0),
    };
    let h = b.to_hexahedron();
    let back = BoundingBox::from_hexahedron(&h);
    assert!((back.translation - b.translation).norm() < 1e-9);
    assert!((back.scale - b.scale).norm() < 1e-9);
    let again = back.to_hexahedron();
    for (a, b) in h.iter().zip(&again) {
        assert!((a - b).norm() < 1e-6, "{a} {b}");
    }
}

#[test]
fn the_box_lies_along_what_it_holds() {
    let real = BoundingBox {
        translation: Vector3::new(1.0, -2.0, 3.0),
        rotation: Vector3::new(10.0, 20.0, 30.0),
        scale: Vector3::new(4.0, 2.0, 1.0),
    };
    let model = real.model_matrix();
    let along = |k: usize| f64::from(k as u32) / 10.0 - 1.0;
    let points: Vec<_> = (0..21usize.pow(3))
        .map(|k| Vector3::new(along(k % 21), along(k / 21 % 21), along(k / 441)))
        .map(|p| (model * p.push(1.0)).xyz())
        .chain([Vector3::new(25.0, 0.0, 0.0)])
        .collect();
    let found = BoundingBox::from_hexahedron(&box_around(&points, 0.999).unwrap());
    assert!((found.translation - real.translation).norm() < 0.2);
    assert!((found.scale - real.scale).norm() < 0.2, "{}", found.scale);
    let again = BoundingBox::from_hexahedron(&found.to_hexahedron());
    assert!((again.scale - found.scale).norm() < 1e-6);
    assert!(box_around(&points[..1], 0.999).is_err() && box_around(&[], 0.999).is_err());
}

#[test]
fn tail_quantiles_pick_from_the_ends() {
    let mut v: Vec<f64> = (1..=1000).map(f64::from).collect();
    // 1000 * (1 - 0.99) is 10 up to rounding, so the tenth or eleventh from the end.
    let high = tail_quantile(&mut v, 0.99, false).unwrap();
    let low = tail_quantile(&mut v, 0.99, true).unwrap();
    assert!((989.0..=991.0).contains(&high), "{high}");
    assert!((10.0..=12.0).contains(&low), "{low}");
}
