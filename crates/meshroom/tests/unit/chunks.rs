use super::*;

#[test]
fn chunks_cover_their_range() {
    assert_eq!(range(0, 40, 100), (0, 40));
    assert_eq!(range(2, 40, 100), (80, 20));
    assert_eq!(items(2, 40, 100).unwrap(), "80 to 99");
    assert_eq!(items(2, 4, 9).unwrap(), "8");
    assert_eq!(items(2, 1, 9), None);
}

#[test]
fn a_nodes_progress_is_that_of_its_chunks() {
    use Status::{Running, Submitted, Success};
    assert_eq!(whole(&[Running], |_| None), None);
    assert_eq!(whole(&[Running], |_| Some(0.4)), Some(0.4));
    let chunks = [Success, Success, Running, Submitted];
    assert_eq!(whole(&chunks, |_| None), Some(0.5));
    assert_eq!(whole(&chunks, |_| Some(0.5)), Some(0.625));
}

#[test]
fn durations_are_short() {
    assert_eq!(duration(3.21), "3.2 s");
    assert_eq!(duration(125.0), "2 min 05 s");
    assert_eq!(duration(3720.0), "1 h 02 min");
}
