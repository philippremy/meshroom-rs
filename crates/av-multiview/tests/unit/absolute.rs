use nalgebra::Rotation3;

use super::*;

#[test]
fn one_of_the_poses_is_the_cameras() {
    for trial in 0..50 {
        let k = f64::from(trial);
        let rotation = Rotation3::from_euler_angles(0.1 * k, -0.07 * k, 0.03 * k).into_inner();
        let translation = Vector3::new(k.sin(), (1.7 * k).cos(), 0.5);
        let seen = [0.0, 1.0, 2.0].map(|i| {
            Vector3::new(
                (k + 2.1 * i).sin(),
                (0.3 * k + 1.3 * i).cos(),
                4.0 + (i + k).sin(),
            )
        });
        let points = seen.map(|x| rotation.transpose() * (x - translation));
        let mut poses = Vec::new();
        three_point_poses(seen.map(|x| x.normalize()), points, &mut poses);
        let best = poses
            .iter()
            .map(|p| {
                (p.fixed_view::<3, 3>(0, 0) - rotation).norm() + (p.column(3) - translation).norm()
            })
            .fold(f64::INFINITY, f64::min);
        assert!(best < 1e-6, "trial {trial}: {best}");
    }
}

#[test]
fn points_in_a_line_give_no_pose() {
    let points = [1.0, 2.0, 3.0].map(|k| Vector3::new(k, 2.0 * k, 5.0));
    let mut poses = Vec::new();
    three_point_poses(points.map(|x| x.normalize()), points, &mut poses);
    assert!(poses.is_empty());
}
