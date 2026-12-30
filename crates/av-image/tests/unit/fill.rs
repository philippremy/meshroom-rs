use super::*;

#[test]
fn a_hole_takes_the_colour_around_it_and_the_rest_is_left_alone() {
    let (w, h) = (8, 8);
    let mut rgb = vec![0.0f32; w * h * 3];
    let mut alpha = vec![1.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            if (3..5).contains(&x) && (3..5).contains(&y) {
                alpha[i] = 0.0;
            } else {
                rgb[i * 3..i * 3 + 3].copy_from_slice(&[0.5, 0.25, 1.0]);
            }
        }
    }
    fill_holes(w, h, &mut rgb, &alpha);
    for (i, a) in alpha.iter().enumerate() {
        let want = [0.5, 0.25, 1.0];
        for c in 0..3 {
            assert!(
                (rgb[i * 3 + c] - want[c]).abs() < 1e-5,
                "pixel {i} (alpha {a}) channel {c} is {}",
                rgb[i * 3 + c]
            );
        }
    }
}

#[test]
fn an_image_without_holes_is_unchanged() {
    let (w, h) = (6, 5);
    let rgb: Vec<f32> = (0..w * h * 3).map(|i| i as f32 / 100.0).collect();
    let mut filled = rgb.clone();
    fill_holes(w, h, &mut filled, &vec![1.0; w * h]);
    assert_eq!(filled, rgb);
}
