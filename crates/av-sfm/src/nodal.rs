//! Structure from motion for a camera that only turns. Its points are directions: they are kept
//! at a distance of 1 from the camera, which is at the origin.

use std::collections::{BTreeMap, BTreeSet};

use av_camera::{Intrinsic, Projection};
use av_core::IndexT;
use av_matching::tracks::StoredTrack;
use av_multiview::kernels::RotationKernel;
use av_numeric::random::Mt19937;
use av_robust::acransac;
use av_sfmdata::{CameraPose, Landmark, Observation, Pose, SfmData};
use av_system::progress::Progress;
use nalgebra::{Matrix3, Vector2, Vector3};

use crate::bootstrap::{self, Tracks};
use crate::bundle::{self, BundleOptions, States};
use crate::filters::remove_far_observations;
use crate::relative_pose::RelativePose;

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// How far, in pixels, a view may see a new point from where another view has it.
    pub max_reprojection_error: f64,
    /// Fewest points that must fit a view's rotation.
    pub min_inliers: usize,
    /// Of the robust estimation.
    pub iterations: usize,
    /// The largest error after an adjustment, in feature scales.
    pub outlier_threshold: f64,
    /// Fewest observations of a landmark that is kept.
    pub min_observations: usize,
    pub seed: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Start(#[from] bootstrap::Error),
    #[error(transparent)]
    Bundle(#[from] bundle::Error),
    #[error("the bundle adjustment failed")]
    Adjustment,
    #[error("no point is seen by enough views")]
    NoLandmarks,
}

/// Whether the camera sees the point, given in its own frame, within `limit` pixels of where
/// it observed it.
fn sees(camera: &Intrinsic, point: Vector3<f64>, observed: Vector2<f64>, limit: f64) -> bool {
    let in_front = match camera.projection {
        Projection::Pinhole => point.z > 0.0,
        _ => camera.back_project(observed).dot(&point) > 0.0,
    };
    in_front && (camera.project_ideal(point) - camera.undistorted_pixel(observed)).norm() <= limit
}

fn turned(rotation: Matrix3<f64>) -> CameraPose {
    CameraPose {
        pose: Pose {
            rotation,
            center: Vector3::zeros(),
        },
        locked: false,
        rotation_only: false,
        removable: true,
        uncertainty: [0.0; 6],
    }
}

fn observation(track: &StoredTrack, view: IndexT) -> Option<Observation> {
    let o = track.observation(view)?;
    Some(Observation {
        feature: Some(o.feature),
        position: o.coords.into(),
        scale: o.scale,
        ..Observation::default()
    })
}

fn landmark(
    track: &StoredTrack,
    position: Vector3<f64>,
    views: impl IntoIterator<Item = IndexT>,
) -> Landmark {
    Landmark {
        describer: track.describer,
        parallax_robust: false,
        locked: false,
        reference_view: None,
        color: [255; 3],
        position,
        observations: views
            .into_iter()
            .filter_map(|view| Some((view, observation(track, view)?)))
            .collect(),
    }
}

/// The views with a camera and a pose.
fn posed(sfm: &SfmData) -> BTreeSet<IndexT> {
    let views = sfm.views.iter();
    views
        .filter(|(_, view)| sfm.camera(view).is_some())
        .map(|(&id, _)| id)
        .collect()
}

/// Gives the two views of the pair their rotations, that of the reference being none, and adds
/// a landmark for every track that both see where the rotation takes it.
pub fn start(
    sfm: &mut SfmData,
    tracks: &Tracks,
    pair: &RelativePose,
    max_reprojection_error: f64,
) -> Result<(), Error> {
    let reference = bootstrap::Side::new(sfm, pair.reference)?;
    let next = bootstrap::Side::new(sfm, pair.next)?;
    let rotation = pair.rotation_matrix();
    let mut landmarks = Vec::new();
    for (number, track) in tracks.common(pair.reference, pair.next) {
        let (Some(ray), Some(seen)) = (reference.ray(track), next.position(track)) else {
            continue;
        };
        if sees(next.camera, rotation * ray, seen, max_reprojection_error) {
            let landmark = landmark(track, ray, [pair.reference, pair.next]);
            landmarks.push((number as IndexT, landmark));
        }
    }
    let ids = [reference.pose_id, next.pose_id];
    sfm.poses.insert(ids[0], turned(Matrix3::identity()));
    sfm.poses.insert(ids[1], turned(rotation));
    sfm.landmarks.extend(landmarks);
    Ok(())
}

/// How many landmarks each view without a pose sees.
struct Candidates(BTreeMap<IndexT, usize>);

impl Candidates {
    fn new(sfm: &SfmData, tracks: &Tracks) -> Self {
        let views = sfm.views.iter();
        let without_pose = views
            .filter(|(_, view)| sfm.camera(view).is_none())
            // Without a camera or the id of a pose a view cannot be given one.
            .filter(|&(&id, _)| bootstrap::Side::new(sfm, id).is_ok());
        let mut candidates = Self(without_pose.map(|(&id, _)| (id, 0)).collect());
        for &number in sfm.landmarks.keys() {
            if let Some(track) = tracks.all.get(&(number as usize)) {
                candidates.count(track);
            }
        }
        candidates
    }

    /// Counts a new landmark.
    fn count(&mut self, track: &StoredTrack) {
        for (view, _) in &track.observations {
            if let Some(count) = self.0.get_mut(view) {
                *count += 1;
            }
        }
    }

    /// Takes out the view that sees the most landmarks, the lowest id of several.
    fn next(&mut self) -> Option<IndexT> {
        let seeing = self.0.iter().filter(|&(_, &count)| count > 0);
        let (&id, _) = seeing.max_by_key(|&(&id, &count)| (count, std::cmp::Reverse(id)))?;
        self.0.remove(&id);
        Some(id)
    }
}

/// Finds the rotation of a view from the landmarks it sees, and adds what it sees to them.
/// `false` if too few of them fit.
fn localize(
    sfm: &mut SfmData,
    tracks: &Tracks,
    id: IndexT,
    options: &Options,
    generator: &mut Mt19937,
) -> Result<bool, Error> {
    let side = bootstrap::Side::new(sfm, id)?;
    let mut seen = Vec::new();
    let (mut world, mut rays) = (Vec::new(), Vec::new());
    for &number in tracks.per_view.get(&id).map_or(&[][..], Vec::as_slice) {
        let track = &tracks.all[&number];
        let landmark = sfm.landmarks.get(&(number as IndexT));
        if let (Some(landmark), Some(ray)) = (landmark, side.ray(track)) {
            seen.push(number);
            world.push(landmark.position);
            rays.push(ray);
        }
    }
    let pose_id = side.pose_id;
    let kernel = RotationKernel::new(world, rays);
    let found = acransac(&kernel, generator, options.iterations, f64::INFINITY);
    let Some(rotation) = found.model else {
        return Ok(false);
    };
    if found.inliers.is_empty() || found.inliers.len() < options.min_inliers {
        return Ok(false);
    }
    sfm.poses.insert(pose_id, turned(rotation));
    for index in found.inliers {
        let number = seen[index];
        if let (Some(landmark), Some(observation)) = (
            sfm.landmarks.get_mut(&(number as IndexT)),
            observation(&tracks.all[&number], id),
        ) {
            landmark.observations.insert(id, observation);
        }
    }
    Ok(true)
}

/// Adds a landmark for every track of the view that has none, in the direction where the view
/// sees it, with the observations of all posed views that agree. It may be the only one: views
/// still to come can be found by what only this one has seen. Returns the tracks' numbers.
fn add_points(
    sfm: &mut SfmData,
    tracks: &Tracks,
    posed: &BTreeSet<IndexT>,
    id: IndexT,
    max_reprojection_error: f64,
) -> Vec<usize> {
    let Some((camera, pose)) = sfm.views.get(&id).and_then(|view| sfm.camera(view)) else {
        return Vec::new();
    };
    let mut new = Vec::new();
    for &number in tracks.per_view.get(&id).map_or(&[][..], Vec::as_slice) {
        if sfm.landmarks.contains_key(&(number as IndexT)) {
            continue;
        }
        let track = &tracks.all[&number];
        let Some(own) = track.observation(id) else {
            continue;
        };
        let position = pose.rotation.transpose() * camera.back_project(own.coords.into());
        let agree = track.observations.iter().filter(|(view, seen)| {
            *view == id
                || posed.contains(view)
                    && sfm.camera(&sfm.views[view]).is_some_and(|(camera, pose)| {
                        let point = pose.rotation * position;
                        sees(camera, point, seen.coords.into(), max_reprojection_error)
                    })
        });
        new.push((
            number,
            landmark(track, position, agree.map(|&(view, _)| view)),
        ));
    }
    let numbers = new.iter().map(|&(number, _)| number).collect();
    let new = new.into_iter();
    sfm.landmarks
        .extend(new.map(|(number, landmark)| (number as IndexT, landmark)));
    numbers
}

/// Makes the landmarks anew from the poses there are, with the camera at the origin.
pub fn rebuild(sfm: &mut SfmData, tracks: &Tracks, max_reprojection_error: f64) {
    let posed = posed(sfm);
    if sfm.poses.values().any(|p| p.pose.center.norm() > 1e-9) {
        tracing::warn!("the camera is not always in one place: only its rotations are used");
    }
    for camera in sfm.poses.values_mut() {
        camera.pose.center = Vector3::zeros();
    }
    sfm.landmarks.clear();
    for &id in &posed {
        add_points(sfm, tracks, &posed, id, max_reprojection_error);
    }
}

/// Finds the rotations of all views it can, one after the other, first of that which sees the
/// most landmarks. A view that does not fit is not tried again.
pub fn expand(
    sfm: &mut SfmData,
    tracks: &Tracks,
    options: &Options,
    progress: &Progress,
) -> Result<(), Error> {
    let mut generator = Mt19937::new(options.seed);
    let mut candidates = Candidates::new(sfm, tracks);
    let mut posed = posed(sfm);
    progress.start().set_total(candidates.0.len() as u64);
    while let Some(id) = candidates.next() {
        progress.add(1);
        // Another view may have given it their common pose.
        if sfm.camera(&sfm.views[&id]).is_none()
            && !localize(sfm, tracks, id, options, &mut generator)?
        {
            tracing::info!("view {id} does not fit the others, skipping it");
            continue;
        }
        posed.insert(id);
        for number in add_points(sfm, tracks, &posed, id, options.max_reprojection_error) {
            candidates.count(&tracks.all[&number]);
        }
        tracing::debug!("{} of {} views are placed", posed.len(), sfm.views.len());
    }
    Ok(())
}

/// Refines the rotations, cameras and points together and removes the outliers, until there
/// are none.
pub fn refine(sfm: &mut SfmData, options: &Options, progress: &Progress) -> Result<(), Error> {
    progress.start();
    // What one view alone sees says nothing about the rotations.
    let enough = options.min_observations.max(1);
    sfm.landmarks.retain(|_, l| l.observations.len() >= enough);
    let bundle = BundleOptions {
        refine_center: false,
        min_views_for_center: 1,
        ..BundleOptions::default()
    };
    loop {
        if sfm.landmarks.is_empty() {
            return Err(Error::NoLandmarks);
        }
        let summary = bundle::adjust(sfm, &bundle, &States::default())?;
        if summary.termination == av_solver::Termination::Failure {
            return Err(Error::Adjustment);
        }
        let removed = remove_far_observations(sfm, options.outlier_threshold, enough);
        let error = |cost: f64| (cost / summary.residuals.max(1) as f64).sqrt();
        tracing::info!(
            "refined the rotations: from {:.3} to {:.3}, {removed} outliers removed",
            error(summary.initial_cost),
            error(summary.final_cost)
        );
        if removed == 0 {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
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
                let noise =
                    |k: f64| 0.6 * (((t * 12.9 + f64::from(number) * k).sin() * 4e4).fract());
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
}
