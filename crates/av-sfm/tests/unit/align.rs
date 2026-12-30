use av_sfmdata::Landmark;

use super::*;

#[test]
fn one_direction_is_turned_into_another() {
    let pairs = [
        (Vector3::new(1.0, 2.0, 0.5), Vector3::new(-0.3, 0.1, 4.0)),
        (Vector3::new(1.0, 2.0, 0.5), Vector3::new(1.0, 2.0, 0.5)),
        // Opposite ones, which have no axis of their own.
        (Vector3::new(1.0, 2.0, 0.5), Vector3::new(-2.0, -4.0, -1.0)),
    ];
    for (from, to) in pairs {
        let rotation = turn(from, to);
        assert!((rotation * from.normalize() - to.normalize()).norm() < 1e-7);
        assert!((rotation.transpose() * rotation - Matrix3::identity()).norm() < 1e-7);
    }
}

#[test]
fn a_gizmo_at_rest_changes_nothing() {
    let found = gizmo(Vector3::zeros(), Vector3::zeros(), 1.0);
    assert_eq!(found, Similarity::default());
}

/// Points on a tilted sheet, twice as long as wide, are laid flat.
#[test]
fn the_landmarks_principal_axes_become_the_coordinate_axes() {
    let tilt = Rotation3::from_euler_angles(0.4, -0.7, 0.2);
    let mut sfm = SfmData::default();
    for k in 0..400 {
        let (x, z) = (f64::from(k % 20) - 9.5, f64::from(k / 20) - 9.5);
        let landmark = Landmark {
            describer: DescriberType::Sift,
            parallax_robust: false,
            locked: false,
            reference_view: None,
            color: [0; 3],
            position: tilt * Vector3::new(2.0 * x, 0.0, z) + Vector3::new(5.0, 1.0, -2.0),
            observations: Default::default(),
        };
        sfm.landmarks.insert(k as IndexT, landmark);
    }
    let found = from_landmarks(&sfm, &[]);
    apply(&mut sfm, &found);
    let mut farthest = [0.0_f64; 3];
    for landmark in sfm.landmarks.values() {
        for (far, value) in farthest.iter_mut().zip(landmark.position.iter()) {
            *far = far.max(value.abs());
        }
    }
    // The widest axis is X, the flattest Y, and nearly all points are within 1.
    assert!(farthest[1] < 1e-12, "{farthest:?}");
    assert!(farthest[0] > 1.5 * farthest[2], "{farthest:?}");
    assert!(farthest[0] <= 1.0 + 1e-2, "{farthest:?}");
}
