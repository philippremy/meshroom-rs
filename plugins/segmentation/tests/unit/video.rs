use super::*;

/// A mask with a rectangle of these columns and rows.
fn mask(x: std::ops::Range<usize>, y: std::ops::Range<usize>) -> Vec<f32> {
    (0..MASK_SIDE * MASK_SIDE)
        .map(|i| {
            let on = x.contains(&(i % MASK_SIDE)) && y.contains(&(i / MASK_SIDE));
            if on { 5.0 } else { -5.0 }
        })
        .collect()
}

fn bits(x: std::ops::Range<usize>) -> Bits {
    Bits::of(&mask(x, 10..20))
}

#[test]
fn overlaps_are_measured() {
    assert_eq!(bits(0..100).area(), 1000);
    assert_eq!(bits(0..100).overlap(&bits(50..150)), 1.0 / 3.0);
    assert_eq!(bits(0..0).overlap(&bits(0..0)), 0.0);
}

#[test]
fn only_the_best_of_the_same_is_kept() {
    let found = |score, x| Instance {
        score,
        logits: mask(x, 10..20),
    };
    let all = vec![found(0.6, 0..100), found(0.9, 0..90), found(0.7, 95..195)];
    let scores: Vec<f32> = distinct(all).iter().map(|i| i.score).collect();
    assert_eq!(scores, [0.9, 0.7]);
}

#[test]
fn holes_and_specks_are_removed() {
    let mut logits = mask(10..30, 10..30);
    let at = |x: usize, y: usize| y * MASK_SIDE + x;
    // A hole of 16, one of 17, a speck.
    for i in 0..16 {
        logits[at(12 + i % 4, 12 + i / 4)] = -5.0;
    }
    for i in 0..17 {
        logits[at(12 + i, 25)] = -5.0;
    }
    logits[at(100, 100)] = 5.0;
    tidy(&mut logits, MASK_SIDE);
    assert_eq!(logits[at(12, 12)], 0.1);
    assert_eq!(logits[at(12, 25)], -5.0);
    assert_eq!(logits[at(100, 100)], -0.1);
    // What is small altogether stays.
    let mut small = mask(5..7, 5..7);
    tidy(&mut small, MASK_SIDE);
    assert_eq!(Bits::of(&small).area(), 4);
}

#[test]
fn found_and_followed_are_matched() {
    let followed = [bits(0..100), bits(150..200), bits(0..0)];
    let found = [
        (0.9, bits(5..100)),
        (0.75, bits(220..240)),
        (0.6, bits(250..270)),
    ];
    let got = matches(&found, &followed);
    assert_eq!(got.new, [1]);
    // What cannot be seen is not missed.
    assert_eq!(got.missed, [1]);
    assert_eq!(got.same, [vec![0], vec![], vec![]]);
    assert_eq!(got.better, BTreeMap::from([(0, 0)]));
    // Where nothing is followed yet, a lower score will do.
    assert_eq!(matches(&found, &[]).new, [0, 1, 2]);
    // Two followed that are the same: neither is corrected.
    let twice = matches(&found[..1], &[bits(0..100), bits(2..100)]);
    assert_eq!(twice.same, [vec![0, 1]]);
    assert!(twice.better.is_empty());
}

#[test]
fn the_one_hidden_last_is_covered() {
    let masks = [bits(0..100), bits(5..100), bits(150..200)];
    let which = |hidden: [Option<usize>; 3]| covered(&masks, &hidden);
    assert_eq!(which([Some(3), Some(7), None]), [false, true, false]);
    assert_eq!(which([Some(9), Some(7), Some(8)]), [true, false, false]);
    assert_eq!(which([None, Some(7), None]), [false; 3]);
}

#[test]
fn weak_masks_are_those_mostly_under_others() {
    let mut faint = mask(0..110, 10..20);
    faint.iter_mut().for_each(|v| *v *= 0.5);
    let masks = [faint, mask(0..100, 10..20)];
    assert_eq!(weak(&masks), [true, false]);
    assert!(weak(&[]).is_empty());
}

#[test]
fn the_past_is_recalled_in_order() {
    let mut past = Past::new(0, 0);
    assert_eq!(past.recall(1, 100).memories, [(0, &0)]);
    for frame in 1..10 {
        // In frame 8 it was not there.
        past.draw(frame, if frame == 8 { 0.0 } else { 0.9 }, frame);
    }
    let now = past.recall(10, 100);
    let expected = [
        (0, &0),
        (6, &3),
        (5, &4),
        (4, &5),
        (3, &6),
        (2, &7),
        (1, &9),
    ];
    assert_eq!(now.memories, expected);
    assert_eq!(now.pointers[0], (10.0 / 15.0, &0));
    assert_eq!(now.pointers[1], (1.0 / 15.0, &9));
    // The last frame counts, however badly it was seen.
    past.draw(10, 0.0, 10);
    let now = past.recall(11, 100);
    assert_eq!(now.memories[5..], [(2, &9), (1, &10)]);

    past.give(16, 16);
    let now = past.recall(17, 100);
    assert_eq!(now.memories[..2], [(0, &0), (0, &16)]);
    // What was close to the correction is forgotten.
    let before = [(6, &3), (5, &4), (4, &5), (3, &6), (2, &7)];
    assert_eq!(now.memories[2..], before);
}

#[test]
fn what_fails_its_trial_is_dropped() {
    let mut trial = Trial::new(10);
    trial.missed = 7;
    assert!(!trial.failed(20));
    trial.missed = 8;
    assert!(trial.failed(24));
    assert!(!trial.failed(25));
    let mut twin = Trial::new(10);
    twin.twice = BTreeMap::from([(0, 5), (1, 5)]);
    assert!(!twin.failed(20));
    twin.twice.insert(1, 8);
    assert!(twin.failed(20));
}

#[test]
fn masks_are_kept_without_what_is_empty() {
    let logits = mask(10..20, 280..288);
    let kept = Mask::new(3, 0.5, &logits).unwrap();
    assert_eq!((kept.columns, kept.rows), ((9, 21), (279, 288)));
    let back = kept.logits();
    assert!((back.iter().zip(&logits)).all(|(a, b)| (*a > 0.0) == (*b > 0.0)));
    assert!(Mask::new(3, 0.5, &mask(0..0, 0..0)).is_none());
}
