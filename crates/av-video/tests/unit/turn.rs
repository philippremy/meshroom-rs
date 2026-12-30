use super::*;

/// 1 2 3
/// 4 5 6
fn turned(turn: [f64; 4]) -> ((usize, usize), Vec<usize>) {
    Turn::new(turn).unwrap().apply((3, 2), |x, y| 1 + x + 3 * y)
}

#[test]
fn frames_are_turned_upright() {
    assert_eq!(turned([1.0, 0.0, 0.0, 1.0]).1, [1, 2, 3, 4, 5, 6]);
    // Clockwise by 90 degrees, as a phone held upright writes.
    assert_eq!(
        turned([0.0, 1.0, -1.0, 0.0]),
        ((2, 3), vec![4, 1, 5, 2, 6, 3])
    );
    assert_eq!(turned([-1.0, 0.0, 0.0, -1.0]).1, [6, 5, 4, 3, 2, 1]);
    assert_eq!(
        turned([0.0, -1.0, 1.0, 0.0]),
        ((2, 3), vec![3, 6, 2, 5, 1, 4])
    );
    // Mirrored.
    assert_eq!(turned([-1.0, 0.0, 0.0, 1.0]).1, [3, 2, 1, 6, 5, 4]);
    assert_eq!(turned([0.0, 1.0, 1.0, 0.0]).1, [1, 4, 2, 5, 3, 6]);
    assert_eq!(Turn::new([0.7, 0.7, -0.7, 0.7]), None);
    assert_eq!(Turn::new([0.0; 4]), None);
}
