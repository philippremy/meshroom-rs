use super::*;

#[test]
fn kernels_are_opencvs() {
    // cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (5, 5)) and (3, 3).
    assert_eq!(ellipse(5), [(0, 1), (-2, 3), (-2, 3), (-2, 3), (0, 1)]);
    assert_eq!(ellipse(3), [(0, 1), (-1, 2), (0, 1)]);
    assert_eq!(ellipse(1), [(0, 1)]);
}

/// A square of 8 values a side that is positive in some columns.
fn columns(on: std::ops::Range<usize>) -> Vec<f32> {
    (0..64)
        .map(|i| if on.contains(&(i % 8)) { 1.0 } else { -1.0 })
        .collect()
}

#[test]
fn instances_are_enlarged() {
    let mut mask = vec![false; 32 * 16];
    add(&mut mask, (32, 16), &[columns(2..4)], 8, 11);
    // Four pixels for a value; the edge is halfway between two values.
    let expected: Vec<bool> = (0..32 * 16).map(|i| (8..16).contains(&(i % 32))).collect();
    assert_eq!(mask, expected);
    add(&mut mask, (32, 16), &[vec![-1.0; 64]], 8, 11);
    assert_eq!(mask, expected);
}

#[test]
fn gaps_between_instances_are_closed() {
    let size = (32, 32);
    let two = [columns(0..3), columns(4..8)];
    let filled = |bonding| {
        let mut mask = vec![false; 32 * 32];
        add(&mut mask, size, &two, 8, bonding);
        mask.iter().filter(|&&on| on).count()
    };
    assert_eq!(filled(0), 32 * 28);
    assert_eq!(filled(3), 32 * 28);
    assert_eq!(filled(11), 32 * 32);
}
