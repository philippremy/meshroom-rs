use super::target;

#[test]
fn the_limits_hold_for_the_factor_only() {
    assert_eq!(target(1000, 0.5, 0, 0, 0), 500);
    assert_eq!(target(1000, 0.5, 0, 700, 0), 700);
    assert_eq!(target(1000, 0.5, 0, 0, 300), 300);
    assert_eq!(target(1000, 0.0, 0, 0, 300), 0);
    assert_eq!(target(1000, 0.5, 90, 700, 800), 90);
}
