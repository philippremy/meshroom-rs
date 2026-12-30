use super::*;

#[test]
fn views_are_in_the_order_of_the_video() {
    let sorted = |images: &[(Option<u32>, &'static str)]| -> Vec<&str> {
        let images = in_order(images.to_vec(), |&(frame, path)| (frame, Path::new(path)));
        images.into_iter().map(|image| image.1).collect()
    };
    let numbered = [(Some(10), "f_10"), (Some(9), "f_9"), (Some(11), "f_11")];
    assert_eq!(sorted(&numbered), ["f_9", "f_10", "f_11"]);
    assert_eq!(sorted(&[(None, "b"), (Some(3), "a")]), ["a", "b"]);
    // Two videos.
    let twice = [(Some(1), "b/1"), (Some(1), "a/1"), (Some(2), "a/2")];
    assert_eq!(sorted(&twice), ["a/1", "a/2", "b/1"]);
}

#[test]
fn colors_differ() {
    assert_eq!(color(1), [0.0, 1.0, 0.0]);
    let colors: Vec<_> = (0..30).map(color).collect();
    for (i, a) in colors.iter().enumerate() {
        assert!(a.iter().any(|&v| v > 0.6), "{i}");
        for b in &colors[..i] {
            let off: f32 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
            assert!(off > 0.05, "{i}: {a:?}, {b:?}");
        }
    }
}
