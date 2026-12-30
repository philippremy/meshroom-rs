use super::*;

#[test]
fn hull_of_a_square_and_of_a_line() {
    let p = Vector2::new;
    let square = [
        p(2.0, 2.0),
        p(0.0, 0.0),
        p(1.0, 1.0),
        p(2.0, 0.0),
        p(1.0, 0.0),
        p(0.0, 2.0),
        p(0.0, 0.0),
    ];
    assert_eq!(hull_area(&square), 4.0);
    assert_eq!(hull_area(&[p(0.0, 0.0), p(1.0, 1.0), p(3.0, 3.0)]), 0.0);
    let triangle = [p(10.0, 10.0), p(14.0, 10.0), p(10.0, 13.0)];
    assert_eq!(hull_area(&triangle), 6.0);
}
