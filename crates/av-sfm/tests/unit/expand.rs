use av_camera::{CameraModel, DistortionKind, Intrinsic, UndistortionKind};
use av_matching::tracks::{Observation, StoredTrack, per_view};
use nalgebra::Vector3;

use super::*;
use crate::bootstrap::{best_depth_pair, start_from_depths};
use crate::bundle::tests::{cameras as every_camera, name, scene};
use crate::relative_pose::RelativePose;

#[test]
fn a_scene_grows_from_two_views_with_all_kinds_of_cameras() {
    // One for each way of projecting. All of `every_camera` pass, but take 40 s.
    let kinds = [
        (CameraModel::Pinhole, Some(DistortionKind::Brown), None),
        (CameraModel::Pinhole, Some(DistortionKind::Fisheye), None),
        (
            CameraModel::Pinhole,
            None,
            Some(UndistortionKind::Anamorphic4),
        ),
        (
            CameraModel::Equidistant,
            Some(DistortionKind::RadialK3Pt),
            None,
        ),
        (CameraModel::Equirectangular, None, None),
    ];
    let mut chosen = every_camera();
    chosen.retain(|camera| {
        let distortion = camera.distortion.as_ref().map(|d| d.kind);
        let undistortion = camera.undistortion.as_ref().map(|u| u.kind);
        kinds.contains(&(camera.model(), distortion, undistortion))
    });
    assert_eq!(chosen.len(), kinds.len());
    chosen.into_par_iter().for_each(|camera| {
        let mut sfm = scene(&camera);
        let expected = sfm.landmarks.len();
        for view in sfm.views.values_mut() {
            view.image.width = 4000;
            view.image.height = 3000;
        }
        let all: StoredTracks = std::mem::take(&mut sfm.landmarks)
            .into_iter()
            .map(|(id, landmark)| {
                let observations = landmark
                    .observations
                    .iter()
                    .map(|(&view, o)| {
                        let seen = Observation {
                            feature: id,
                            coords: o.position.into(),
                            scale: 1.0,
                            depth: -1.0,
                        };
                        (view, seen)
                    })
                    .collect();
                let track = StoredTrack {
                    describer: landmark.describer,
                    observations,
                };
                (id as usize, track)
            })
            .collect();
        let truth = std::mem::take(&mut sfm.poses);
        sfm.poses
            .extend(truth.into_iter().filter(|(id, _)| [2, 5].contains(id)));

        let mut options = Options::default();
        options.resection.iterations = 512;
        let per_view = per_view(&all);
        let tracks = Tracks {
            all: &all,
            per_view: &per_view,
        };
        expand(&mut sfm, &tracks, &options, &Progress::new("")).unwrap();

        let what = name(&camera);
        assert_eq!(sfm.poses.len(), 8, "{what}");
        assert!(
            sfm.landmarks.len() * 20 >= expected * 19,
            "{what}: {} of {expected} landmarks",
            sfm.landmarks.len()
        );
        let cameras = cameras(&sfm);
        for landmark in sfm.landmarks.values() {
            for (view, o) in &landmark.observations {
                let camera = &cameras[view];
                let seen = camera.pose.to_camera(landmark.position);
                let error = (camera.intrinsic.project(seen) - o.position).norm();
                assert!(error < 0.05, "{what}: {error} pixels");
            }
        }
    });
}

/// One camera known on a mesh, and the others a hair's breadth away, where points cannot be
/// triangulated: all are found where they are.
#[test]
fn a_scene_grows_on_a_mesh_from_one_view() {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
    camera.scale = Vector2::new(3000.0, 3000.0);
    let mut truth = scene(&camera);
    for pose in truth.poses.values_mut() {
        pose.pose.center *= 0.02;
    }
    // Hills, each step 0.25 wide.
    let height = |i: u32, j: u32| {
        let (x, y) = (f64::from(i) * 0.25 - 8.0, f64::from(j) * 0.25 - 8.0);
        Vector3::new(x, y, 7.0 + (1.1 * x).sin() + 0.7 * (1.7 * y).cos())
    };
    let points = (0..65 * 65).map(|k| height(k % 65, k / 65)).collect();
    let triangles = (0..65 * 64u32)
        .filter(|k| k % 65 != 64)
        .flat_map(|k| [[k, k + 1, k + 65], [k + 1, k + 66, k + 65]])
        .collect();
    let mesh = RayMesh::new(av_mesh::Mesh { points, triangles });

    let cameras = cameras(&truth);
    let mut all = StoredTracks::new();
    for k in 0..400u32 {
        let pixel = [
            f64::from(k * 1237 % 3900) + 50.0,
            f64::from(k * 811 % 2900) + 50.0,
        ];
        let first = &cameras[&(k % 8)];
        let point = triangulation::point_on(&mesh, first, pixel.into()).unwrap();
        let observations = (cameras.iter())
            .filter_map(|(&view, camera)| {
                let seen = camera.intrinsic.project(camera.pose.to_camera(point));
                let inside = seen.x > 0.0 && seen.x < 4000.0 && seen.y > 0.0 && seen.y < 3000.0;
                let noise = Vector2::new(f64::from(k * 7 + view).sin(), f64::from(k).cos());
                let o = Observation {
                    feature: k,
                    coords: (seen + noise * 0.2).into(),
                    scale: 1.0,
                    depth: -1.0,
                };
                inside.then_some((view, o))
            })
            .collect();
        let track = StoredTrack {
            describer: av_features::DescriberType::Sift,
            observations,
        };
        all.insert(k as usize, track);
    }
    let per_view = per_view(&all);
    let tracks = Tracks {
        all: &all,
        per_view: &per_view,
    };
    let mut start = truth.clone();
    start.landmarks.clear();
    start.poses.retain(|&id, _| id == 3);
    // As sfmPoseInjecting has it: alone, the view has too few points to keep its pose. Were it
    // not locked, all could slide along the mesh together, so little does the parallax hold.
    let known = start.poses.get_mut(&3).unwrap();
    known.removable = false;
    known.locked = true;
    for view in start.views.values_mut() {
        view.image.width = 4000;
        view.image.height = 3000;
    }
    crate::bootstrap::start_on(&mesh, &mut start, &tracks, &[3]);
    assert!(start.landmarks.len() > 200);

    let check = |sfm: &SfmData, allowed: f64| {
        assert_eq!(sfm.poses.len(), truth.poses.len());
        let held = sfm
            .landmarks
            .values()
            .filter(|l| l.reference_view.is_some());
        assert!(held.count() > 200);
        for (id, found) in &sfm.poses {
            let error = (found.pose.center - truth.poses[id].pose.center).norm();
            assert!(error < allowed, "{id}: {error}");
        }
    };
    let mut options = Options::default();
    options.resection.iterations = 512;
    let progress = Progress::new("");
    let mut sfm = start.clone();
    expand_on(Some(&mesh), &mut sfm, &tracks, &options, &progress).unwrap();
    check(&sfm, 5e-3);

    // The same from a pair.
    let pair = RelativePose {
        reference: 1,
        next: 3,
        rotation: [0.0; 3],
        translation: [0.0; 3],
        score: 0.0,
        error_max: 0.0,
    };
    assert!(crate::bootstrap::add_second(&mut start, &tracks, &pair, 1).unwrap());
    assert!(start.landmarks.values().all(|l| l.observations.len() == 2));
    let error = start.poses[&1].pose.center - truth.poses[&1].pose.center;
    assert!(error.norm() < 1e-2, "{error}");
}

/// Cameras a hair's breadth apart, where points cannot be triangulated: with depths that are
/// a little off the scene is found all the same, and in the depths' units.
#[test]
fn a_scene_grows_from_depths_without_parallax() {
    let mut camera = Intrinsic::new(CameraModel::Pinhole, None, None, 4000, 3000);
    camera.scale = Vector2::new(3000.0, 3000.0);
    let mut sfm = scene(&camera);
    let mut truth = std::mem::take(&mut sfm.poses);
    let middle = truth[&0].pose.center;
    for camera in truth.values_mut() {
        camera.pose.center = middle + (camera.pose.center - middle) * 0.01;
    }
    for view in sfm.views.values_mut() {
        view.image.width = 4000;
        view.image.height = 3000;
    }
    let mut all = StoredTracks::new();
    for (id, landmark) in std::mem::take(&mut sfm.landmarks) {
        let observations = (landmark.observations.keys())
            .filter_map(|&view| {
                let pose = &truth[&sfm.views[&view].pose?].pose;
                let seen = pose.to_camera(landmark.position);
                let off = 1.0 + 0.02 * f64::from(id * 7 + view * 3).sin();
                let o = Observation {
                    feature: id,
                    coords: camera.project(seen).into(),
                    scale: 1.0,
                    depth: seen.z * off,
                };
                Some((view, o))
            })
            .collect();
        let describer = landmark.describer;
        let track = StoredTrack {
            describer,
            observations,
        };
        all.insert(id as usize, track);
    }
    let pairs: Vec<_> = (sfm.views.keys())
        .flat_map(|&a| sfm.views.keys().map(move |&b| (a, b)))
        .filter(|(a, b)| a < b)
        .map(|(reference, next)| RelativePose {
            reference,
            next,
            rotation: [0.0; 3],
            translation: [0.0; 3],
            score: 0.0,
            error_max: 0.0,
        })
        .collect();
    let per_view = per_view(&all);
    let tracks = Tracks {
        all: &all,
        per_view: &per_view,
    };
    let progress = Progress::new("");
    let pair = best_depth_pair(&sfm, &tracks, &pairs, 1, &progress).unwrap();
    assert!(start_from_depths(&mut sfm, &tracks, pair.unwrap(), 1).unwrap());
    assert_eq!(sfm.poses.len(), 2);
    let mut options = Options::default();
    options.resection.iterations = 512;
    options.min_landmark_angle = 0.5;
    expand(&mut sfm, &tracks, &options, &progress).unwrap();
    assert_eq!(sfm.poses.len(), truth.len());

    let first = pair.unwrap().reference;
    let pose_of = |view: IndexT| sfm.views[&view].pose.unwrap();
    let from = &truth[&pose_of(first)].pose;
    let own = &sfm.poses[&pose_of(first)].pose;
    for (id, found) in &sfm.poses {
        let expected = from.to_camera(truth[id].pose.center);
        let error = (own.to_camera(found.pose.center) - expected).norm();
        assert!(error < 0.01, "{id}: {error} of {}", expected.norm());
    }
}
