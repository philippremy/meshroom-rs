//! The orientation of cameras that turn about one point. Ports `sfm/pipeline/panorama`.

use std::collections::{BTreeMap, BTreeSet};

use av_camera::{Intrinsic, Projection, rotation_vector};
use av_core::IndexT;
use av_features::DescriberType;
use av_matching::matches::PairwiseMatches;
use av_matching::tracks::Features;
use av_multiview::kernels::{EssentialKernel, PlanarKernel, Problem, RotationKernel};
use av_multiview::motion_from_essential;
use av_numeric::random::Mt19937;
use av_numeric::svd::svd;
use av_robust::acransac;
use av_robust::graph::largest_two_edge_component;
use av_sfmdata::{CameraPose, Constraint2d, Landmark, Observation, Pose, RotationPrior, SfmData};
use av_system::progress::Progress;
use nalgebra::{Matrix3, Vector2, Vector3};
use rayon::prelude::*;

use crate::bundle::{self, BundleOptions, States};
use crate::rotation_averaging::{Method, Relation, average};

/// A model has to fit this many times the points that determine it.
const SUPPORT: f64 = 2.5;

/// How the rotation between two views is found from their matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelativeRotation {
    Essential,
    Homography,
    Rotation,
}

#[derive(Clone, Copy, Debug)]
pub struct Options {
    pub averaging: Method,
    pub relative: RelativeRotation,
    /// Whether a pair counts for as much as it has matches that fit.
    pub weighted: bool,
    pub lock_intrinsics: bool,
    /// The most a pair's rotation may differ from what the scene had, in degrees.
    pub max_angle_to_prior: f64,
    /// The most a match may differ from the rotations the scene had, in degrees, once the
    /// cameras are refined.
    pub max_angle_to_prior_refined: f64,
    /// Refine the focal length, then the distortion too, before the principal point.
    pub refine_with_focal: bool,
    pub refine_with_focal_and_distortion: bool,
    pub seed: u32,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("view {0} is matched but is not in the scene")]
    NoView(IndexT),
    #[error("view {view} has no {kind} feature {feature}, which is matched")]
    NoFeature {
        view: IndexT,
        kind: DescriberType,
        feature: u32,
    },
    #[error("no rotation could be found between any two views")]
    NoRotation,
    #[error("the rotations of the views could not be found from those between them")]
    Averaging,
    #[error("the bundle adjustment of {0} failed")]
    Adjustment(&'static str),
    #[error(transparent)]
    Bundle(#[from] bundle::Error),
}

/// Keeps the matches between views that stay connected whichever pair is taken away.
pub fn filter_matches(matches: &mut PairwiseMatches) {
    let pairs: Vec<_> = matches.keys().copied().collect();
    let kept = largest_two_edge_component(&pairs);
    matches.retain(|(a, b), _| kept.contains(a) && kept.contains(b));
}

/// A match with where its features are.
fn constraint(
    features: &Features,
    pair: (IndexT, IndexT),
    kind: DescriberType,
    found: (u32, u32),
) -> Result<Constraint2d, Error> {
    let observation = |view: IndexT, feature: u32| {
        let point = features
            .get(&(view, kind))
            .and_then(|list| list.get(feature as usize))
            .ok_or(Error::NoFeature {
                view,
                kind,
                feature,
            })?;
        Ok::<_, Error>(Observation {
            feature: Some(feature),
            position: Vector2::new(f64::from(point.x), f64::from(point.y)),
            scale: f64::from(point.scale),
            depth: -1.0,
        })
    };
    Ok(Constraint2d {
        describer: kind,
        first_view: pair.0,
        first: observation(pair.0, found.0)?,
        second_view: pair.1,
        second: observation(pair.1, found.1)?,
    })
}

/// The matches of the given pairs, and the rays, in the frames of the cameras, along which
/// their features are seen. Pairs with a view that has no intrinsic are left out.
fn rays_of<'a>(
    sfm: &'a SfmData,
    features: &Features,
    matches: &PairwiseMatches,
    pairs: &[(IndexT, IndexT)],
) -> Result<Vec<Seen<'a>>, Error> {
    let camera = |view: IndexT| -> Result<Option<&Intrinsic>, Error> {
        let view = sfm.views.get(&view).ok_or(Error::NoView(view))?;
        Ok(view.intrinsic.and_then(|id| sfm.intrinsics.get(&id)))
    };
    let mut all = Vec::new();
    for &pair in pairs {
        let (Some(first), Some(second)) = (camera(pair.0)?, camera(pair.1)?) else {
            continue;
        };
        for (&kind, list) in &matches[&pair] {
            for m in list {
                let constraint = constraint(features, pair, kind, (m.i, m.j))?;
                all.push(Seen {
                    cameras: [first, second],
                    rays: [
                        first.back_project(constraint.first.position),
                        second.back_project(constraint.second.position),
                    ],
                    constraint,
                });
            }
        }
    }
    Ok(all)
}

struct Seen<'a> {
    cameras: [&'a Intrinsic; 2],
    rays: [Vector3<f64>; 2],
    constraint: Constraint2d,
}

/// The rotation nearest to what a homography between cameras of unit focal length is a
/// multiple of.
fn rotation_of_homography(homography: &Matrix3<f64>) -> Option<Matrix3<f64>> {
    // Its scale does not matter but its sign does. Upstream loses it.
    let sign = homography.determinant().signum();
    let found = svd(&(homography * sign))?;
    Some(found.u() * found.v.transpose())
}

/// The rotation from the first camera to the second, and the matches that fit it. `None` if
/// too few do.
fn between(
    method: RelativeRotation,
    seen: &[Seen],
    generator: &mut Mt19937,
) -> Option<(Matrix3<f64>, Vec<usize>)> {
    let (x, y): (Vec<_>, Vec<_>) = seen.iter().map(|s| (s.rays[0], s.rays[1])).unzip();
    let supported =
        |inliers: &[usize], samples: usize| inliers.len() as f64 > samples as f64 * SUPPORT;
    // The other methods work on the plane at a distance of 1, which fisheyes see beyond.
    let fisheye = seen.iter().all(|s| {
        s.cameras
            .iter()
            .all(|c| matches!(c.projection, Projection::Equidistant(_)))
    });
    if method == RelativeRotation::Rotation || fisheye {
        let kernel = RotationKernel::new(x, y);
        let found = acransac(&kernel, generator, 1024, f64::INFINITY);
        return supported(&found.inliers, 3).then_some((found.model?, found.inliers));
    }

    let on_plane = |rays: &[Vector3<f64>]| -> Vec<Vector2<f64>> {
        rays.iter().map(|r| r.xy() / r.z).collect()
    };
    let (px, py) = (on_plane(&x), on_plane(&y));
    if method == RelativeRotation::Homography {
        let kernel = PlanarKernel::new(Problem::Homography, &px, &py, [(1, 1); 2]);
        let found = acransac(&kernel, generator, 1024, f64::INFINITY);
        if !supported(&found.inliers, 4) {
            return None;
        }
        return Some((rotation_of_homography(&found.model?)?, found.inliers));
    }

    let error = |camera: &Intrinsic| match camera.projection {
        Projection::Equirectangular => 0.0,
        _ => 2.5 / camera.scale.x,
    };
    let [first, second] = seen.first()?.cameras;
    let tolerance = (error(first) * error(second)).sqrt().sqrt();
    let kernel = EssentialKernel::new(&px, &py, [Matrix3::identity(); 2], (1, 1))?.symmetric();
    let found = acransac(&kernel, generator, 4096, tolerance);
    if !supported(&found.inliers, 5) {
        return None;
    }
    let motion = motion_from_essential(&found.model?, &x, &y, &found.inliers)?;
    Some((motion.rotation, found.inliers))
}

/// Finds the rotations between views from their matches and from the poses the scene has, and
/// notes the matches that fit in the scene, along with the poses as priors.
fn relations(
    sfm: &mut SfmData,
    features: &Features,
    matches: &PairwiseMatches,
    options: &Options,
    progress: &Progress,
) -> Result<Vec<Relation>, Error> {
    let posed: Vec<(IndexT, IndexT, Matrix3<f64>)> = sfm
        .views
        .iter()
        .filter(|(_, view)| sfm.is_pose_and_intrinsic_defined(view))
        .filter_map(|(&id, view)| {
            let pose = view.pose?;
            Some((id, pose, sfm.poses[&pose].pose.rotation))
        })
        .collect();
    let mut found = Vec::new();
    for &(first, first_pose, from) in &posed {
        for &(second, second_pose, to) in &posed {
            if first_pose == second_pose {
                continue;
            }
            let second_from_first = to * from.transpose();
            sfm.rotation_priors.push(RotationPrior {
                first,
                second,
                second_from_first,
            });
            found.push(Relation {
                first: first_pose,
                second: second_pose,
                second_from_first,
                // Little, next to those of matches.
                weight: if options.weighted { 1.0 } else { 0.01 },
            });
        }
    }

    // Views may share a pose.
    let mut of_poses: BTreeMap<(IndexT, IndexT), Vec<(IndexT, IndexT)>> = BTreeMap::new();
    for &pair in matches.keys() {
        let pose = |view: IndexT| {
            let view = sfm.views.get(&view).ok_or(Error::NoView(view))?;
            Ok::<_, Error>(view.pose)
        };
        if let (Some(a), Some(b)) = (pose(pair.0)?, pose(pair.1)?)
            && a != b
        {
            of_poses.entry((a, b)).or_default().push(pair);
        }
    }
    progress.start().set_total(of_poses.len() as u64);
    let scene: &SfmData = sfm;
    let of_pairs: Vec<Option<(Relation, Vec<Constraint2d>)>> = of_poses
        .into_par_iter()
        .map(|((first, second), pairs)| {
            progress.add(1);
            let seen = rays_of(scene, features, matches, &pairs)?;
            // Seeded by the pair, so that threads change nothing.
            let mut generator = Mt19937::from_seed_sequence(&[options.seed, first, second]);
            let Some((mut rotation, mut inliers)) =
                between(options.relative, &seen, &mut generator)
            else {
                tracing::info!("no rotation found between the poses {first} and {second}");
                return Ok(None);
            };
            let mut weight = if options.weighted {
                inliers.len() as f64
            } else {
                1.0
            };
            if let (Some(from), Some(to)) = (scene.poses.get(&first), scene.poses.get(&second)) {
                let prior = to.pose.rotation * from.pose.rotation.transpose();
                let off = rotation_vector(&(rotation * prior.transpose())).norm();
                if off.to_degrees() > options.max_angle_to_prior {
                    tracing::info!(
                        "the rotation between the poses {first} and {second} is {:.1}° from the \
                         expected one, which is kept",
                        off.to_degrees()
                    );
                    rotation = prior;
                    inliers.clear();
                    weight = 1.0;
                }
            }
            inliers.sort_unstable();
            let fitting = inliers
                .iter()
                .map(|&k| seen[k].constraint.clone())
                .collect();
            let relation = Relation {
                first,
                second,
                second_from_first: rotation,
                weight,
            };
            Ok(Some((relation, fitting)))
        })
        .collect::<Result<_, Error>>()?;
    for (relation, fitting) in of_pairs.into_iter().flatten() {
        found.push(relation);
        sfm.constraints_2d.extend(fitting);
    }
    Ok(found)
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

/// Gives the views poses from their matches, all at the origin. Views that nothing connects to
/// the most connected ones get none.
pub fn orient(
    sfm: &mut SfmData,
    features: &Features,
    matches: &PairwiseMatches,
    options: &Options,
    progress: &Progress,
) -> Result<(), Error> {
    let relations = relations(sfm, features, matches, options, progress)?;
    if relations.is_empty() {
        return Err(Error::NoRotation);
    }
    tracing::info!("{} rotations between poses", relations.len());
    let rotations = average(&relations, options.averaging).ok_or(Error::Averaging)?;
    sfm.poses = rotations
        .into_iter()
        .map(|(id, rotation)| (id, turned(rotation)))
        .collect();

    let posed: BTreeSet<IndexT> = sfm
        .views
        .iter()
        .filter(|(_, view)| view.pose.is_some_and(|id| sfm.poses.contains_key(&id)))
        .map(|(&id, _)| id)
        .collect();
    if posed.len() < sfm.views.len() {
        tracing::warn!(
            "{} of {} views could not be connected to the panorama",
            sfm.views.len() - posed.len(),
            sfm.views.len()
        );
    }
    sfm.constraints_2d
        .retain(|c| posed.contains(&c.first_view) && posed.contains(&c.second_view));
    sfm.rotation_priors
        .retain(|p| posed.contains(&p.first) && posed.contains(&p.second));
    Ok(())
}

/// Replaces the constraints by the matches that fit the poses of the scene.
fn match_to_poses(
    sfm: &mut SfmData,
    features: &Features,
    matches: &PairwiseMatches,
    max_degrees: f64,
) -> Result<(), Error> {
    let pairs: Vec<_> = matches.keys().copied().collect();
    let fitting: Vec<Constraint2d> = rays_of(sfm, features, matches, &pairs)?
        .into_iter()
        .filter_map(|seen| {
            let turn = |view: IndexT| Some(sfm.pose_of(&sfm.views[&view])?.pose.rotation);
            let first = turn(seen.constraint.first_view)?;
            let second = turn(seen.constraint.second_view)?;
            let cos = (second.transpose() * seen.rays[1]).dot(&(first.transpose() * seen.rays[0]));
            (cos.clamp(-1.0, 1.0).acos().to_degrees() <= max_degrees).then_some(seen.constraint)
        })
        .collect();
    sfm.constraints_2d = fitting;
    Ok(())
}

/// Refines what [`orient`] found, and unless they are locked the intrinsics. `priors` are the
/// poses the scene had before.
pub fn adjust(
    sfm: &mut SfmData,
    priors: &BTreeMap<IndexT, CameraPose>,
    features: &Features,
    matches: &PairwiseMatches,
    options: &Options,
    progress: &Progress,
) -> Result<(), Error> {
    let rotation = BundleOptions {
        max_iterations: 300,
        focal_prior: false,
        refine_center: false,
        refine_focal: false,
        refine_distortion: false,
        min_views_for_center: 0,
        ..BundleOptions::default()
    };
    let focal = BundleOptions {
        refine_focal: true,
        ..rotation
    };
    let distortion = BundleOptions {
        refine_distortion: true,
        ..focal
    };
    let all = BundleOptions {
        min_views_for_center: 1,
        ..distortion
    };
    let again = priors.len() == sfm.views.len();
    let times = if options.lock_intrinsics {
        1
    } else {
        2 + u64::from(options.refine_with_focal)
            + u64::from(options.refine_with_focal_and_distortion)
            + u64::from(again)
    };
    progress.start().set_total(times);
    let refine = |sfm: &mut SfmData, what: &'static str, options: &BundleOptions| {
        let summary = bundle::adjust(sfm, options, &States::default())?;
        if summary.termination == av_solver::Termination::Failure {
            return Err(Error::Adjustment(what));
        }
        let error = |cost: f64| (cost / summary.residuals.max(1) as f64).sqrt();
        tracing::info!(
            "refined {what}: from {:.3} to {:.3}",
            error(summary.initial_cost),
            error(summary.final_cost)
        );
        progress.add(1);
        Ok(())
    };

    refine(sfm, "the rotations", &rotation)?;
    if options.lock_intrinsics {
        return Ok(());
    }
    if options.refine_with_focal {
        refine(sfm, "the rotations and focal lengths", &focal)?;
    }
    if options.refine_with_focal_and_distortion {
        refine(
            sfm,
            "the rotations, focal lengths and distortions",
            &distortion,
        )?;
    }
    refine(sfm, "the rotations and intrinsics", &all)?;
    if again {
        // From the given rotations again, with the matches that fit them.
        sfm.poses.clone_from(priors);
        match_to_poses(sfm, features, matches, options.max_angle_to_prior_refined)?;
        refine(sfm, "the rotations again", &rotation)?;
    }
    Ok(())
}

/// A landmark at a distance of 1 for every constraint, in place of those of the scene.
pub fn build_landmarks(sfm: &mut SfmData) {
    let seen_at = |view: IndexT, observation: &Observation| {
        let (camera, pose) = sfm.camera(sfm.views.get(&view)?)?;
        let ray = camera.back_project(observation.position);
        Some(pose.rotation.transpose() * ray + pose.center)
    };
    let landmarks = sfm
        .constraints_2d
        .iter()
        .filter_map(|c| {
            let first = seen_at(c.first_view, &c.first)?;
            let second = seen_at(c.second_view, &c.second)?;
            Some(Landmark {
                describer: c.describer,
                parallax_robust: false,
                locked: false,
                reference_view: None,
                color: [255; 3],
                position: (first + second) * 0.5,
                observations: BTreeMap::from([
                    (c.first_view, c.first.clone()),
                    (c.second_view, c.second.clone()),
                ]),
            })
        })
        .zip(0..)
        .map(|(landmark, id)| (id, landmark))
        .collect();
    sfm.landmarks = landmarks;
}

/// Turns the whole panorama: the rotation of every pose is multiplied by `turn` from the right.
pub fn turn(sfm: &mut SfmData, turn: &Matrix3<f64>) {
    for camera in sfm.poses.values_mut() {
        camera.pose.rotation *= turn;
    }
}

#[cfg(test)]
mod tests {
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
}
