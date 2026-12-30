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
    let matches: PairwiseMatches = [((first, second), [(describer, common.clone())].into())].into();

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
