use super::*;

fn cube(min: f64, max: f64) -> Hexahedron {
    from_limits(Vector3::repeat(min), Vector3::repeat(max))
}

#[test]
fn a_point_is_inside_or_not() {
    let h = cube(0.0, 2.0);
    assert!(contains(&h, &Vector3::new(1.0, 1.0, 1.0)));
    assert!(!contains(&h, &Vector3::new(3.0, 1.0, 1.0)));
    assert!(!contains(&h, &Vector3::new(1.0, -0.1, 1.0)));
    assert_eq!(volume(&h), 8.0);
}

#[test]
fn boxes_meet_when_they_overlap_or_one_holds_the_other() {
    assert!(intersects(&cube(0.0, 2.0), &cube(1.0, 3.0)));
    assert!(intersects(&cube(0.0, 4.0), &cube(1.0, 2.0)));
    assert!(!intersects(&cube(0.0, 1.0), &cube(2.0, 3.0)));
}

#[test]
fn triangles_cross_or_do_not() {
    let t =
        |a: [f64; 3], b: [f64; 3], c: [f64; 3]| [a, b, c].map(|p| Vector3::new(p[0], p[1], p[2]));
    let flat = t([0., 0., 0.], [2., 0., 0.], [0., 2., 0.]);
    let through = t([0.5, 0.5, -1.], [0.5, 0.5, 1.], [1.5, 1.5, 1.]);
    let away = t([5., 5., -1.], [5., 5., 1.], [6., 6., 1.]);
    assert!(triangles_meet(&flat, &through));
    assert!(!triangles_meet(&flat, &away));
    // Coplanar and overlapping, and coplanar and apart.
    let beside = t([0.5, 0.5, 0.], [3., 0.5, 0.], [0.5, 3., 0.]);
    let far = t([5., 5., 0.], [6., 5., 0.], [5., 6., 0.]);
    assert!(triangles_meet(&flat, &beside));
    assert!(!triangles_meet(&flat, &far));
}
