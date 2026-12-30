use super::*;

#[test]
fn versions_are_halved_until_small_enough() {
    for (width, last, count) in [(10000, 3840, 2), (3840, 3840, 0), (7680, 3840, 1)] {
        assert_eq!(smaller_versions(width, last), count);
    }
    assert_eq!(smaller_versions(100_000, 1), 8);
}
