use super::*;

#[test]
fn sides_are_multiples_of_patches() {
    assert_eq!(small_size((5712, 4284), 1.0, 504), (504, 378));
    assert_eq!(small_size((4284, 5712), 1.0, 504), (378, 504));
    // 283.5 rounds to 284, which is nearer to 280 than to 294.
    assert_eq!(small_size((1920, 1080), 1.0, 504), (504, 280));
    // Exactly between two, it is the larger, as in the reference.
    assert_eq!(small_size((504, 371), 1.0, 504), (504, 378));
    // An anamorphic image is seen as wide as it is.
    assert_eq!(small_size((1000, 1000), 2.0, 504), (504, 252));
    assert_eq!(small_size((10_000, 10), 1.0, 504), (504, 14));
}

#[test]
fn new_pixels_are_averages_of_areas() {
    let line: Vec<f32> = (0..5).flat_map(|i| [i as f32, 1.0, 10.0]).collect();
    let small = average(&line, (5, 1), (2, 1));
    // 0, 1 and half of 2; half of 2, 3 and 4.
    let expected = [0.8, 1.0, 10.0, 3.2, 1.0, 10.0];
    for (a, b) in small.iter().zip(expected) {
        assert!((a - b).abs() < 1e-5, "{small:?}");
    }
    for (from, to) in [(5712, 378), (1080, 280), (7, 7)] {
        for (first, shares) in areas(from, to) {
            assert!(first + shares.len() <= from);
            assert!((shares.iter().sum::<f32>() - 1.0).abs() < 1e-4);
        }
    }
}
