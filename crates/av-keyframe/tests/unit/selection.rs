use super::*;

fn picture(width: usize, height: usize, value: impl Fn(usize, usize) -> u8) -> Gray {
    Gray {
        width,
        height,
        values: (0..width * height)
            .map(|k| value(k % width, k / width))
            .collect(),
    }
}

#[test]
fn a_mask_hides_what_is_sharp() {
    // Stripes left, nothing right.
    let image = picture(
        80,
        40,
        |x, _| if x < 40 { (x % 2 * 200) as u8 } else { 100 },
    );
    let all = sharpness(&image, 20, None).unwrap();
    assert!(all > 300.0, "{all}");
    let right = picture(80, 40, |x, _| if x > 42 { 255 } else { 0 });
    assert_eq!(sharpness(&image, 20, Some(&right)).unwrap(), 0.0);
    let left = picture(80, 40, |x, _| if x < 40 { 255 } else { 0 });
    let left = sharpness(&image, 20, Some(&left)).unwrap();
    assert!((left - all).abs() < 10.0, "{left}, {all}");
    assert!(sharpness(&image, 41, None).is_err());
}

#[test]
fn even_steps_keep_to_their_limits() {
    assert_eq!(select_evenly(100, 12, 36, 0), [0, 24, 48, 72, 96]);
    assert_eq!(select_evenly(100, 12, 36, 3), [0, 34, 68]);
    assert_eq!(select_evenly(100, 10, 0, 4), [0, 26, 52, 78]);
    assert_eq!(select_evenly(100, 12, 20, 2), [0, 20]);
    assert_eq!(select_evenly(3, 0, 0, 0), [0, 1, 2]);
}

fn scores(motion: f64) -> Scores {
    let mut scores = Scores {
        sharpness: vec![1.0; 101],
        motion: vec![motion; 101],
        side: 100,
    };
    scores.motion[0] = -1.0;
    scores
}

#[test]
fn the_sharpest_frame_between_motions_is_taken() {
    let mut scores = scores(1.0);
    // Parts of 25 frames, each with a middle.
    assert_eq!(select_by_motion(&scores, 25.0, 1, 0), [12, 37, 62, 87]);
    scores.sharpness[30] = 1.9;
    // Not enough, so close to the end.
    scores.sharpness[51] = 1.7;
    assert_eq!(select_by_motion(&scores, 25.0, 1, 0), [12, 30, 62, 87]);
    // Too few and too many.
    assert!(select_by_motion(&scores, 25.0, 10, 0).len() >= 10);
    assert!(select_by_motion(&scores, 2.0, 1, 10).len() <= 10);
}

#[test]
fn frames_that_cannot_be_read_are_not_taken() {
    let mut scores = scores(1.0);
    for k in 5..20 {
        scores.sharpness[k] = -1.0;
        scores.motion[k] = -1.0;
    }
    let taken = select_by_motion(&scores, 25.0, 1, 0);
    assert!(taken.iter().all(|k| !(5..20).contains(k)), "{taken:?}");
    let still = Scores {
        motion: vec![0.0; 101],
        ..scores
    };
    assert_eq!(select_by_motion(&still, 25.0, 10, 0).len(), 10);
}

#[test]
fn masks_belong_to_frames_by_name_or_order() {
    let paths = |names: &[&str]| names.iter().map(PathBuf::from).collect::<Vec<_>>();
    let frames = Frames::Images(paths(&["a/2.jpg", "a/1.jpg"]));
    let named = match_masks(&frames, paths(&["m/1.exr", "m/2.exr", "m/3.exr"])).unwrap();
    assert_eq!(named, paths(&["m/2.exr", "m/1.exr"]));
    let ordered = match_masks(&frames, paths(&["m/x.exr", "m/y.exr"])).unwrap();
    assert_eq!(ordered, paths(&["m/x.exr", "m/y.exr"]));
    assert!(match_masks(&frames, paths(&["m/x.exr"])).is_err());
}
