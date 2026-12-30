use super::*;

#[test]
fn matrices_are_transposed() {
    // 2 rows of 3.
    let matrix = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let turned = [1.0, 4.0, 2.0, 5.0, 3.0, 6.0];
    assert_eq!(transpose(&matrix, 3), turned);
    assert_eq!(transpose(&turned, 2), matrix);
}

/// Some of the numbers in PyTorch's export of the model, which has half precision.
#[test]
fn tables_are_the_references() {
    let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-3, "{a} is not {b}");
    let sides = [(576, 1.0_f32), (5184, 1.0 / 3.0)];
    for (patches, scale) in sides {
        let [cos, sin] = ["cos", "sin"].map(|t| table(t, patches * 64).unwrap());
        assert_eq!((cos[0], sin[0]), (1.0, 0.0));
        // The second patch is a column further, in the same row.
        near(cos[64], scale.cos());
        near(sin[65], scale.sin());
        assert_eq!(sin[64 + 32], 0.0);
    }
    near(table("position", 256 * 5184).unwrap()[0], 0.08716);
}
