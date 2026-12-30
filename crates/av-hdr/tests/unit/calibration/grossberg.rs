use super::*;

/// Whether `x` is the solution, by the conditions of Karush, Kuhn and Tucker: the gradient is
/// a combination of the normals of conditions met exactly, with no negative weight.
fn is_optimal(
    square: &DMatrix<f64>,
    linear: &DVector<f64>,
    columns: &DMatrix<f64>,
    offset: &DVector<f64>,
    x: &DVector<f64>,
) -> bool {
    let slack = columns.tr_mul(x) + offset;
    let tight: Vec<usize> = (0..slack.len()).filter(|&i| slack[i] < 1e-8).collect();
    let gradient = square * x + linear;
    if tight.is_empty() {
        return gradient.norm() < 1e-8;
    }
    let normals = DMatrix::from_fn(x.len(), tight.len(), |i, j| columns[(i, tight[j])]);
    let weights = normals
        .clone()
        .svd(true, true)
        .solve(&gradient, 1e-12)
        .unwrap();
    slack.min() > -1e-8
        && (&normals * &weights - gradient).norm() < 1e-7
        && weights.iter().all(|&w| w > -1e-7)
}

#[test]
fn quadratic_programs() {
    let mut generator = av_numeric::random::Mt19937::new(3);
    let mut random = || f64::from(generator.next_u32()) / f64::from(u32::MAX) * 2.0 - 1.0;
    let mut bound = 0;
    for _ in 0..300 {
        let root = DMatrix::from_fn(5, 5, |_, _| random());
        let square = root.tr_mul(&root) + DMatrix::identity(5, 5) * 0.1;
        let linear = DVector::from_fn(5, |_, _| random() * 5.0);
        let columns = DMatrix::from_fn(5, 40, |_, _| random());
        // Zero meets them all.
        let offset = DVector::from_fn(40, |_, _| random().abs());
        let x = quadratic_program(&square, &linear, &columns, &offset).unwrap();
        assert!(is_optimal(&square, &linear, &columns, &offset, &x));
        bound += usize::from((columns.tr_mul(&x) + &offset).min() < 1e-9);
    }
    assert!(bound > 200, "{bound}");
}

#[test]
fn conditions_that_exclude_each_other() {
    let square = DMatrix::identity(1, 1);
    let columns = DMatrix::from_row_slice(1, 2, &[1.0, -1.0]);
    let offset = DVector::from_row_slice(&[-1.0, -1.0]);
    let linear = DVector::zeros(1);
    assert!(quadratic_program(&square, &linear, &columns, &offset).is_none());
}
