use super::*;

/// A wall one metre from the scanner, with a point every millimetre.
fn wall() -> (Vec<Vector3<f64>>, Vec<f64>) {
    let points: Vec<_> = (0..300 * 300)
        .map(|i| {
            Vector3::new(
                1.0,
                f64::from(i % 300) * 0.001,
                f64::from(i / 300) * 0.001 - 0.1,
            )
        })
        .collect();
    let distances = points.iter().map(|p| p.norm()).collect();
    (points, distances)
}

#[test]
fn a_dense_wall_is_thinned_evenly() {
    let (points, distances) = wall();
    let keep = thin(&points, &distances, 0.01);
    let kept: Vec<_> = (points.iter().zip(&keep))
        .filter_map(|(p, k)| k.then_some(*p))
        .collect();
    for (i, a) in kept.iter().enumerate() {
        assert!(kept[..i].iter().all(|b| (a - b).norm() >= 0.01));
    }
    // No holes: every point has one that was kept close by.
    for p in points.iter().step_by(37) {
        assert!(kept.iter().any(|k| (p - k).norm() < 0.01));
    }
    assert_eq!(thin(&points, &distances, 0.0), vec![true; points.len()]);
}

#[test]
fn the_point_nearer_to_its_scanner_stays() {
    let points = [Vector3::zeros(), Vector3::new(0.005, 0.0, 0.0)];
    assert_eq!(thin(&points, &[3.0, 2.0], 0.01), [false, true]);
    assert_eq!(thin(&points, &[2.0, 3.0], 0.01), [true, false]);
    assert_eq!(thin(&points, &[2.0, 3.0], 0.005), [true, true]);
}

#[test]
fn regions_hold_few_enough_points() {
    let points: Vec<_> = (0..20 * 20 * 4)
        .map(|i| {
            Vector3::new(
                f64::from(i % 20),
                f64::from(i / 20 % 20),
                f64::from(i / 400),
            )
        })
        .collect();
    let all = Region::around(points.iter().copied()).unwrap();
    assert_eq!(all.max, Vector3::new(19.0, 19.0, 3.0));
    assert_eq!(all.divide(&points, usize::MAX), [all]);
    let parts = all.divide(&points, 300);
    assert!(parts.len() > 4);
    for part in &parts {
        assert!(points.iter().filter(|p| part.contains(p)).count() < 300);
    }
    for p in &points {
        assert!(parts.iter().any(|part| part.contains(p)));
    }
    // Too small to divide, however many points there are.
    let small = Region::around([Vector3::zeros(), Vector3::repeat(1.0)]).unwrap();
    assert_eq!(small.divide(&[Vector3::zeros(); 50], 10), [small]);
    assert!(Region::around([]).is_none());
}

#[test]
fn shared_points_and_triangles_are_merged() {
    let point = |x: f64, y: f64| Vector3::new(x, y, 0.0);
    let mut merger = Merger::default();
    merger.add(&Mesh {
        points: vec![point(0.0, 0.0), point(1.0, 0.0), point(0.0, 1.0)],
        triangles: vec![[0, 1, 2]],
    });
    merger.add(&Mesh {
        points: vec![
            point(1.0, 1.0),
            point(0.0, 1.0),
            point(-0.0, 0.0),
            point(1.0, 0.0),
        ],
        triangles: vec![[1, 2, 3], [3, 0, 1]],
    });
    let mesh = merger.into_mesh();
    assert_eq!(mesh.points.len(), 4);
    assert_eq!(mesh.triangles, [[0, 1, 2], [1, 3, 2]]);
}
