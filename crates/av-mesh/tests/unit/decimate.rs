use super::*;

/// A sphere of rings, far from the origin.
fn sphere(rings: u32, around: u32) -> (Mesh, Vector3<f64>) {
    let middle = Vector3::new(5e5, -3e5, 1e5);
    let mut points = vec![middle + Vector3::z(), middle - Vector3::z()];
    for i in 1..rings {
        let up = f64::from(i) * std::f64::consts::PI / f64::from(rings);
        for k in 0..around {
            let turn = f64::from(k) * std::f64::consts::TAU / f64::from(around);
            points.push(
                middle + Vector3::new(up.sin() * turn.cos(), up.sin() * turn.sin(), up.cos()),
            );
        }
    }
    let at = |ring: u32, k: u32| 2 + (ring - 1) * around + k % around;
    let mut triangles = Vec::new();
    for k in 0..around {
        triangles.push([0, at(1, k), at(1, k + 1)]);
        triangles.push([1, at(rings - 1, k + 1), at(rings - 1, k)]);
        for ring in 1..rings - 1 {
            triangles.push([at(ring, k), at(ring + 1, k), at(ring + 1, k + 1)]);
            triangles.push([at(ring, k), at(ring + 1, k + 1), at(ring, k + 1)]);
        }
    }
    (Mesh { points, triangles }, middle)
}

#[test]
fn a_sphere_keeps_its_shape_with_a_tenth_of_its_points() {
    let (mesh, middle) = sphere(60, 100);
    let target = mesh.points.len() / 10;
    let small = decimate(&mesh, target);
    assert!(
        small.points.len().abs_diff(target) <= 2,
        "{} of {target}",
        small.points.len()
    );
    // A closed surface: every edge has two triangles, so F = 2 V - 4.
    assert_eq!(small.triangles.len(), 2 * small.points.len() - 4);
    for t in &small.triangles {
        let [a, b, c] = t.map(|i| small.points[i as usize] - middle);
        let center = (a + b + c) / 3.0;
        assert!(center.norm() > 0.97, "{}", center.norm());
        assert!((b - a).cross(&(c - a)).dot(&center) > 0.0, "turned over");
    }
}

#[test]
fn the_error_allowed_decides_how_many_points_stay() {
    let (mesh, middle) = sphere(60, 100);
    let fine = decimate_within(&mesh, 0.001);
    let coarse = decimate_within(&mesh, 0.02);
    assert!(fine.points.len() < mesh.points.len());
    assert!(coarse.points.len() < fine.points.len() / 3);
    for t in &coarse.triangles {
        let center = t
            .iter()
            .map(|&i| mesh_point(&coarse, i))
            .sum::<Vector3<f64>>()
            / 3.0;
        assert!(((center - middle).norm() - 1.0).abs() < 0.06);
    }
    assert_eq!(decimate_within(&mesh, 0.0).triangles, mesh.triangles);
}

fn mesh_point(mesh: &Mesh, i: u32) -> Vector3<f64> {
    mesh.points[i as usize]
}

#[test]
fn a_mesh_with_few_enough_points_stays() {
    let (mesh, _) = sphere(5, 6);
    let same = decimate(&mesh, mesh.points.len());
    assert_eq!(same.points, mesh.points);
    assert_eq!(same.triangles, mesh.triangles);
}
