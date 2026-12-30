use super::*;

#[test]
fn a_border_is_taken_off_around_holes_but_not_at_the_image_sides() {
    let (width, height) = (23, 17);
    let set: Vec<bool> = (0..width * height).map(|k| k % 97 != 41).collect();
    let mask = Mask { width, height, set };
    for radius in [0, 1, 3, 30] {
        let found = erode(&mask, radius);
        for (k, &kept) in found.set.iter().enumerate() {
            let (x, y) = (k % width, k / width);
            let expected = (y.saturating_sub(radius)..=(y + radius).min(height - 1)).all(|j| {
                (x.saturating_sub(radius)..=(x + radius).min(width - 1))
                    .all(|i| mask.set[j * width + i])
            });
            assert_eq!(kept, expected, "{radius}: {x}, {y}");
        }
    }
}
