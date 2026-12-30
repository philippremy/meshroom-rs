//! Joining two reconstructions into one.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use av_core::IndexT;
use av_features::DescriberType;
use av_matching::matches::PairwiseMatches;
use av_numeric::random::Mt19937;
use av_sfmdata::SfmData;
use nalgebra::Vector3;

use crate::align;
use crate::similarity::{Similarity, estimate_with_inliers};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("both scenes have the {what} {id}")]
    Common { what: &'static str, id: IndexT },
    #[error("both scenes have the {what} {id}, but it differs")]
    Differs { what: &'static str, id: IndexT },
    #[error("only {0} landmarks of one scene match one of the other; 3 are needed")]
    FewMatches(usize),
    #[error("no transformation takes the landmarks of one scene to those of the other")]
    NoAlignment,
}

/// Fails if both have an entry with the same identifier.
fn disjoint<V>(
    what: &'static str,
    a: &BTreeMap<IndexT, V>,
    b: &BTreeMap<IndexT, V>,
) -> Result<(), Error> {
    match b.keys().find(|id| a.contains_key(id)) {
        Some(&id) => Err(Error::Common { what, id }),
        None => Ok(()),
    }
}

/// Fails if both have an entry with the same identifier that is not the same.
fn consistent<V: PartialEq>(
    what: &'static str,
    a: &BTreeMap<IndexT, V>,
    b: &BTreeMap<IndexT, V>,
) -> Result<(), Error> {
    match b.iter().find(|(id, v)| a.get(id).is_some_and(|m| m != *v)) {
        Some((&id, _)) => Err(Error::Differs { what, id }),
        None => Ok(()),
    }
}

/// Moves what `from` has and `into` lacks.
fn add<V>(into: &mut BTreeMap<IndexT, V>, from: BTreeMap<IndexT, V>) {
    for (id, value) in from {
        into.entry(id).or_insert(value);
    }
}

/// Adds everything but the landmarks, whose identifiers must be right already.
fn add_rest(sfm: &mut SfmData, other: SfmData) {
    for (mine, theirs) in [
        (&mut sfm.features_folders, other.features_folders),
        (&mut sfm.matches_folders, other.matches_folders),
    ] {
        for folder in theirs {
            if !mine.contains(&folder) {
                mine.push(folder);
            }
        }
    }
    add(&mut sfm.views, other.views);
    add(&mut sfm.image_groups, other.image_groups);
    add(&mut sfm.ancestors, other.ancestors);
    add(&mut sfm.intrinsics, other.intrinsics);
    add(&mut sfm.poses, other.poses);
    add(&mut sfm.rigs, other.rigs);
    add(&mut sfm.survey_points, other.survey_points);
    add(&mut sfm.constraint_points, other.constraint_points);
    sfm.rotation_priors.extend(other.rotation_priors);
    sfm.constraints_2d.extend(other.constraints_2d);
}

/// Adds another scene that is in the same coordinate system. Entries with the same identifier are
/// an error, but for intrinsics and rigs that are the same. With `ignore_duplicates`, those of
/// `sfm` are kept instead, though never for rigs that differ, nor for landmarks.
pub fn copy(sfm: &mut SfmData, mut other: SfmData, ignore_duplicates: bool) -> Result<(), Error> {
    if !ignore_duplicates {
        disjoint("view", &sfm.views, &other.views)?;
        disjoint("image group", &sfm.image_groups, &other.image_groups)?;
        disjoint("pose", &sfm.poses, &other.poses)?;
        consistent("intrinsic", &sfm.intrinsics, &other.intrinsics)?;
    }
    consistent("rig", &sfm.rigs, &other.rigs)?;
    disjoint("landmark", &sfm.landmarks, &other.landmarks)?;
    sfm.landmarks.append(&mut other.landmarks);
    add_rest(sfm, other);
    Ok(())
}

/// The pairs of a landmark of `a` and one of `b` with a match between their features.
fn matched(a: &SfmData, b: &SfmData, matches: &PairwiseMatches) -> Vec<(IndexT, IndexT)> {
    // By view, kind and feature.
    type Seen = HashMap<(IndexT, DescriberType, IndexT), IndexT>;
    let seen = |sfm: &SfmData| -> Seen {
        let landmarks = sfm.landmarks.iter();
        landmarks
            .flat_map(|(&id, landmark)| {
                let observations = landmark.observations.iter();
                observations.filter_map(move |(&view, o)| {
                    Some(((view, landmark.describer, o.feature?), id))
                })
            })
            .collect()
    };
    let (in_a, in_b) = (seen(a), seen(b));
    let only = |sfm: &SfmData, other: &SfmData, view: &IndexT| {
        sfm.views.contains_key(view) && !other.views.contains_key(view)
    };
    let mut pairs = BTreeSet::new();
    for ((first, second), kinds) in matches {
        let reversed = if only(a, b, first) && only(b, a, second) {
            false
        } else if only(b, a, first) && only(a, b, second) {
            true
        } else {
            continue;
        };
        for (&kind, found) in kinds {
            for m in found {
                let (mut of_a, mut of_b) = ((*first, kind, m.i), (*second, kind, m.j));
                if reversed {
                    std::mem::swap(&mut of_a, &mut of_b);
                }
                if let (Some(&of_a), Some(&of_b)) = (in_a.get(&of_a), in_b.get(&of_b)) {
                    pairs.insert((of_a, of_b));
                }
            }
        }
    }
    pairs.into_iter().collect()
}

/// Gives the intrinsics of `other` that are not what `sfm` has under the same identifier one of
/// their own. The same camera has the same identifier in both, but each reconstruction has
/// refined it by itself, and its poses and points only fit its own.
fn separate_intrinsics(sfm: &SfmData, other: &mut SfmData) {
    let differing: Vec<IndexT> = (other.intrinsics.iter())
        .filter(|(id, theirs)| sfm.intrinsics.get(id).is_some_and(|mine| mine != *theirs))
        .map(|(&id, _)| id)
        .collect();
    for id in differing {
        let mut own = id;
        while sfm.intrinsics.contains_key(&own) || other.intrinsics.contains_key(&own) {
            own = own.wrapping_add(1);
        }
        let intrinsic = other.intrinsics.remove(&id).expect("is listed");
        other.intrinsics.insert(own, intrinsic);
        for view in other.views.values_mut() {
            if view.intrinsic == Some(id) {
                view.intrinsic = Some(own);
            }
        }
        tracing::info!("the intrinsic {id} differs between the scenes: the second's is now {own}");
    }
}

/// Moves `sfm` into the coordinate system of `other` by the landmarks that `matches` between
/// their images connect, and adds `other` to it. Landmarks that turn out to be the same point
/// become one, at the place it has in `sfm`. The scenes must have no view in common.
pub fn by_landmarks(
    sfm: &mut SfmData,
    mut other: SfmData,
    matches: &PairwiseMatches,
    generator: &mut Mt19937,
) -> Result<Similarity, Error> {
    disjoint("view", &sfm.views, &other.views)?;
    disjoint("image group", &sfm.image_groups, &other.image_groups)?;
    disjoint("pose", &sfm.poses, &other.poses)?;
    consistent("rig", &sfm.rigs, &other.rigs)?;

    let pairs = matched(sfm, &other, matches);
    tracing::info!("{} pairs of landmarks match", pairs.len());
    if pairs.len() < 3 {
        return Err(Error::FewMatches(pairs.len()));
    }
    let from: Vec<Vector3<f64>> = (pairs.iter())
        .map(|(id, _)| sfm.landmarks[id].position)
        .collect();
    let to: Vec<Vector3<f64>> = (pairs.iter())
        .map(|(_, id)| other.landmarks[id].position)
        .collect();
    let (similarity, inliers) =
        estimate_with_inliers(&from, &to, generator).ok_or(Error::NoAlignment)?;
    tracing::info!("{} of them agree on where the scenes lie", inliers.len());

    align::apply(sfm, &similarity);

    let same: BTreeMap<IndexT, IndexT> = (inliers.iter())
        .map(|&k| (pairs[k].1, pairs[k].0))
        .collect();
    let mut next = sfm.landmarks.keys().next_back().map_or(0, |id| id + 1);
    let mut renamed: HashMap<IndexT, IndexT> = HashMap::new();
    for (id, landmark) in std::mem::take(&mut other.landmarks) {
        let into = if let Some(&mine) = same.get(&id) {
            let into = sfm.landmarks.get_mut(&mine).expect("is matched");
            for (view, o) in landmark.observations {
                into.observations.entry(view).or_insert(o);
            }
            mine
        } else {
            sfm.landmarks.insert(next, landmark);
            next += 1;
            next - 1
        };
        renamed.insert(id, into);
    }
    // These name landmarks.
    for (id, mut point) in std::mem::take(&mut other.constraint_points) {
        if let Some(&into) = renamed.get(&id) {
            point.landmark = into;
            other.constraint_points.insert(into, point);
        }
    }

    separate_intrinsics(sfm, &mut other);
    add_rest(sfm, other);
    Ok(similarity)
}

#[cfg(test)]
mod tests {
    use av_matching::matches::IndMatch;
    use nalgebra::Rotation3;

    use super::*;
    use crate::bundle::tests::{cameras, scene};

    /// Splits a scene by its views, each half with the landmarks it sees.
    fn half(whole: &SfmData, keep: impl Fn(IndexT) -> bool) -> SfmData {
        let mut part = whole.clone();
        part.views.retain(|&id, _| keep(id));
        let poses: BTreeSet<IndexT> = part.views.values().filter_map(|v| v.pose).collect();
        part.poses.retain(|id, _| poses.contains(id));
        for landmark in part.landmarks.values_mut() {
            landmark.observations.retain(|&view, _| keep(view));
        }
        part.landmarks.retain(|_, l| !l.observations.is_empty());
        part
    }

    #[test]
    fn halves_of_a_scene_come_together_again() {
        let mut whole = scene(&cameras()[0]);
        // Every observation has a feature, named by its landmark.
        for (&id, landmark) in &mut whole.landmarks {
            for o in landmark.observations.values_mut() {
                o.feature = Some(id);
            }
        }
        let views: Vec<IndexT> = whole.views.keys().copied().collect();
        let middle = views[views.len() / 2];
        let b = half(&whole, |view| view >= middle);
        let mut a = half(&whole, |view| view < middle);
        let (first, second) = (views[0], middle);
        let common: Vec<IndMatch> = (whole.landmarks.iter())
            .filter(|(_, l)| {
                l.observations.contains_key(&first) && l.observations.contains_key(&second)
            })
            .map(|(&id, _)| IndMatch {
                i: id,
                j: id,
                ratio: 0.0,
            })
            .collect();
        assert!(common.len() > 10);
        let describer = whole.landmarks.values().next().unwrap().describer;
        let matches: PairwiseMatches =
            [((first, second), [(describer, common.clone())].into())].into();

        // One half lies elsewhere, and has refined its camera otherwise.
        let moved = Similarity {
            scale: 0.4,
            rotation: Rotation3::from_euler_angles(0.4, 1.0, -0.3).into_inner(),
            translation: Vector3::new(3.0, -2.0, 7.0),
        };
        align::apply(&mut a, &moved);
        let camera = *a.intrinsics.keys().next().unwrap();
        a.intrinsics.get_mut(&camera).unwrap().locked ^= true;

        let count = a.landmarks.len() + b.landmarks.len();
        let mut generator = Mt19937::new(Mt19937::DEFAULT_SEED);
        by_landmarks(&mut a, b, &matches, &mut generator).unwrap();

        assert_eq!(a.landmarks.len(), count - common.len());
        assert_eq!(a.views.len(), whole.views.len());
        assert_eq!(a.intrinsics.len(), whole.intrinsics.len() + 1);
        for (id, view) in &whole.views {
            let (expected, found) = (
                whole.camera(view).unwrap().1,
                a.camera(&a.views[id]).unwrap().1,
            );
            assert!((expected.center - found.center).norm() < 1e-9);
            assert!((expected.rotation - found.rotation).norm() < 1e-9);
        }
        assert_ne!(a.views[&first].intrinsic, a.views[&second].intrinsic);
        for m in &common {
            let expected = &whole.landmarks[&m.i];
            let found = &a.landmarks[&m.i];
            assert_eq!(expected.observations, found.observations);
            assert!((expected.position - found.position).norm() < 1e-9);
        }
    }

    #[test]
    fn copies_must_not_clash() {
        let whole = scene(&cameras()[0]);
        let last = *whole.views.keys().next_back().unwrap();
        let mut b = half(&whole, |view| view == last);
        let mut a = half(&whole, |view| view != last);
        assert!(matches!(
            copy(&mut a.clone(), b.clone(), true),
            Err(Error::Common {
                what: "landmark",
                ..
            })
        ));
        b.landmarks.clear();
        let mut merged = a.clone();
        copy(&mut merged, b.clone(), false).unwrap();
        assert_eq!(merged.views, whole.views);
        assert_eq!(merged.poses, whole.poses);
        assert!(copy(&mut merged, b.clone(), false).is_err());
        copy(&mut merged, b.clone(), true).unwrap();
        // An intrinsic with the same identifier has to be the same.
        for intrinsic in b.intrinsics.values_mut() {
            intrinsic.locked ^= true;
        }
        assert!(matches!(copy(&mut a, b, false), Err(Error::Differs { .. })));
    }
}
