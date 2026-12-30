use super::*;

#[test]
fn pictures_are_upright_and_in_rows() {
    // Red above, blue below; left half darker.
    let image = |_: &()| {
        let pixels = (0..40 * 20)
            .map(|k| {
                let (x, y) = (k % 40, k / 40);
                let light = if x < 20 { 100 } else { 200 };
                if y < 10 { [light, 0, 0] } else { [0, 0, light] }
            })
            .collect();
        Ok::<_, std::convert::Infallible>(RgbImage {
            width: 40,
            height: 20,
            pixels,
        })
    };
    let picture = |turn| Picture {
        image: (),
        width: 40,
        height: 20,
        turn,
    };
    let rows = [
        vec![picture(Turn::None), picture(Turn::Right)],
        vec![picture(Turn::Left)],
    ];
    let sheet = build(&rows, 40, image).unwrap().unwrap();
    assert_eq!((sheet.width, sheet.height), (90, 110));
    let at = |x: usize, y: usize| sheet.pixels[y * 90 + x];
    assert_eq!((at(12, 12), at(48, 28)), ([100, 0, 0], [0, 0, 200]));
    // Turned clockwise, what was at the left is above, and what was above at the right.
    assert_eq!((at(78, 12), at(62, 48)), ([100, 0, 0], [0, 0, 200]));
    // The other way, what was above is at the left and what was at the right above.
    assert_eq!((at(36, 62), at(52, 98)), ([200, 0, 0], [0, 0, 100]));
    assert_eq!(at(5, 5), [0, 0, 0]);
    assert!(build(&[], 40, image).unwrap().is_none());
}
