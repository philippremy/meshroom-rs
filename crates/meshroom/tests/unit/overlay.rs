use super::*;

#[test]
fn turned_as_exif_says() {
    // A 4 x 2 file shown turned to 2 x 4.
    let place = |orientation| Placement {
        orientation,
        shown: if orientation >= 5 {
            vec2(2.0, 4.0)
        } else {
            vec2(4.0, 2.0)
        },
        origin: Pos2::ZERO,
        zoom: 1.0,
    };
    let corner = vec2(1.0, 0.0);
    assert_eq!(place(1).oriented(corner), vec2(1.0, 0.0));
    assert_eq!(place(3).oriented(corner), vec2(3.0, 2.0));
    // Turned clockwise: the top row becomes the right column.
    assert_eq!(place(6).oriented(corner), vec2(2.0, 1.0));
    assert_eq!(place(8).oriented(corner), vec2(0.0, 3.0));
}
