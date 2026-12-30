use super::*;

#[test]
fn images_are_turned_and_back() {
    // Stored as    a b c    and to be turned clockwise (6): d a, e b, f c.
    //              d e f
    let stored = ['a', 'b', 'c', 'd', 'e', 'f'];
    let upright = |number| Orientation::new(number).upright(&stored, (3, 2));
    assert_eq!(upright(6), ['d', 'a', 'e', 'b', 'f', 'c']);
    assert_eq!(upright(8), ['c', 'f', 'b', 'e', 'a', 'd']);
    assert_eq!(upright(3), ['f', 'e', 'd', 'c', 'b', 'a']);
    assert_eq!(Orientation::new(6).turned((3, 2)), (2, 3));
    let image: Vec<usize> = (0..35).collect();
    for number in 0..10 {
        let orientation = Orientation::new(number);
        let upright = orientation.upright(&image, (7, 5));
        assert_eq!(orientation.as_stored(&upright, (7, 5)), image, "{number}");
    }
}
