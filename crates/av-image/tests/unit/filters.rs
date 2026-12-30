use super::*;

#[test]
fn a_broken_value_becomes_the_mean_around_it() {
    let mut pixels = vec![[1.0, 2.0, 3.0, 1.0]; 9];
    pixels[0][1] = 11.0;
    pixels[4] = [f32::NAN, f32::INFINITY, 3.0, 1.0];
    assert_eq!(fix_non_finite(&mut pixels, (3, 3)), 1);
    assert_eq!(pixels[4], [1.0, 25.0 / 8.0, 3.0, 1.0]);
}

#[test]
fn contrast_keeps_black_middle_white_and_alpha() {
    let mut pixels = vec![[0.0, 0.5, 1.0, 0.3], [0.25, 0.75, 0.5, 1.0]];
    contrast(&mut pixels, 5.0);
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-6, "{a} {b}");
    near(pixels[0][0], 0.0);
    near(pixels[0][1], 0.5);
    near(pixels[0][2], 1.0);
    assert_eq!(pixels[0][3], 0.3);
    assert!(pixels[1][0] < 0.2 && pixels[1][1] > 0.8);
    let mut same = pixels.clone();
    contrast(&mut same, 0.0);
    assert_eq!(same, pixels);
}

#[test]
fn images_are_turned_as_exif_says() {
    // The letters of the picture
    //   a b c
    //   d e f
    // stored in each orientation.
    let stored = [
        ("abcdef", 3),
        ("cbafed", 3),
        ("fedcba", 3),
        ("defabc", 3),
        ("adbecf", 2),
        ("cfbead", 2),
        ("fcebda", 2),
        ("daebfc", 2),
    ];
    let pixels = |text: &str| -> Vec<Pixel> {
        text.bytes()
            .map(|b| [f32::from(b), 0.0, 0.0, 1.0])
            .collect()
    };
    for (k, (text, width)) in stored.into_iter().enumerate() {
        let (found, size) = reorient(pixels(text), (width, 6 / width), k as i32 + 1);
        assert_eq!((found, size), (pixels("abcdef"), (3, 2)), "{}", k + 1);
    }
}

#[test]
fn past_the_border_the_image_is_mirrored() {
    let found: Vec<usize> = (-4..8).map(|k| mirrored(k, 4)).collect();
    assert_eq!(found, [2, 3, 2, 1, 0, 1, 2, 3, 2, 1, 0, 1]);
    assert_eq!(mirrored(-3, 1), 0);
}
