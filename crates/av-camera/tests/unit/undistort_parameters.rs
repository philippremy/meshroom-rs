use super::*;
use crate::distort::tests::{UNDISTORTIONS, undistortion};

#[test]
fn the_derivatives_are_those_of_the_model() {
    for kind in UNDISTORTIONS {
        let model = undistortion(kind);
        for p in [[100.0, 200.0], [2100.0, 1400.0], [3900.0, 2800.0]].map(Vector2::from) {
            let there = model.undistort_with_derivatives(p).unwrap();
            let slope = |step: f64, change: &dyn Fn(&mut Undistortion, f64)| {
                let at = |step| {
                    let mut moved = model.clone();
                    change(&mut moved, step);
                    moved.undistort(p)
                };
                (at(step) - at(-step)) / (2.0 * step)
            };
            assert_eq!(there.by_parameters.ncols(), model.params.len());
            for (i, column) in there.by_parameters.column_iter().enumerate() {
                let expected = slope(1e-6, &|m, step| m.params[i] += step);
                let error = (column - expected).norm();
                assert!(
                    error < 1e-4 * (1.0 + expected.norm()),
                    "{kind:?} {i} at {p}"
                );
            }
            for (i, column) in there.by_offset.column_iter().enumerate() {
                let expected = slope(1e-3, &|m, step| m.offset[i] += step);
                assert!(
                    (column - expected).norm() < 1e-6,
                    "{kind:?} offset {i} at {p}"
                );
            }
        }
    }
}
