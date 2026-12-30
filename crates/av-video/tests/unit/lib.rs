use super::*;

#[test]
fn videos_are_known_by_name() {
    assert!(is_video(Path::new("a/IMG_1.MOV")));
    assert!(!is_video(Path::new("a/mov")));
    assert!(!is_video(Path::new("a/b.jpg")));
}

#[test]
fn what_is_no_video_is_an_error() {
    let missing = Video::open(Path::new("missing.mov")).unwrap_err();
    assert!(missing.to_string().contains("no such file"), "{missing}");
    assert!(Video::open(&Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml")).is_err());
}

/// 30 frames with a key frame every 10, some decoded in another order than shown and one
/// late. Frame k is gray by 20 + 7 k, with a white square at the top left as it is stored;
/// it is to be shown turned clockwise by 90 degrees.
#[test]
fn frames_are_found_by_number() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
    let video = Video::open(&path).unwrap();
    let info = video.info();
    assert_eq!(info.frames, 30);
    assert!((info.rate - 30.0).abs() < 1.0, "{}", info.rate);
    assert_eq!((info.focal_length, info.focal_length_in_35mm), (None, None));
    assert_eq!((&*info.make, &*info.model), ("Apple", "iPhone 15 Pro"));
    let check = |frame: &Frame, number: usize| {
        assert_eq!((frame.width, frame.height), (64, 96));
        let near = |x: usize, y: usize, value: usize| {
            for channel in frame.pixels[y * 64 + x] {
                let off = usize::from(channel).abs_diff(value);
                assert!(off <= 3, "frame {number}: {channel} for {value}");
            }
        };
        near(20, 60, 20 + 7 * number);
        near(56, 8, 255);
        near(8, 8, 20 + 7 * number);
    };
    let all: Vec<Frame> = (video.frames(0).unwrap()).map(Result::unwrap).collect();
    assert_eq!(all.len(), 30);
    for (number, frame) in all.iter().enumerate() {
        check(frame, number);
    }
    for first in [1, 9, 10, 13, 29] {
        let mut frames = video.frames(first).unwrap();
        assert_eq!(frames.next().unwrap().unwrap(), all[first], "{first}");
        assert_eq!(frames.number(), first + 1);
    }
    let mut frames = video.frames(3).unwrap();
    frames.skip_frame().unwrap();
    check(&frames.next().unwrap().unwrap(), 4);
    assert!(video.frames(30).is_err());
}
