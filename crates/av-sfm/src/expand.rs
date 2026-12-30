//! Adds views to a reconstruction, a few at a time, until no more can be: finds their poses
//! from the points they see, triangulates what they bring and adjusts the whole.

use std::collections::{BTreeMap, BTreeSet};

use av_core::IndexT;
use av_matching::tracks::StoredTracks;
use av_mesh::RayMesh;
use av_numeric::random::Mt19937;
use av_sfmdata::{CameraPose, SfmData};
use av_system::progress::Progress;
use nalgebra::Vector2;
use rayon::prelude::*;

use crate::bootstrap::Tracks;
use crate::bundle::{self, BundleOptions, States, adjust_on};
use crate::filters::{self, Support};
use crate::resection::{self, Correspondences, Resection};
use crate::triangulation::{
    self, Triangulated, cameras, place_tracks, place_tracks_on, triangulate_tracks,
};
use crate::{coverage_score, local, smoothness};

/// A view is only added along with a better one if it sees this many reconstructed tracks.
const COMMON_TRACKS: usize = 30;
/// The grids of [`coverage_score`] that rank the views.
const SCORE_LEVELS: u32 = 5;
/// The local strategy is for scenes with this many poses.
const LOCAL_FROM: usize = 100;

/// What the depths measured for observations in the tracks are for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depths {
    Ignored,
    /// They place the points that triangulation cannot.
    Added,
    /// They place every point they can, also those that were triangulated.
    Preferred,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub resection: resection::Options,
    pub triangulation: triangulation::Options,
    pub depths: Depths,
    pub bundle: BundleOptions,
    /// A view whose pose has fewer inliers waits, if another view of its group has more.
    pub weak_resection: usize,
    /// The most views added between two adjustments; 0: no limit.
    pub group_size: usize,
    /// Until the scene has this many views with a pose, they are added one at a time.
    pub single_until: usize,
    /// An observation farther from its point than this, in feature scales, is an outlier.
    pub max_reprojection_error: f64,
    /// A landmark seen under a smaller angle than this, in degrees, is an outlier.
    pub min_landmark_angle: f64,
    /// The scene is adjusted again while an adjustment leaves more outliers than this.
    pub max_outliers: usize,
    /// How many steps from the new views the local strategy refines. `None`: refine all.
    pub local_distance: Option<usize>,
    pub seed: u32,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            resection: resection::Options::default(),
            triangulation: triangulation::Options::default(),
            depths: Depths::Added,
            bundle: BundleOptions::default(),
            weak_resection: 100,
            group_size: 30,
            single_until: 30,
            max_reprojection_error: 4.0,
            min_landmark_angle: 2.0,
            max_outliers: 50,
            local_distance: Some(1),
            seed: Mt19937::DEFAULT_SEED,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Bundle(#[from] bundle::Error),
    #[error("bundle adjustment failed: {0}")]
    Solver(String),
}

/// How many observations a pose needs to stay.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Strict,
    Permissive,
}

impl Mode {
    fn points_per_pose(self) -> usize {
        match self {
            Self::Strict => 60,
            Self::Permissive => 30,
        }
    }
}

struct Expansion<'a> {
    options: &'a Options,
    mesh: Option<&'a RayMesh>,
    tracks: &'a Tracks<'a>,
    history: local::History,
    /// The number the next group of views is marked with.
    round: IndexT,
    /// Counts the views that got a pose.
    progress: &'a Progress,
    /// The most views that had a pose at once: some lose theirs again.
    most: usize,
}

/// Grows the reconstruction of `sfm`, which must hold at least one pose. On an error the
/// scene is left as far as it got.
pub fn expand(
    sfm: &mut SfmData,
    tracks: &Tracks,
    options: &Options,
    progress: &Progress,
) -> Result<(), Error> {
    expand_on(None, sfm, tracks, options, progress)
}

/// As [`expand`], in a place there is a mesh of: where depths would place a point, the mesh does,
/// and keeps it.
pub fn expand_on(
    mesh: Option<&RayMesh>,
    sfm: &mut SfmData,
    tracks: &Tracks,
    options: &Options,
    progress: &Progress,
) -> Result<(), Error> {
    progress.start().set_total(sfm.views.len() as u64);
    let last = sfm
        .views
        .values()
        .filter(|view| sfm.camera(view).is_some())
        .filter_map(|view| view.resection)
        .max();
    let mut expansion = Expansion {
        options,
        mesh,
        tracks,
        history: local::History::default(),
        round: last.unwrap_or(0) + 1,
        progress,
        most: 0,
    };

    // Landmarks held in a view's frame belong to the mesh they were made with. They are made anew.
    sfm.landmarks.retain(|_, l| l.reference_view.is_none());
    number_as_tracks(sfm, tracks.all);
    if !sfm.poses.is_empty() {
        let posed: BTreeSet<IndexT> = cameras(sfm).into_keys().collect();
        expansion.add_group(sfm, &posed, Mode::Strict)?;
    }

    let mut mode = Mode::Strict;
    loop {
        let before = sfm.poses.len();
        expansion.pass(sfm, mode)?;
        if sfm.views.values().all(|view| sfm.camera(view).is_some()) {
            break;
        }
        if sfm.poses.len() == before {
            if mode == Mode::Permissive {
                break;
            }
            mode = Mode::Permissive;
        }
    }
    Ok(())
}

/// Gives each landmark the number of the track it belongs to, found by its first
/// observation. Landmarks of no track are dropped.
pub(crate) fn number_as_tracks(sfm: &mut SfmData, tracks: &StoredTracks) {
    let mut landmarks = std::mem::take(&mut sfm.landmarks);
    let mut by_first = BTreeMap::new();
    for (&id, landmark) in &landmarks {
        if let Some((&view, o)) = landmark.observations.first_key_value() {
            by_first
                .entry((view, o.feature, landmark.describer))
                .or_insert(id);
        }
    }
    for (&number, track) in tracks {
        for (view, o) in &track.observations {
            let key = (*view, Some(o.feature), track.describer);
            if let Some(id) = by_first.get(&key)
                && let Some(landmark) = landmarks.remove(id)
            {
                sfm.landmarks.entry(number as IndexT).or_insert(landmark);
            }
        }
    }
    if !landmarks.is_empty() {
        tracing::warn!("{} landmarks match no track", landmarks.len());
    }
}

impl Expansion<'_> {
    /// Offers every view without a pose once, or more often where it waits for a better one.
    fn pass(&mut self, sfm: &mut SfmData, mode: Mode) -> Result<(), Error> {
        let mut waiting: BTreeSet<IndexT> = sfm
            .views
            .iter()
            .filter(|(_, view)| sfm.camera(view).is_none())
            .map(|(&id, _)| id)
            .collect();
        loop {
            let group = self.choose(sfm, &waiting);
            if group.is_empty() {
                return Ok(());
            }
            waiting.retain(|view| !group.contains(view));
            let Some(put_back) = self.add_group(sfm, &group, mode)? else {
                continue;
            };
            waiting.extend(put_back);
            let added: Vec<IndexT> = group
                .iter()
                .copied()
                .filter(|view| sfm.camera(&sfm.views[view]).is_some())
                .collect();
            for view in &added {
                if let Some(view) = sfm.views.get_mut(view) {
                    view.resection = Some(self.round);
                }
            }
            self.round += 1;
            tracing::info!(
                "added {} of {} views: {} poses, {} landmarks",
                added.len(),
                group.len(),
                sfm.poses.len(),
                sfm.landmarks.len()
            );
        }
    }

    /// The waiting views to add next: those whose known points cover their image best.
    fn choose(&self, sfm: &SfmData, waiting: &BTreeSet<IndexT>) -> BTreeSet<IndexT> {
        struct Candidate {
            view: IndexT,
            common: usize,
            score: f64,
        }
        let mut candidates: Vec<Candidate> = waiting
            .par_iter()
            .filter_map(|&id| {
                let view = &sfm.views[&id];
                view.intrinsic.filter(|i| sfm.intrinsics.contains_key(i))?;
                let points: Vec<Vector2<f64>> = self
                    .reconstructed(sfm, id)
                    .filter_map(|number| {
                        let o = self.tracks.all[&number].observation(id)?;
                        Some(o.coords.into())
                    })
                    .collect();
                if points.is_empty() {
                    return None;
                }
                let size = view.image.width.max(view.image.height);
                Some(Candidate {
                    view: id,
                    common: points.len(),
                    score: coverage_score(&points, size, SCORE_LEVELS),
                })
            })
            .collect();
        candidates.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.view.cmp(&b.view)));

        let mut most = match self.options.group_size {
            0 => usize::MAX,
            size => size,
        };
        if cameras(sfm).len() < self.options.single_until {
            most = 1;
        }
        let mut chosen = BTreeSet::new();
        for (rank, candidate) in candidates.iter().enumerate() {
            if rank == 0 || (chosen.len() < most && candidate.common >= COMMON_TRACKS) {
                chosen.insert(candidate.view);
            }
        }
        chosen
    }

    /// The tracks a view sees that have a landmark.
    fn reconstructed<'s>(
        &'s self,
        sfm: &'s SfmData,
        view: IndexT,
    ) -> impl Iterator<Item = usize> + 's {
        self.tracks
            .per_view
            .get(&view)
            .into_iter()
            .flatten()
            .copied()
            .filter(move |&number| sfm.landmarks.contains_key(&(number as IndexT)))
    }

    fn resect(&self, sfm: &SfmData, view: IndexT) -> Result<Option<Resection>, bundle::Error> {
        let Some(intrinsic) = sfm.views[&view]
            .intrinsic
            .and_then(|i| sfm.intrinsics.get(&i))
        else {
            return Ok(None);
        };
        let mut seen = Correspondences::default();
        for number in self.reconstructed(sfm, view) {
            let track = &self.tracks.all[&number];
            if let Some(o) = track.observation(view) {
                seen.points
                    .push(sfm.landmarks[&(number as IndexT)].position);
                seen.observed.push(o.coords.into());
                seen.kinds.push(track.describer);
            }
        }
        if seen.points.len() < 3 {
            return Ok(None);
        }
        let mut generator = Mt19937::new(self.options.seed);
        let found = resection::resect(
            &self.options.resection,
            &self.options.bundle,
            intrinsic,
            &seen,
            &mut generator,
        )?;
        if let Some(found) = &found {
            tracing::debug!(
                "view {view}: {} inliers of {}, error up to {:.2} px",
                found.inliers,
                seen.points.len(),
                found.error_max
            );
        }
        Ok(found)
    }

    /// Finds the poses of the views of `group` that have none, triangulates what the group
    /// sees and adjusts the scene. Returns the views that are to wait for more points, or
    /// `None` if none of the group could be posed and nothing was done.
    fn add_group(
        &mut self,
        sfm: &mut SfmData,
        group: &BTreeSet<IndexT>,
        mode: Mode,
    ) -> Result<Option<BTreeSet<IndexT>>, Error> {
        let unposed: Vec<IndexT> = group
            .iter()
            .copied()
            .filter(|view| sfm.camera(&sfm.views[view]).is_none())
            .collect();
        let found = unposed
            .par_iter()
            .map(|&view| Ok((view, self.resect(sfm, view)?)))
            .collect::<Result<Vec<_>, bundle::Error>>()?;
        let found: Vec<(IndexT, Resection)> = found
            .into_iter()
            .filter_map(|(view, resection)| Some((view, resection?)))
            .collect();
        if found.is_empty() && !unposed.is_empty() {
            return Ok(None);
        }

        let weak = self.options.weak_resection;
        let any_rich = found.iter().any(|(_, r)| r.inliers > weak);
        let mut put_back = BTreeSet::new();
        for (id, resection) in found {
            if any_rich && resection.inliers < weak {
                put_back.insert(id);
                continue;
            }
            let Some(view) = sfm.views.get_mut(&id) else {
                continue;
            };
            let pose = *view.pose.get_or_insert(id);
            sfm.poses.insert(
                pose,
                CameraPose {
                    pose: resection.pose,
                    locked: false,
                    rotation_only: false,
                    removable: true,
                    uncertainty: [0.0; 6],
                },
            );
        }

        self.triangulate(sfm, group);
        self.adjust(sfm, group, mode)?;
        self.history.record(sfm);
        self.most = self.most.max(cameras(sfm).len());
        self.progress.set(self.most as u64);
        Ok(Some(put_back))
    }

    /// Makes the landmarks of the tracks the group sees anew from all posed views.
    fn triangulate(&self, sfm: &mut SfmData, group: &BTreeSet<IndexT>) {
        let cameras = cameras(sfm);
        let numbers: BTreeSet<usize> = group
            .iter()
            .filter(|view| cameras.contains_key(view))
            .filter_map(|view| self.tracks.per_view.get(view))
            .flatten()
            .copied()
            .collect();
        let numbers: Vec<usize> = numbers.into_iter().collect();
        let mut generator = Mt19937::new(self.options.seed);
        let made = triangulate_tracks(
            &self.options.triangulation,
            &cameras,
            self.tracks.all,
            &numbers,
            &mut generator,
            &Progress::new("triangulate"),
        );
        let placed = match (self.options.depths, self.mesh) {
            (Depths::Ignored, _) => Vec::new(),
            (_, Some(mesh)) => place_tracks_on(
                mesh,
                &self.options.triangulation,
                &cameras,
                self.tracks.all,
                &numbers,
            ),
            _ => place_tracks(
                &self.options.triangulation,
                &cameras,
                self.tracks.all,
                &numbers,
            ),
        };
        drop(cameras);
        for Triangulated { number, landmark } in made {
            let id = number as IndexT;
            match landmark {
                Some(landmark) => sfm.landmarks.insert(id, landmark),
                None => sfm.landmarks.remove(&id),
            };
        }
        for (number, landmark) in placed {
            let id = number as IndexT;
            if self.options.depths == Depths::Preferred || !sfm.landmarks.contains_key(&id) {
                sfm.landmarks.insert(id, landmark);
            }
        }
    }

    /// Adjusts the scene and removes what does not fit, as long as that is much.
    fn adjust(&self, sfm: &mut SfmData, group: &BTreeSet<IndexT>, mode: Mode) -> Result<(), Error> {
        let added: BTreeSet<IndexT> = group
            .iter()
            .copied()
            .filter(|view| sfm.camera(&sfm.views[view]).is_some())
            .collect();
        let options = self.options;
        let smooth = options.bundle.smoothness.is_some();
        if smooth {
            let filled = smoothness::fill_missing_poses(sfm);
            tracing::info!("{filled} frames without a pose got one between the others");
        }
        loop {
            let states = match options.local_distance {
                Some(limit) if sfm.poses.len() >= LOCAL_FROM => {
                    local::states(sfm, &self.history, &added, limit)
                }
                _ => States::default(),
            };
            let summary = adjust_on(self.mesh, sfm, &options.bundle, &states)?;
            if summary.termination == av_solver::Termination::Failure {
                return Err(Error::Solver(summary.message.to_string()));
            }
            tracing::debug!(
                "bundle adjustment of {} residuals: cost {:.6e} to {:.6e} in {} iterations",
                summary.residuals,
                summary.initial_cost,
                summary.final_cost,
                summary.iterations.len().saturating_sub(1)
            );

            let far = filters::remove_far_observations(sfm, options.max_reprojection_error, 1);
            let narrow = filters::remove_narrow_landmarks(sfm, options.min_landmark_angle);
            // Poses on a smooth path need no points.
            if !smooth {
                filters::remove_unsupported_poses(
                    sfm,
                    &Support {
                        points_per_pose: mode.points_per_pose(),
                        observations_per_supporting_landmark: 2,
                        track_length: 1,
                    },
                );
            }
            tracing::debug!("removed {far} far observations and {narrow} narrow landmarks");
            if far + narrow <= options.max_outliers {
                return Ok(());
            }
        }
    }
}

#[cfg(test)]
mod tests {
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
}
