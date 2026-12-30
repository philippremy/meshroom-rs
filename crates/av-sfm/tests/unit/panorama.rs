use av_camera::{CameraModel, DistortionKind, rotation_exp};
use av_features::PointFeature;
use av_matching::matches::IndMatch;
use av_sfmdata::{ImageInfo, View};

use super::*;

const KIND: DescriberType = DescriberType::Sift;

fn options(relative: RelativeRotation) -> Options {
    Options {
        averaging: Method::L2,
        relative,
        weighted: true,
        lock_intrinsics: false,
        max_angle_to_prior: 20.0,
        max_angle_to_prior_refined: 2.0,
        refine_with_focal: true,
        refine_with_focal_and_distortion: true,
        seed: Mt19937::DEFAULT_SEED,
    }
}

fn camera(model: CameraModel) -> Intrinsic {
    let mut camera = Intrinsic::new(model, Some(DistortionKind::RadialK3), None, 4000, 3000);
    camera.scale = Vector2::new(2400.0, 2400.0);
    camera.offset = Vector2::new(20.0, -10.0);
    if let Some(d) = &mut camera.distortion {
        d.params = vec![-0.05, 0.01, 0.0];
    }
    camera
}

/// Two rows of six views around the horizon that see points at infinity, with one match in
/// eight wrong.
fn scene(camera: &Intrinsic) -> (SfmData, Features, PairwiseMatches) {
    let mut sfm = SfmData::default();
    sfm.intrinsics.insert(7, camera.clone());
    let mut features = Features::new();
    let mut numbers: BTreeMap<IndexT, BTreeMap<usize, u32>> = BTreeMap::new();
    for k in 0..12u32 {
        let yaw = f64::from(k % 6) * 60f64.to_radians();
        let pitch = if k < 6 { 0.25 } else { -0.3 };
        let rotation = rotation_exp(&Vector3::new(pitch, 0.0, 0.05))
            * rotation_exp(&Vector3::new(0.0, -yaw, 0.0));
        let (view, pose) = (100 + k, 200 + k);
        sfm.poses.insert(pose, turned(rotation));
        sfm.views.insert(
            view,
            View {
                id: view,
                pose: Some(pose),
                rig: None,
                frame: None,
                image_group: None,
                intrinsic: Some(7),
                resection: None,
                independent_pose: true,
                image: ImageInfo::default(),
                ancestors: Vec::new(),
            },
        );
        let mut list = Vec::new();
        for point in 0..1200usize {
            // Points spread evenly over the sphere.
            let t = point as f64;
            let y = 1.0 - 2.0 * (t + 0.5) / 1200.0;
            let around = 2.399_963 * t;
            let across = (1.0 - y * y).sqrt();
            let at = rotation * Vector3::new(across * around.cos(), y, across * around.sin());
            if at.z < 0.3 {
                continue;
            }
            let seen = camera.project(at);
            if seen.x < 0.0 || seen.y < 0.0 || seen.x > 4000.0 || seen.y > 3000.0 {
                continue;
            }
            numbers
                .entry(view)
                .or_default()
                .insert(point, list.len() as u32);
            list.push(PointFeature {
                x: seen.x as f32,
                y: seen.y as f32,
                scale: 1.0,
                orientation: 0.0,
            });
        }
        features.insert((view, KIND), list);
    }
    let mut matches = PairwiseMatches::new();
    for (&a, in_a) in &numbers {
        for (&b, in_b) in numbers.range(a + 1..) {
            let mut list: Vec<IndMatch> = in_a
                .iter()
                .filter_map(|(point, &i)| {
                    Some(IndMatch {
                        i,
                        j: *in_b.get(point)?,
                        ratio: 0.0,
                    })
                })
                .collect();
            if list.len() < 20 {
                continue;
            }
            let count = list.len();
            for k in (0..count).step_by(8) {
                list[k].j = list[(k + count / 2 + 1) % count].j;
            }
            matches.insert((a, b), BTreeMap::from([(KIND, list)]));
        }
    }
    (sfm, features, matches)
}

/// The largest angle between the poses and those meant, once turned together, in degrees.
fn error(sfm: &SfmData, meant: &SfmData) -> f64 {
    let (id, first) = sfm.poses.first_key_value().unwrap();
    let shift = first.pose.rotation.transpose() * meant.poses[id].pose.rotation;
    sfm.poses
        .iter()
        .map(|(id, camera)| {
            let meant = meant.poses[id].pose.rotation;
            rotation_vector(&(camera.pose.rotation * shift * meant.transpose())).norm()
        })
        .fold(0.0, f64::max)
        .to_degrees()
}

#[test]
fn a_panorama_is_found_from_its_matches() {
    for (model, relative) in [
        (CameraModel::Pinhole, RelativeRotation::Rotation),
        (CameraModel::Pinhole, RelativeRotation::Homography),
        (CameraModel::Pinhole, RelativeRotation::Essential),
        (CameraModel::Equidistant, RelativeRotation::Rotation),
    ] {
        let meant = camera(model);
        let (truth, features, matches) = scene(&meant);
        let options = options(relative);
        let mut sfm = truth.clone();
        sfm.poses.clear();
        // Not quite the camera that took them.
        let start = sfm.intrinsics.get_mut(&7).unwrap();
        start.scale *= 1.02;
        start.offset = Vector2::zeros();
        start.distortion.as_mut().unwrap().params = vec![0.0; 3];

        orient(&mut sfm, &features, &matches, &options, &Progress::new("")).unwrap();
        assert_eq!(sfm.poses.len(), 12);
        let coarse = error(&sfm, &truth);
        assert!(coarse < 8.0, "{model:?} {relative:?}: {coarse}");
        adjust(
            &mut sfm,
            &BTreeMap::new(),
            &features,
            &matches,
            &options,
            &Progress::new(""),
        )
        .unwrap();
        let fine = error(&sfm, &truth);
        assert!(fine < 0.02, "{model:?} {relative:?}: {fine}");
        let found = &sfm.intrinsics[&7];
        assert!(
            (found.scale.x / meant.scale.x - 1.0).abs() < 2e-3
                && (found.offset - meant.offset).norm() < 3.0,
            "{found:?}"
        );

        build_landmarks(&mut sfm);
        assert_eq!(sfm.landmarks.len(), sfm.constraints_2d.len());
        assert!(sfm.landmarks.values().all(|l| l.position.norm() > 0.98));
    }
}

#[test]
fn given_rotations_are_kept_to() {
    let (truth, features, mut matches) = scene(&camera(CameraModel::Pinhole));
    let options = options(RelativeRotation::Rotation);
    // Nothing but its pose connects this view.
    matches.retain(|(a, b), _| *a != 105 && *b != 105);
    let mut sfm = truth.clone();
    for (k, camera) in sfm.poses.values_mut().enumerate() {
        let t = k as f64;
        let off = Vector3::new(t.sin(), t.cos(), 0.0) * 0.3f64.to_radians();
        camera.pose.rotation = rotation_exp(&off) * camera.pose.rotation;
    }
    let priors = sfm.poses.clone();
    orient(&mut sfm, &features, &matches, &options, &Progress::new("")).unwrap();
    assert_eq!(sfm.poses.len(), 12);
    adjust(
        &mut sfm,
        &priors,
        &features,
        &matches,
        &options,
        &Progress::new(""),
    )
    .unwrap();
    assert!(error(&sfm, &truth) < 0.7);
    assert_eq!(sfm.rotation_priors.len(), 12 * 11);
}
