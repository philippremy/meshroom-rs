use av_camera::{CameraModel, Intrinsic};
use av_features::DescriberType;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, Pose, View};
use nalgebra::{Vector2, Vector3};

use super::*;

#[test]
fn box_stats_as_upstream() {
    let stats = BoxStats::of([5.0, 1.0, 4.0, 2.0, 3.0]);
    assert_eq!(
        stats,
        BoxStats {
            min: 1.0,
            max: 5.0,
            mean: 3.0,
            median: 3.0,
            first_quartile: 2.0,
            third_quartile: 4.0,
        }
    );
    assert_eq!(BoxStats::of([]), BoxStats::default());
}

#[test]
fn histogram_as_upstream() {
    let mut histogram = Histogram::new(0.0, 2.0, 4);
    for x in [-1.0, 0.0, 0.49, 0.5, 1.99, 2.0, 2.5] {
        histogram.add(x);
    }
    assert_eq!(histogram.bins, [2, 1, 0, 2]);
    assert_eq!((histogram.underflow, histogram.overflow), (1, 1));
    assert_eq!(histogram.bin_starts(), [0.0, 0.5, 1.0, 1.5]);
    let averaged = Histogram {
        bins: vec![3, 4, 5],
        ..Histogram::new(0.0, 1.0, 3)
    }
    .averaged(2);
    assert_eq!(averaged.bins, [2, 2, 3]);
}

/// Three views looking down z from x = -1, 0 and 1; landmarks on the
/// plane z = 10, seen with a residual of `error` pixels in x.
fn scene(error: f64) -> SfmData {
    let mut sfm = SfmData::default();
    let camera = Intrinsic::new(CameraModel::Pinhole, None, None, 1000, 1000);
    sfm.intrinsics.insert(1, camera);
    for id in 0..3 {
        sfm.views.insert(
            id,
            View {
                id,
                pose: Some(id),
                rig: None,
                frame: None,
                image_group: None,
                intrinsic: Some(1),
                resection: None,
                independent_pose: true,
                image: ImageInfo::default(),
                ancestors: Vec::new(),
            },
        );
        let pose = Pose {
            center: Vector3::new(id as f64 - 1.0, 0.0, 0.0),
            ..Pose::default()
        };
        sfm.poses.insert(
            id,
            CameraPose {
                pose,
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
    }
    // A fourth view without a pose: not a camera.
    let mut lost = sfm.views[&0].clone();
    lost.id = 3;
    lost.pose = None;
    sfm.views.insert(3, lost);
    let views_of = [vec![0, 1, 2], vec![0, 1], vec![1, 2]];
    for (id, views) in views_of.iter().enumerate() {
        let position = Vector3::new(id as f64, 1.0, 10.0);
        let observations = views
            .iter()
            .map(|&v| {
                let (intrinsic, pose) = sfm.camera(&sfm.views[&v]).unwrap();
                let seen = intrinsic.project(pose.to_camera(position));
                let observation = Observation {
                    position: seen + Vector2::new(error, 0.0),
                    scale: 1.5 + v as f64,
                    ..Observation::default()
                };
                (v, observation)
            })
            .collect();
        sfm.landmarks.insert(
            id as IndexT,
            Landmark {
                describer: DescriberType::Sift,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [0; 3],
                position,
                observations,
            },
        );
    }
    sfm
}

#[test]
fn statistics_of_a_scene() {
    let sfm = scene(0.5);
    let all = BTreeSet::new();
    assert_eq!(camera_count(&sfm), 3);
    assert_eq!(landmarks_per_view(&sfm), [2, 3, 2, 0]);

    let (stats, histogram) = residuals_histogram(&sfm, &all);
    assert!((stats.max - 0.5).abs() < 1e-9 && (stats.min - 0.5).abs() < 1e-9);
    // Up to 1 pixel, in fifths: every residual in the third bin.
    assert_eq!(histogram.bins, [0, 0, 7, 0, 0]);

    let (stats, histogram) = observation_lengths_histogram(&sfm, &BTreeSet::from([2]));
    assert_eq!((stats.min, stats.max), (2.0, 3.0));
    assert_eq!(histogram.bins, [0, 0, 1, 1]);

    let (stats, histogram) = scale_histogram(&sfm, &BTreeSet::from([0]));
    assert_eq!((stats.min, stats.max), (1.5, 1.5));
    assert_eq!(histogram.bins, [0, 0, 2]);

    let per_view = residuals_per_view(&sfm);
    assert_eq!(per_view.len(), 4);
    assert!((per_view[1].mean - 0.5).abs() < 1e-9);
    assert_eq!(per_view[3], BoxStats::default());
    let lengths = observation_lengths_per_view(&sfm);
    assert_eq!((lengths[0].min, lengths[0].max), (2.0, 3.0));
    assert_eq!(lengths[3], BoxStats::default());
}

#[test]
fn nothing_without_landmarks() {
    let mut sfm = scene(0.0);
    sfm.landmarks.clear();
    assert!(landmarks_per_view(&sfm).is_empty());
    assert!(residuals_per_view(&sfm).is_empty());
    assert_eq!(
        residuals_histogram(&sfm, &BTreeSet::new()).1,
        Histogram::default()
    );
}
