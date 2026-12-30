use av_sfmdata::{ImageInfo, View};

use super::*;

/// Views given as identifier, image path and frame.
fn scene(views: &[(IndexT, &str, IndexT)]) -> SfmData {
    let mut data = SfmData::default();
    for &(id, path, frame) in views {
        let view = View {
            id,
            pose: None,
            rig: None,
            frame: Some(frame),
            image_group: None,
            intrinsic: None,
            resection: None,
            independent_pose: true,
            image: ImageInfo {
                path: path.to_owned(),
                ..ImageInfo::default()
            },
            ancestors: Vec::new(),
        };
        data.views.insert(id, view);
    }
    data
}

fn four() -> SfmData {
    scene(&[
        (10, "a/1.jpg", 3),
        (20, "a/10.jpg", 0),
        (30, "a/2.jpg", 1),
        (40, "a/3.jpg", 2),
    ])
}

#[test]
fn exhaustive_pairs_each_view_once() {
    let mut pairs = Pairs::new();
    exhaustive(&four(), &mut pairs);
    let expected = [(10, 20), (10, 30), (10, 40), (20, 30), (20, 40), (30, 40)];
    assert_eq!(pairs, Pairs::from(expected));
}

#[test]
fn neighbours_go_by_the_text_of_the_path() {
    // 1.jpg, 10.jpg, 2.jpg, 3.jpg
    let mut pairs = Pairs::new();
    sequential(&four(), 1, &mut pairs);
    assert_eq!(pairs, Pairs::from([(10, 20), (20, 30), (30, 40)]));

    let mut all = Pairs::new();
    sequential(&four(), 0, &mut all);
    assert_eq!(all.len(), 6);
}

#[test]
fn window_reaches_the_next_keyframe_on_each_side() {
    // By frame: 20, 30, 40, 10. The keyframes are 30 and 10.
    let keyframes = scene(&[(10, "", 3), (30, "", 1)]);
    let mut pairs = Pairs::new();
    keyframes_window(&four(), &keyframes, 1, &mut pairs).unwrap();
    let expected = [(20, 30), (30, 40), (10, 30), (10, 40)];
    assert_eq!(pairs, Pairs::from(expected));
}
