use av_camera::{CameraModel, DistortionKind, rotation_exp, rotation_log, rotation_vector};
use av_features::DescriberType;
use av_matching::tracks::{self, StoredTracks};
use av_sfmdata::{ImageInfo, View};

use super::*;

const VIEWS: u32 = 24;

fn options() -> Options {
    Options {
        max_reprojection_error: 4.0,
        min_inliers: 35,
        iterations: 1024,
        outlier_threshold: 2.0,
        min_observations: 2,
        seed: Mt19937::DEFAULT_SEED,
    }
}

/// The ids do not follow the order in which the views were taken.
fn id(number: u32) -> IndexT {
    1000 + number * 7 % VIEWS
}

fn rotation(number: u32) -> Matrix3<f64> {
    let t = f64::from(number);
    rotation_exp(&Vector3::new(0.2 * (0.7 * t).sin(), 0.0, 0.02))
        * rotation_exp(&Vector3::new(0.0, -0.18 * t, 0.0))
}

/// Views that turn by some 240 degrees, and tracks of which one in ten is wrong in a view.
fn scene(model: CameraModel) -> (SfmData, StoredTracks) {
    let mut camera = Intrinsic::new(model, Some(DistortionKind::RadialK3), None, 1200, 800);
    camera.scale = Vector2::new(1000.0, 1000.0);
    camera.offset = Vector2::new(6.0, -4.0);
    camera.distortion.as_mut().unwrap().params = vec![-0.03, 0.01, 0.0];

    let mut sfm = SfmData::default();
    let mut all = StoredTracks::new();
    for number in 0..VIEWS {
        let view = View {
            id: id(number),
            pose: Some(id(number)),
            rig: None,
            frame: None,
            image_group: None,
            intrinsic: Some(7),
            resection: None,
            independent_pose: true,
            image: ImageInfo::default(),
            ancestors: Vec::new(),
        };
        sfm.views.insert(id(number), view);
        sfm.poses.insert(id(number), turned(rotation(number)));
    }
    for point in 0..4000usize {
        let t = point as f64;
        let y = 1.0 - 2.0 * (t + 0.5) / 4000.0;
        let (around, across) = (2.399_963 * t, (1.0 - y * y).sqrt());
        let direction = Vector3::new(across * around.cos(), y, across * around.sin());
        let mut observations = Vec::new();
        for number in 0..VIEWS {
            let at = rotation(number) * direction;
            if at.z < 0.3 {
                continue;
            }
            let mut seen = camera.project(at);
            if seen.x < 0.0 || seen.y < 0.0 || seen.x > 1200.0 || seen.y > 800.0 {
                continue;
            }
            // Less than a pixel of noise.
            let noise = |k: f64| 0.6 * (((t * 12.9 + f64::from(number) * k).sin() * 4e4).fract());
            seen += Vector2::new(noise(78.2), noise(37.7));
            if point % 10 == 0 && observations.len() == 1 {
                seen += Vector2::new(60.0, -45.0);
            }
            let observation = tracks::Observation {
                feature: point as u32,
                coords: seen.into(),
                scale: 1.0,
                depth: -1.0,
            };
            observations.push((id(number), observation));
        }
        if observations.len() >= 2 {
            observations.sort_by_key(|o| o.0);
            let describer = DescriberType::Sift;
            let track = StoredTrack {
                describer,
                observations,
            };
            all.insert(point, track);
        }
    }
    // Not quite the camera that took them.
    camera.scale *= 1.003;
    camera.offset = Vector2::zeros();
    camera.distortion.as_mut().unwrap().params = vec![0.0; 3];
    sfm.intrinsics.insert(7, camera);
    (sfm, all)
}

/// The largest angle between the poses and those meant, once turned together, in degrees.
fn error(sfm: &SfmData) -> f64 {
    let shift = sfm.poses[&id(0)].pose.rotation.transpose() * rotation(0);
    let off = |number: u32| {
        let found = sfm.poses[&id(number)].pose.rotation * shift;
        rotation_vector(&(found * rotation(number).transpose())).norm()
    };
    (0..VIEWS).map(off).fold(0.0, f64::max).to_degrees()
}

fn finish(sfm: &mut SfmData, tracks: &Tracks, model: CameraModel) {
    expand(sfm, tracks, &options(), &Progress::new("")).unwrap();
    assert_eq!(sfm.poses.len(), VIEWS as usize);
    refine(sfm, &options(), &Progress::new("")).unwrap();
    let off = error(sfm);
    // As much as the noise makes; without it nothing is off.
    assert!(off < 0.12, "{model:?}: {off}");
    let focal = sfm.intrinsics[&7].scale.x;
    assert!((focal - 1000.0).abs() < 1.0, "{model:?}: {focal}");
    // The wrong observations are gone and most others there, whatever the ids. The robust
    // estimation leaves out some for their noise.
    let count =
        |views: &dyn Fn(&IndexT) -> usize| -> usize { sfm.landmarks.keys().map(views).sum() };
    let found = count(&|id| sfm.landmarks[id].observations.len());
    let seen = count(&|id| {
        let wrong = usize::from(id % 10 == 0);
        tracks.all[&(*id as usize)].observations.len() - wrong
    });
    assert!(
        found <= seen + 2 && found * 100 >= seen * 90,
        "{found} of {seen}"
    );
}

#[test]
fn a_turning_camera_is_followed() {
    for model in [CameraModel::Pinhole, CameraModel::Equidistant] {
        let (mut sfm, all) = scene(model);
        let per_view = tracks::per_view(&all);
        let tracks = Tracks {
            all: &all,
            per_view: &per_view,
        };
        let poses = std::mem::take(&mut sfm.poses);
        let between = rotation(9) * rotation(8).transpose();
        let pair = RelativePose {
            reference: id(8),
            next: id(9),
            rotation: rotation_log(&between).into(),
            translation: [0.0; 3],
            score: 1.0,
            error_max: 1e-3,
        };
        start(&mut sfm, &tracks, &pair, 4.0).unwrap();
        finish(&mut sfm, &tracks, model);

        // Again from some of the poses.
        let known = poses.into_iter().filter(|(id, _)| id % 3 == 0);
        sfm.poses = known.collect();
        rebuild(&mut sfm, &tracks, 4.0);
        assert!(sfm.landmarks.values().any(|l| l.observations.len() > 2));
        finish(&mut sfm, &tracks, model);
    }
}

#[test]
fn what_is_behind_a_camera_is_not_seen() {
    let camera = Intrinsic::new(CameraModel::Pinhole, None, None, 1200, 800);
    let middle = camera.project(Vector3::z());
    assert!(sees(&camera, Vector3::z(), middle, 1.0));
    assert!(!sees(&camera, -Vector3::z(), middle, 1.0));
}
