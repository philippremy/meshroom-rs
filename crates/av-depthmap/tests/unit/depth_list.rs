use super::*;

#[test]
fn the_finest_step_of_any_view_is_taken() {
    let coarse = vec![1.0, 2.0, 3.0, 4.0];
    let fine = vec![2.0, 2.25, 2.5];
    let depths = steps(1.0, 3.6, 1.0, &[coarse, fine]);
    // Below its range a view counts with its first step; past it, not at all.
    assert_eq!(depths, [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 2.5, 3.5]);
}

#[test]
fn the_nearest_value_of_a_sorted_list() {
    let list = [1.0, 2.0, 4.0];
    assert_eq!(nearest(&list, 0.0), Some(0));
    assert_eq!(nearest(&list, 2.9), Some(1));
    assert_eq!(nearest(&list, 3.0), Some(2));
    assert_eq!(nearest(&list, 4.5), None);
}
