use super::*;

#[test]
fn crossing_lines_meet() {
    let at = |x, y, z| Vector3::new(x, y, z);
    let point = lines_meet(
        at(0., 0., 0.),
        at(1., 1., 2.),
        at(2., 0., 0.),
        at(1., 1., 2.),
    );
    assert!((point.unwrap() - at(1., 1., 2.)).norm() < 1e-12);
    assert!(
        lines_meet(
            at(0., 0., 0.),
            at(1., 0., 0.),
            at(0., 1., 0.),
            at(1., 1., 0.)
        )
        .is_none()
    );
}

#[test]
fn a_line_crosses_the_border_twice() {
    let (from, to) = line_in_image(Vector2::new(3.0, 5.0), Vector2::new(7.0, 5.0), 10.0, 8.0);
    assert_eq!(
        (from, to),
        (Vector2::new(0.0, 5.0), Vector2::new(10.0, 5.0))
    );
}
