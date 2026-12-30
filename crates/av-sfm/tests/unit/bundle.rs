use av_camera::{CameraModel, DistortionKind, UndistortionKind};
use av_features::DescriberType;
use av_mesh::Mesh;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, View};

use super::*;

/// The derivative of `f` at `x` by central differences, a row for each of its values.
fn numeric(x: &[f64], rows: usize, f: impl Fn(&[f64], &mut [f64])) -> Vec<f64> {
    numeric_by(1e-6, x, rows, f)
}

fn numeric_by(step: f64, x: &[f64], rows: usize, f: impl Fn(&[f64], &mut [f64])) -> Vec<f64> {
    let mut out = vec![0.0; rows * x.len()];
    for k in 0..x.len() {
        let h = step * x[k].abs().max(1.0);
        let (mut low, mut high) = (x.to_vec(), x.to_vec());
        low[k] -= h;
        high[k] += h;
        let (mut a, mut b) = (vec![0.0; rows], vec![0.0; rows]);
        f(&low, &mut a);
        f(&high, &mut b);
        for r in 0..rows {
            out[r * x.len() + k] = (b[r] - a[r]) / (2.0 * h);
        }
    }
    out
}

#[test]
fn a_depth_has_the_derivatives_of_its_residual() {
    let cost = Depth { measured: 4.0 };
    let (pose, point) = ([0.3, -0.2, 0.5, 0.4, -0.1, 0.2], [0.5, 0.7, 5.0]);
    let (mut by_pose, mut by_point) = ([0.0; 6], [0.0; 3]);
    let mut residual = [0.0];
    cost.evaluate(
        &[&pose, &point],
        &mut residual,
        Some(&mut [&mut by_pose, &mut by_point]),
    );
    let seen = pose_from(&pose).to_camera(Vector3::from(point));
    assert!((residual[0] - 10.0 * (seen.z - 4.0)).abs() < 1e-12);
    let expected = numeric(&pose, 1, |x, out| cost.evaluate(&[x, &point], out, None));
    close(&by_pose, &expected, "pose");
    let expected = numeric(&point, 1, |x, out| cost.evaluate(&[&pose, x], out, None));
    close(&by_point, &expected, "point");
}

fn close(a: &[f64], b: &[f64], what: &str) {
    for (i, (a, b)) in a.iter().zip(b).enumerate() {
        assert!(
            (a - b).abs() < 1e-5 * a.abs().max(1.0),
            "{what}, {i}: {a} and {b}"
        );
    }
}

/// A camera of every model with every distortion and undistortion it can have.
pub(crate) fn cameras() -> Vec<Intrinsic> {
    use CameraModel::{Equidistant, Equirectangular, Pinhole};
    use DistortionKind::{Brown, Fisheye, Fisheye1, RadialK1, RadialK3, RadialK3Pt};
    use UndistortionKind::{Anamorphic4, Anamorphic4Fisheye, ClassicLd, Radial4};
    let distortions = [
        (None, vec![]),
        (Some(RadialK1), vec![-0.1]),
        (Some(RadialK3), vec![-0.1, 0.02, -0.003]),
        (Some(RadialK3Pt), vec![-0.1, 0.02, -0.003]),
        (Some(Brown), vec![-0.1, 0.02, -0.003, 0.001, -0.002]),
        (Some(Fisheye), vec![0.02, -0.01, 0.003, -0.001]),
        (Some(Fisheye1), vec![0.8]),
    ];
    let undistortions = [
        (None, vec![]),
        (Some(UndistortionKind::RadialK3), vec![-0.1, 0.02, -0.003]),
        (
            Some(Anamorphic4),
            vec![
                0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02,
                0.98,
            ],
        ),
        (Some(ClassicLd), vec![0.05, 1.1, 0.01, -0.02, 0.004]),
        (
            Some(Radial4),
            vec![0.05, 0.004, -0.003, -0.01, 0.002, 0.001, 0.3, 0.02],
        ),
        (
            Some(Anamorphic4Fisheye),
            vec![
                0.03, -0.02, 0.01, 0.015, -0.008, 0.006, 0.004, -0.003, 0.002, 0.001, 0.2, 1.02,
                0.98, 1.5,
            ],
        ),
    ];
    let mut cameras = Vec::new();
    for model in [Pinhole, Equidistant, Equirectangular] {
        for (distortion, params) in &distortions {
            for (undistortion, terms) in &undistortions {
                let mut camera = Intrinsic::new(model, *distortion, *undistortion, 4000, 3000);
                if (camera.distortion.is_none() && distortion.is_some())
                    || (camera.undistortion.is_none() && undistortion.is_some())
                {
                    continue;
                }
                let focal = if model == Equirectangular {
                    640.0
                } else {
                    2300.0
                };
                camera.scale = Vector2::new(focal, focal);
                camera.offset = Vector2::new(-12.0, 4.0);
                if let Some(d) = &mut camera.distortion {
                    d.params.clone_from(params);
                }
                if let Some(u) = &mut camera.undistortion {
                    u.params.clone_from(terms);
                }
                cameras.push(camera);
            }
        }
    }
    assert_eq!(cameras.len(), 7 * 6 + 7 + 1);
    cameras
}

pub(crate) fn name(camera: &Intrinsic) -> String {
    format!(
        "{:?} {:?} {:?}",
        camera.model(),
        camera.distortion.as_ref().map(|d| d.kind),
        camera.undistortion.as_ref().map(|u| u.kind)
    )
}

#[test]
fn the_reprojection_derivatives_are_those_of_its_residual() {
    for camera in cameras() {
        let cost = Reprojection::new(&camera, Vector2::new(2300.0, 1700.0), 3.0);
        let (own, distortion) = camera_values(&camera);
        let parameters: [&[f64]; 4] = [
            &own,
            &distortion,
            &[0.3, -0.7, 0.2, 0.1, -0.4, 0.3],
            &[0.6, -0.2, 2.5],
        ];
        let mut found: Vec<Vec<f64>> = parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
        let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
        cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
        for block in 0..4 {
            let expected = numeric(parameters[block], 2, |x, out| {
                let mut moved = parameters;
                moved[block] = x;
                cost.evaluate(&moved, out, None);
            });
            close(&expected, &found[block], &name(&camera));
        }
    }
}

/// A tilted wall in front of the cameras of [`scene`].
fn wall() -> RayMesh {
    let corners = [[-50.0, -50.0], [50.0, -50.0], [50.0, 50.0], [-50.0, 50.0]];
    RayMesh::new(Mesh {
        points: corners
            .map(|[x, y]| Vector3::new(x, y, 6.0 + 0.2 * x - 0.1 * y))
            .to_vec(),
        triangles: vec![[0, 1, 2], [0, 2, 3]],
    })
}

#[test]
fn the_derivatives_on_a_mesh_are_those_of_its_residual() {
    let empty = RayMesh::new(Mesh {
        points: Vec::new(),
        triangles: Vec::new(),
    });
    // Without a triangle to hit, the plane stands in.
    for (mesh, same_pose) in [(wall(), false), (wall(), true), (empty, false)] {
        for camera in cameras() {
            let cost = OnMesh {
                reprojection: Reprojection::new(&camera, Vector2::new(2300.0, 1700.0), 3.0),
                mesh: &mesh,
                plane: Plane {
                    point: Vector3::new(0.0, 0.0, 5.0),
                    normal: Vector3::new(0.3, 0.1, -1.0).normalize(),
                },
                same_pose,
            };
            let (own, distortion) = camera_values(&camera);
            let mut parameters: Vec<&[f64]> = vec![&own, &distortion];
            parameters.push(&[0.1, -0.2, 0.2, 0.1, -0.4, 0.3]);
            if !same_pose {
                parameters.push(&[-0.1, 0.15, -0.3, -0.5, 0.2, 0.1]);
            }
            parameters.push(&[0.12, -0.07]);
            let mut found: Vec<Vec<f64>> =
                parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
            let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
            cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
            for block in 0..parameters.len() {
                let expected = numeric(parameters[block], 2, |x, out| {
                    let mut moved = parameters.clone();
                    moved[block] = x;
                    cost.evaluate(&moved, out, None);
                });
                let what = format!("{}, block {block}", name(&camera));
                close(&expected, &found[block], &what);
            }
        }
    }
}

#[test]
fn the_survey_derivatives_are_those_of_its_residual() {
    let camera = &cameras()[12];
    let (own, distortion) = camera_values(camera);
    let pose = [0.1, -0.2, 0.2, 0.1, -0.4, 0.3];
    let parameters: [&[f64]; 3] = [&own, &distortion, &pose];
    let position = Vector3::new(0.6, -0.2, 4.0);
    let seen = camera.project(pose_from(&pose).to_camera(position));
    let point = SurveyPoint {
        position,
        // Farther off than the survey was by x, nearer by y.
        observed: seen + Vector2::new(30.0, -5.0),
        residual: Vector2::new(-10.0, 10.0),
    };
    let cost = Survey::new(camera, &point);
    let mut found: Vec<Vec<f64>> = parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
    let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
    let mut residuals = [0.0; 2];
    cost.evaluate(&parameters, &mut residuals, Some(&mut jacobians));
    assert!((residuals[0] - 19.0).abs() < 1e-6 && residuals[1] == 0.0);
    for block in 0..3 {
        let expected = numeric(parameters[block], 2, |x, out| {
            let mut moved = parameters;
            moved[block] = x;
            cost.evaluate(&moved, out, None);
        });
        close(&expected, &found[block], "survey");
    }
}

#[test]
fn the_match_derivatives_are_those_of_its_residual() {
    let all = cameras();
    for (k, camera) in all.iter().enumerate() {
        let next = &all[(k + 1) % all.len()];
        for (other, same_pose) in [(camera, false), (next, false), (next, true)] {
            let same_camera = std::ptr::eq(camera, other);
            let observed = Vector2::new(2300.0, 1700.0);
            let cost = Match {
                first: Projector::new(camera),
                observed: match &camera.undistortion {
                    Some(undistortion) => undistortion.undistort(observed),
                    None => observed,
                },
                second: Reprojection::new(other, Vector2::new(2100.0, 1400.0), 3.0),
                same_camera,
                same_pose,
            };
            let (own, distortion) = camera_values(camera);
            let (other_own, other_distortion) = camera_values(other);
            let mut parameters: Vec<&[f64]> = vec![&own, &distortion];
            if !same_camera {
                parameters.extend([&other_own[..], &other_distortion]);
            }
            parameters.push(&[0.3, -0.7, 0.2, 0.1, -0.4, 0.3]);
            if !same_pose {
                parameters.push(&[0.25, -0.6, 0.3, 5.0, 6.0, 7.0]);
            }
            let mut found: Vec<Vec<f64>> =
                parameters.iter().map(|p| vec![0.0; 2 * p.len()]).collect();
            let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
            cost.evaluate(&parameters, &mut [0.0; 2], Some(&mut jacobians));
            for block in 0..parameters.len() {
                // Distortions are taken off to some 1e-8 only, so by wide steps.
                let expected = numeric_by(1e-3, parameters[block], 2, |x, out| {
                    let mut moved = parameters.clone();
                    moved[block] = x;
                    cost.evaluate(&moved, out, None);
                });
                let what = format!("{} to {}, block {block}", name(camera), name(other));
                for (a, b) in expected.iter().zip(&found[block]) {
                    assert!(
                        (a - b).abs() < 5e-3 * a.abs().max(4.0),
                        "{what}: {a} and {b}"
                    );
                }
            }
        }
    }
}

#[test]
fn the_rotation_derivatives_are_those_of_its_residual() {
    let cost = RelativeRotation {
        second_from_first: rotation_exp(&Vector3::new(0.3, 0.2, -0.1)),
        weight: 57.0,
    };
    for parameters in [
        [&[0.3, -0.7, 0.2][..], &[-0.2, 0.4, 1.3]],
        [&[0.3, -0.7, 0.2, 0.0, 0.0, 0.0], &[0.0; 6]],
    ] {
        let mut found: Vec<Vec<f64>> = parameters.iter().map(|p| vec![0.0; 3 * p.len()]).collect();
        let mut jacobians: Vec<&mut [f64]> = found.iter_mut().map(Vec::as_mut_slice).collect();
        cost.evaluate(&parameters, &mut [0.0; 3], Some(&mut jacobians));
        for block in 0..2 {
            let expected = numeric(parameters[block], 3, |x, out| {
                let mut moved = parameters;
                moved[block] = x;
                cost.evaluate(&moved, out, None);
            });
            close(&expected, &found[block], "rotation");
        }
    }
}

/// Cameras around points, which a wide camera has on all sides.
pub(crate) fn scene(camera: &Intrinsic) -> SfmData {
    let wide = camera.model() == CameraModel::Equirectangular;
    let mut data = SfmData::default();
    data.intrinsics.insert(1, camera.clone());
    for i in 0..8u32 {
        let t = f64::from(i);
        let center = if wide {
            Vector3::new((1.7 * t).sin(), 0.4 * (2.3 * t).cos(), (0.9 * t).cos())
        } else {
            Vector3::new(0.5 * t - 1.75, (1.3 * t).sin(), -0.3 * (0.8 * t).cos())
        };
        let turn = Vector3::new(0.05 * t.sin(), -center.x * 0.12, 0.1 * t.cos());
        let pose = Pose {
            rotation: rotation_exp(&turn),
            center,
        };
        data.poses.insert(
            i,
            CameraPose {
                pose,
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
        data.views.insert(
            i,
            View {
                id: i,
                intrinsic: Some(1),
                pose: Some(i),
                rig: None,
                frame: None,
                image_group: None,
                resection: None,
                independent_pose: true,
                image: ImageInfo::default(),
                ancestors: Vec::new(),
            },
        );
    }
    for k in 0..150u32 {
        let t = f64::from(k);
        let position = if wide {
            let (a, b) = (2.4 * t, 0.9 * (1.1 * t).sin());
            Vector3::new(a.cos() * b.cos(), b.sin(), a.sin() * b.cos()) * (5.0 + t.sin())
        } else {
            Vector3::new(
                3.0 * (0.7 * t).sin(),
                2.0 * (1.9 * t).cos(),
                7.0 + 1.5 * (0.4 * t).sin(),
            )
        };
        let mut landmark = Landmark {
            describer: DescriberType::Sift,
            parallax_robust: false,
            locked: false,
            reference_view: None,
            color: [0; 3],
            position,
            observations: BTreeMap::new(),
        };
        for i in 0..8u32 {
            let seen = camera.project(data.poses[&i].pose.to_camera(position));
            let inside = seen.x > 50.0 && seen.x < 3950.0 && seen.y > 50.0 && seen.y < 2950.0;
            if inside {
                let observation = Observation {
                    position: seen,
                    scale: 1.0,
                    ..Observation::default()
                };
                landmark.observations.insert(i, observation);
            }
        }
        if landmark.observations.len() > 2 {
            data.landmarks.insert(k, landmark);
        }
    }
    assert!(
        data.landmarks.len() > 100,
        "{}: {}",
        name(camera),
        data.landmarks.len()
    );
    data
}

#[test]
fn a_disturbed_scene_is_put_right_with_every_camera() {
    cameras().into_par_iter().for_each(|camera| {
        let mut data = scene(&camera);
        for (i, pose) in data.poses.iter_mut() {
            let t = f64::from(*i);
            pose.pose.center += Vector3::new(t.sin(), (2.0 * t).cos(), (3.0 * t).sin()) * 0.01;
            pose.pose.rotation *= rotation_exp(&(Vector3::new(t.cos(), t.sin(), -t.cos()) * 0.003));
        }
        for (k, landmark) in data.landmarks.iter_mut() {
            let t = f64::from(*k);
            landmark.position += Vector3::new((5.0 * t).sin(), (3.0 * t).cos(), t.sin()) * 0.01;
        }
        let intrinsic = data.intrinsics.get_mut(&1).unwrap();
        // A 360 degree camera's image size says what its scale is.
        if camera.model() == CameraModel::Equirectangular {
            intrinsic.locked = true;
        } else {
            intrinsic.scale *= 1.01;
            intrinsic.offset += Vector2::new(5.0, -3.0);
        }
        if let Some(d) = &mut intrinsic.distortion {
            d.params.iter_mut().for_each(|k| *k *= 0.9);
        }
        let options = BundleOptions {
            max_iterations: 200,
            ..BundleOptions::default()
        };
        let summary = adjust(&mut data, &options, &States::default()).unwrap();
        let error = (2.0 * summary.final_cost / summary.residuals as f64).sqrt();
        assert!(
            summary.initial_cost > 1e3 && error < 1e-2,
            "{}: from {} to {} pixels",
            name(&camera),
            summary.initial_cost,
            error
        );
    });
}

#[test]
fn a_pose_step_has_the_derivative_it_says() {
    for turn in [[0.0, 0.0, 0.0], [0.4, -1.3, 2.1]] {
        let x = [turn[0], turn[1], turn[2], 1.0, -2.0, 0.5];
        for (rotation_locked, center_locked) in [(false, false), (false, true), (true, false)] {
            let frame = PoseFrame {
                rotation_locked,
                center_locked,
            };
            let width = frame.tangent_size();
            let mut found = vec![1.0; 6 * width];
            frame.plus_jacobian(&x, &mut found);
            let expected = numeric(&vec![0.0; width], 6, |delta, out| {
                frame.plus(&x, delta, out);
            });
            close(&expected, &found, "pose");
        }
    }
}

#[test]
fn a_rotation_and_its_vector_agree() {
    // The last two are past a right angle, where the trace is negative.
    for turn in [
        [0.0, 0.0, 0.0],
        [0.1, 0.2, -0.3],
        [3.0, 0.1, 0.2],
        [0.1, -2.9, 0.4],
    ] {
        let vector = Vector3::from_column_slice(&turn);
        let found = rotation_vector(&rotation_exp(&vector));
        assert!((found - vector).norm() < 1e-12, "{turn:?}: {found}");
    }
}
