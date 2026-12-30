use super::*;
use crate::matches::{IndMatch, MatchesPerDesc};

/// The pairs of views, each with its matches.
type Listed<'a> = &'a [((IndexT, IndexT), &'a [(u32, u32)])];

fn matches(pairs: Listed) -> PairwiseMatches {
    pairs
        .iter()
        .map(|&(views, list)| {
            let list = list
                .iter()
                .map(|&(i, j)| IndMatch { i, j, ratio: 0.0 })
                .collect();
            (views, MatchesPerDesc::from([(DescriberType::Sift, list)]))
        })
        .collect()
}

fn features(tracks: &Tracks) -> Vec<Vec<(IndexT, u32)>> {
    tracks.tracks.iter().map(|t| t.features.clone()).collect()
}

#[test]
fn stored_tracks_are_written_as_they_are_read() {
    let data = br#"[[0,{"descType":"sift","featPerView":[[1,{"featureId":3,"coords":[10.5,20.25],"scale":2.0,"depth":-1.0}],[4,{"featureId":0,"coords":[0.1,7.0],"scale":1.5,"depth":3.5}]]}],[2,{"descType":"sift","featPerView":[[2,{"featureId":9,"coords":[1.0,2.0],"scale":1.0,"depth":-1.0}]]}]]"#;
    let tracks = parse(data).unwrap();
    let folder = std::env::current_dir()
        .unwrap()
        .join("../../tmp/test-tracks");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("stored_{}.json", std::process::id()));
    save_stored(&tracks, &path).unwrap();
    let again = load(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(tracks, again);
}

#[test]
fn a_fork_keeps_the_feature_with_the_most_matches() {
    // Feature 1 of view 1 has two matches, feature 0 one.
    let forked = matches(&[
        ((1, 2), &[(1, 0)]),
        ((1, 3), &[(1, 0)]),
        ((1, 4), &[(0, 0)]),
        ((2, 4), &[(0, 0)]),
    ]);
    assert_eq!(
        features(&build(&forked, false, 2)),
        [vec![(1, 1), (2, 0), (3, 0), (4, 0)]]
    );
}

#[test]
fn a_fork_of_equals_keeps_the_feature_numbered_first() {
    // Features 0 and 1 of view 1 end up in one track.
    let matches = matches(&[
        ((1, 2), &[(0, 0)]),
        ((1, 3), &[(1, 0)]),
        ((2, 3), &[(0, 0)]),
    ]);
    assert_eq!(
        features(&build(&matches, false, 2)),
        [vec![(1, 0), (2, 0), (3, 0)]]
    );
    let without = build(&matches, true, 2);
    assert!(without.tracks.is_empty());
    assert_eq!(without.dropped, 1);
}

#[test]
fn tracks_are_numbered_by_their_representative() {
    let matches = matches(&[((1, 2), &[(1, 1)]), ((1, 3), &[(0, 9)])]);
    // The representative of each is its feature in the later view.
    assert_eq!(
        features(&build(&matches, true, 2)),
        [vec![(1, 1), (2, 1)], vec![(1, 0), (3, 9)]]
    );
    assert_eq!(build(&matches, true, 3).dropped, 2);
}

#[test]
fn a_tracks_file_is_read() {
    let text = br#"[[4,{"descType":"sift","featPerView":[[7,{"featureId":1,"coords":[1.5,2.0]}],[3,{"featureId":0,"coords":[3.0,4.0],"scale":2.0,"depth":5.0}]]}],
            [9,{"descType":"sift","featPerView":[[3,{"featureId":2,"coords":[0.0,0.0]}]]}]]"#;
    let tracks = parse(text).unwrap();
    assert_eq!(tracks[&4].observations[0].0, 3);
    let plain = tracks[&4].observation(7).unwrap();
    assert_eq!((plain.scale, plain.depth), (1.0, -1.0));
    assert_eq!(covisible_pairs(&tracks), BTreeSet::from([(3, 7)]));
    let views = per_view(&tracks);
    assert_eq!(views[&3], [4, 9]);
    assert_eq!(common(&views[&3], &views[&7]), [4]);
}

#[test]
fn written_as_a_list_of_numbered_tracks() {
    let tracks = build(&matches(&[((1, 2), &[(0, 0)])]), true, 2).tracks;
    let feature = PointFeature {
        x: 1.5,
        y: 2.0,
        scale: 3.0,
        orientation: 0.0,
    };
    let mut all = Features::new();
    all.insert((1, DescriberType::Sift), vec![feature]);
    let mut out = Vec::new();
    assert!(write_to(&mut out, &tracks, &all).is_err());
    all.insert((2, DescriberType::Sift), vec![feature]);
    out.clear();
    write_to(&mut out, &tracks, &all).unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "[[0,{\"descType\":\"sift\",\"featPerView\":[\
             [1,{\"featureId\":0,\"coords\":[1.5,2.0],\"scale\":3.0,\"depth\":-1.0}],\
             [2,{\"featureId\":0,\"coords\":[1.5,2.0],\"scale\":3.0,\"depth\":-1.0}]]}]]"
    );
}

/// Tracks from their features, as (view, feature).
fn stored(tracks: &[(DescriberType, &[(IndexT, u32)])]) -> StoredTracks {
    let track = |&(describer, features): &(DescriberType, &[(IndexT, u32)])| StoredTrack {
        describer,
        observations: (features.iter())
            .map(|&(view, feature)| {
                let coords = [f64::from(view), f64::from(feature)];
                let o = Observation {
                    feature,
                    coords,
                    scale: 1.0,
                    depth: -1.0,
                };
                (view, o)
            })
            .collect(),
    };
    tracks.iter().map(track).enumerate().collect()
}

fn merged(files: &[StoredTracks]) -> StoredTracks {
    let mut merger = Merger::default();
    files.iter().for_each(|file| merger.add(file.clone()));
    merger.finish()
}

/// The cases of upstream's `tracksMerger_test.cpp`.
#[test]
fn tracks_that_share_a_feature_are_merged() {
    use DescriberType::{Akaze, Sift};
    type Case<'a> = &'a [(DescriberType, &'a [(IndexT, u32)])];
    let cases: [(Case, Case, Case); 7] = [
        // None shared.
        (
            &[(Sift, &[(0, 1), (1, 2)])],
            &[(Sift, &[(0, 3), (2, 4)])],
            &[(Sift, &[(0, 1), (1, 2)]), (Sift, &[(0, 3), (2, 4)])],
        ),
        (
            &[(Sift, &[(0, 1), (1, 2)])],
            &[(Sift, &[(0, 1), (2, 5)])],
            &[(Sift, &[(0, 1), (1, 2), (2, 5)])],
        ),
        // Both in one file.
        (
            &[(Sift, &[(0, 1), (1, 2)]), (Sift, &[(1, 2), (2, 3)])],
            &[],
            &[(Sift, &[(0, 1), (1, 2), (2, 3)])],
        ),
        // Of different kinds.
        (
            &[(Sift, &[(0, 1), (1, 2)])],
            &[(Akaze, &[(0, 1), (1, 2)])],
            &[(Sift, &[(0, 1), (1, 2)]), (Akaze, &[(0, 1), (1, 2)])],
        ),
        // The longest wins, though it shares less.
        (
            &[
                (Sift, &[(0, 1), (1, 1), (2, 1), (3, 1)]),
                (Sift, &[(4, 2), (5, 2)]),
            ],
            &[(Sift, &[(0, 1), (4, 2), (5, 2), (6, 9)])],
            &[
                (Sift, &[(0, 1), (1, 1), (2, 1), (3, 1), (6, 9)]),
                (Sift, &[(4, 2), (5, 2)]),
            ],
        ),
        // Of equally long ones, that which shares more.
        (
            &[
                (Sift, &[(0, 1), (1, 1), (2, 1)]),
                (Sift, &[(3, 2), (4, 2), (5, 2)]),
            ],
            &[(Sift, &[(0, 1), (3, 2), (4, 2), (6, 9)])],
            &[
                (Sift, &[(0, 1), (1, 1), (2, 1)]),
                (Sift, &[(3, 2), (4, 2), (5, 2), (6, 9)]),
            ],
        ),
        // Else the first.
        (
            &[(Sift, &[(0, 1), (1, 1), (2, 1)]), (Sift, &[(3, 2), (4, 2)])],
            &[(Sift, &[(0, 1), (3, 2), (4, 2), (6, 9)])],
            &[
                (Sift, &[(0, 1), (1, 1), (2, 1), (6, 9)]),
                (Sift, &[(3, 2), (4, 2)]),
            ],
        ),
    ];
    for (first, second, expected) in cases {
        assert_eq!(merged(&[stored(first), stored(second)]), stored(expected));
    }
    assert!(merged(&[StoredTracks::new()]).is_empty());
}
