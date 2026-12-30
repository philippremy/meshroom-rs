use super::*;

/// Waves, moved.
fn waves(width: usize, height: usize, (dx, dy): (f32, f32)) -> Plane {
    let mut plane = Plane::zeros(width, height);
    for (k, value) in plane.values.iter_mut().enumerate() {
        let (x, y) = ((k % width) as f32 - dx, (k / width) as f32 - dy);
        *value = 128.0
            + 40.0 * (x * 0.21 + y * 0.05).sin()
            + 40.0 * (y * 0.17 - x * 0.03).cos()
            + 20.0 * (0.4 * x + 0.31 * y).sin();
    }
    plane
}

#[test]
fn a_shift_is_found() {
    for (width, height) in [(120, 90), (121, 91)] {
        let from = waves(width, height, (0.0, 0.0));
        let to = waves(width, height, (2.5, -1.25));
        let [u, v] = dense_flow(&from, &to);
        for y in 10..height - 10 {
            for x in 10..width - 10 {
                let found = (u.row(y)[x], v.row(y)[x]);
                assert!(
                    (found.0 - 2.5).abs() < 0.15 && (found.1 + 1.25).abs() < 0.15,
                    "{x}, {y}: {found:?}"
                );
            }
        }
    }
}

#[test]
fn a_plane_goes_through_the_board_unchanged() {
    for (width, height) in [(6, 4), (7, 5)] {
        let plane = waves(width, height, (0.0, 0.0));
        let size = Size { width, height };
        let board = Board::split(&plane);
        assert_eq!(board.join(size), plane);
        let counts: usize = (0..height)
            .flat_map(|y| [size.row(0, y).0, size.row(1, y).0])
            .sum();
        assert_eq!(counts, width * height);
    }
}
