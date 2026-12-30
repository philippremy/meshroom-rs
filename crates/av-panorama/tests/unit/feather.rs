use super::*;

#[test]
fn holes_take_the_colours_beside_them() {
    let colors = Raster::from_fn(16, 11, |x, _| [x as f32, 0.0, 1.0]);
    let mask = Raster::from_fn(16, 11, |x, _| x < 5);
    let filled = feather(&colors, &mask);
    for y in 0..11 {
        assert_eq!(filled.at(3, y), [3.0, 0.0, 1.0]);
        // The square of two pixels has one that is known.
        assert_eq!(filled.at(5, y), [4.0, 0.0, 1.0]);
        assert_eq!(filled.at(6, y), [4.0, 0.0, 1.0]);
        // The mean of 1.5 and 4, the squares of eight pixels being all there is.
        assert_eq!(filled.at(15, y), [2.75, 0.0, 1.0]);
    }
    let none = feather(&colors, &Raster::filled(16, 11, false));
    assert_eq!(none, Raster::filled(16, 11, [0.0; 3]));
}
