use super::*;

#[test]
fn pixels_turn_clockwise() {
    // 0 1 2
    // 3 4 5
    let image = RgbaImage {
        width: 3,
        height: 2,
        pixels: (0..6).map(|v| [v as f32; 4]).collect(),
    };
    let turn = |quarters| {
        let (width, height, values) = turned(&image, quarters);
        let firsts: Vec<f32> = values.into_iter().step_by(3).collect();
        (width, height, firsts)
    };
    assert_eq!(turn(1), (2, 3, vec![3.0, 0.0, 4.0, 1.0, 5.0, 2.0]));
    assert_eq!(turn(2), (3, 2, vec![5.0, 4.0, 3.0, 2.0, 1.0, 0.0]));
    assert_eq!(turn(3), (2, 3, vec![2.0, 5.0, 1.0, 4.0, 0.0, 3.0]));
}
