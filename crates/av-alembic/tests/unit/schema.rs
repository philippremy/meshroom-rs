use super::*;

#[test]
fn a_matrix_xform_reads_back() {
    let mut m = IDENTITY;
    m[3] = [1.0, 2.0, 3.0, 1.0];
    let object = xform_object("x", Some(&m));
    assert_eq!(xform_matrices(&object).unwrap(), vec![m]);
    assert!(
        schema_compound(&object)
            .unwrap()
            .find("isNotConstantIdentity")
            .is_some()
    );
    let empty = xform_object("y", None);
    assert_eq!(xform_matrices(&empty).unwrap(), vec![IDENTITY]);
}

#[test]
fn rotations_compose_like_imath() {
    // A 90 degree turn about z takes the x axis (a row vector) to the y axis.
    let m = axis_angle([0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2);
    let x = [1.0, 0.0, 0.0, 1.0];
    let y: Vec<f64> = (0..4)
        .map(|j| (0..4).map(|k| x[k] * m[k][j]).sum())
        .collect();
    assert!((y[0]).abs() < 1e-12 && (y[1] - 1.0).abs() < 1e-12);
}
