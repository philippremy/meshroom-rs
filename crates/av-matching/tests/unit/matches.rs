use super::*;

fn at(x: f32, y: f32) -> PointFeature {
    PointFeature {
        x,
        y,
        scale: 1.0,
        orientation: 0.0,
    }
}

#[test]
fn a_position_is_matched_once_and_the_best_match_wins() {
    // Features 0 and 1 of each image are one point with two orientations.
    let first = [at(1.0, 2.0), at(1.0, 2.0), at(1.0, 3.0), at(0.0, 9.0)];
    let second = [at(5.0, 5.0), at(5.0, 5.0), at(6.0, 5.0), at(7.0, 5.0)];
    let m = |i, j, ratio| IndMatch { i, j, ratio };
    let mut matches = vec![
        // Both orientations matched to the same point.
        m(0, 0, 0.5),
        m(1, 1, 0.25),
        // The same first position matched elsewhere.
        m(0, 2, 0.75),
        // Another first position matched to the taken second one.
        m(2, 0, 0.5),
        m(3, 3, 0.5),
    ];
    let expected = [m(3, 3, 0.5), m(1, 1, 0.25)];
    for _ in 0..matches.len() {
        matches.rotate_left(1);
        let mut kept = matches.clone();
        deduplicate(&mut kept, &first, &second, |m| m.ratio.into());
        assert_eq!(kept, expected);
    }
}

#[test]
fn files_are_read_back_and_cut_down() {
    let text = "7 3\n2\nsift 3\n0 1\n2 3\n4 5\ndspsift 1\n6 7\n7 9\n1\nsift 1\n0 0\n";
    let mut matches = parse(text).unwrap();
    let mut out = Vec::new();
    write_to(&mut out, matches.iter()).unwrap();
    assert_eq!(out, text.as_bytes());
    assert!(parse("7 3\n1\nsift 2\n0 1\n").is_err());

    let views = BTreeSet::from([3, 7]);
    select(&mut matches, &views, &[DescriberType::Sift], 2, 2);
    assert_eq!(matches.keys().collect::<Vec<_>>(), [&(7, 3)]);
    let kept = &matches[&(7, 3)];
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[&DescriberType::Sift].len(), 2);
    // Too few: the list is emptied, the pair stays.
    select(&mut matches, &views, &[DescriberType::Sift], 3, 0);
    assert!(matches[&(7, 3)][&DescriberType::Sift].is_empty());
}

#[test]
fn files_list_pairs_and_types() {
    let matches = PairwiseMatches::from([(
        (7, 3),
        MatchesPerDesc::from([(
            DescriberType::DspSift,
            vec![IndMatch {
                i: 4,
                j: 5,
                ratio: 0.5,
            }],
        )]),
    )]);
    let mut out = Vec::new();
    write_to(&mut out, matches.iter()).unwrap();
    assert_eq!(out, b"7 3\n1\ndspsift 1\n4 5\n");
}
