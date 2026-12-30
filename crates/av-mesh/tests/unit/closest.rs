use super::*;
use nalgebra::{Vector2, Vector3};

#[test]
fn a_point_above_the_triangle_is_its_own_nearest_point() {
    let (d, p, l) = point_triangle(
        &Vector3::new(0.25, 0.25, 1.0),
        &Vector3::new(0.0, 0.0, 0.0),
        &Vector3::new(1.0, 0.0, 0.0),
        &Vector3::new(0.0, 1.0, 0.0),
    );
    assert!((d - 1.0).abs() < 1e-15);
    assert!((p - Vector3::new(0.25, 0.25, 0.0)).norm() < 1e-15);
    assert!((l[0] - 0.5).abs() < 1e-15 && (l[1] - 0.25).abs() < 1e-15);
}

#[test]
fn every_region_gives_the_distance_a_brute_force_search_finds() {
    let v = [
        Vector2::new(0.0, 0.0),
        Vector2::new(4.0, 1.0),
        Vector2::new(1.0, 3.0),
    ];
    let mut seed = 7u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64 * 10.0 - 3.0
    };
    for _ in 0..2000 {
        let p = Vector2::new(next(), next());
        let (d, closest, l) = point_triangle(&p, &v[0], &v[1], &v[2]);
        assert!((d - (p - closest).norm_squared()).abs() < 1e-9);
        assert!((l.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(l.iter().all(|&w| w >= -1e-12));
        // No point of a fine sampling is nearer.
        let n = 40;
        for i in 0..=n {
            for j in 0..=(n - i) {
                let (a, b) = (i as f64 / n as f64, j as f64 / n as f64);
                let q = v[0] * (1.0 - a - b) + v[1] * a + v[2] * b;
                assert!((p - q).norm_squared() >= d - 1e-9);
            }
        }
    }
}

#[test]
fn a_flat_triangle_uses_its_sides() {
    let (d, p, _) = point_triangle(
        &Vector2::new(2.0, 1.0),
        &Vector2::new(0.0, 0.0),
        &Vector2::new(1.0, 0.0),
        &Vector2::new(3.0, 0.0),
    );
    assert!((d - 1.0).abs() < 1e-15);
    assert!((p - Vector2::new(2.0, 0.0)).norm() < 1e-15);
}
