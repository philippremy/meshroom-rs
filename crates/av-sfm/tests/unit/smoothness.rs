use av_sfmdata::{ImageInfo, View};

use super::*;

/// Where the camera is at a time, on a curve.
fn pose(time: f64) -> Pose {
    let turn = Vector3::new(0.02 * time, 0.3 + 0.015 * time, -0.01 * time);
    Pose {
        rotation: rotation_exp(&turn),
        center: Vector3::new(0.1 * time, 0.002 * time * time, 1.0 - 0.05 * time),
    }
}

fn values(pose: &Pose) -> [f64; 6] {
    let turn = rotation_vector(&pose.rotation);
    let c = pose.center;
    [turn.x, turn.y, turn.z, c.x, c.y, c.z]
}

fn video(frames: std::ops::Range<u32>) -> SfmData {
    let mut sfm = SfmData::default();
    sfm.image_groups.insert(1, ImageGroupKind::Sequence);
    for frame in frames {
        // Identifiers do not sort as frames do.
        let id = 1000 - frame;
        let view = View {
            id,
            pose: Some(id),
            rig: None,
            frame: Some(frame),
            image_group: Some(1),
            intrinsic: None,
            resection: None,
            independent_pose: true,
            image: ImageInfo {
                path: format!("/video/shot_{frame:04}.jpg"),
                ..ImageInfo::default()
            },
            ancestors: Vec::new(),
        };
        sfm.views.insert(id, view);
        let camera = CameraPose {
            pose: pose(f64::from(frame)),
            locked: false,
            rotation_only: false,
            removable: true,
            uncertainty: [0.0; 6],
        };
        sfm.poses.insert(id, camera);
    }
    sfm
}

#[test]
fn the_derivatives_are_those_of_the_residuals() {
    for count in 2..=4 {
        let cost = Smoothness {
            positions: [0.7, 1.3, 2.1],
            orientations: [0.9, 1.1, 1.7],
            count,
        };
        // An uneven path.
        let poses: Vec<[f64; 6]> = [0.0, 7.0, 11.0, 30.0]
            .iter()
            .map(|&time| values(&pose(time)))
            .collect();
        let rows = cost.residual_size();
        let evaluate = |poses: &[[f64; 6]]| {
            let blocks: Vec<&[f64]> = poses[..count].iter().map(|p| &p[..]).collect();
            let mut residuals = vec![0.0; rows];
            cost.evaluate(&blocks, &mut residuals, None);
            residuals
        };
        let blocks: Vec<&[f64]> = poses[..count].iter().map(|p| &p[..]).collect();
        let mut residuals = vec![0.0; rows];
        let mut jacobians = vec![vec![0.0; rows * 6]; count];
        let mut slices: Vec<&mut [f64]> = jacobians.iter_mut().map(Vec::as_mut_slice).collect();
        cost.evaluate(&blocks, &mut residuals, Some(&mut slices));
        assert_eq!(residuals, evaluate(&poses));
        assert!(residuals.iter().all(|r| r.abs() > 1e-6), "{residuals:?}");
        for k in 0..count {
            for column in 0..6 {
                let moved = |by: f64| {
                    let mut poses = poses.clone();
                    poses[k][column] += by;
                    evaluate(&poses)
                };
                let (high, low) = (moved(1e-6), moved(-1e-6));
                for row in 0..rows {
                    let expected = (high[row] - low[row]) / 2e-6;
                    let got = jacobians[k][row * 6 + column];
                    assert!(
                        (got - expected).abs() < 1e-6,
                        "{count} poses, {k}, {row}, {column}: {got} and {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_parabola_passes_the_filter_unchanged() {
    let path: Vec<Vector3<f64>> = (0..14)
        .map(f64::from)
        .map(|t| Vector3::new(t, 1.0 - 0.3 * t * t, 2.0))
        .collect();
    for (a, b) in smooth_positions(&path).iter().zip(&path) {
        assert!((a - b).norm() < 1e-12);
    }
    // Turns about one axis add up.
    let turns: Vec<_> = (0..14)
        .map(f64::from)
        .map(|t| UnitQuaternion::from_scaled_axis(Vector3::new(0.0, 0.01 * t * t - 0.1 * t, 0.0)))
        .collect();
    for (a, b) in smooth_rotations(&turns).iter().zip(&turns) {
        assert!(a.angle_to(b) < 1e-7);
    }
}

#[test]
fn missing_poses_are_put_on_the_path() {
    let whole = video(1..60);
    let mut sfm = whole.clone();
    let missing = [1, 2, 20, 21, 22, 40, 59].map(|frame| 1000 - frame);
    for id in missing {
        sfm.poses.remove(&id);
    }
    assert_eq!(fill_missing_poses(&mut sfm), missing.len());
    for (id, expected) in &whole.poses {
        let (got, expected) = (&sfm.poses[id].pose, &expected.pose);
        if missing.contains(id) {
            let turn = rotation_vector(&(got.rotation * expected.rotation.transpose()));
            assert!(
                (got.center - expected.center).norm() < 0.02,
                "{id}: {got:?}"
            );
            assert!(turn.norm() < 0.01, "{id}: {turn}");
        } else {
            assert_eq!(got, expected);
        }
    }
    assert_eq!(fill_missing_poses(&mut sfm), 0);
}

#[test]
fn a_sequence_with_missing_frames_is_left_alone() {
    let mut sfm = video(1..30);
    sfm.views.remove(&(1000 - 15));
    sfm.poses.remove(&(1000 - 20));
    assert!(sequences(&sfm).is_empty());
    assert_eq!(fill_missing_poses(&mut sfm), 0);
}
