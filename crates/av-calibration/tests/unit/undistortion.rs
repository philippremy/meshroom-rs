use super::*;

const SIZE: (u32, u32) = (1920, 1080);

fn truth() -> Undistortion {
    let mut truth = Undistortion::new(UndistortionKind::RadialK3, SIZE.0, SIZE.1);
    truth.offset = Vector2::new(12.0, -7.0);
    truth.params = vec![0.08, -0.03, 0.01];
    truth
}

fn pairs() -> Vec<Pair> {
    let truth = truth();
    (0..20 * 12)
        .map(|k| {
            let distorted =
                Vector2::new(f64::from(k % 20) * 100.0 + 10.0, f64::from(k / 20) * 95.0);
            Pair {
                distorted,
                undistorted: truth.undistort(distorted),
                scale: 0.0,
            }
        })
        .collect()
}

#[test]
fn the_derivatives_are_those_of_the_residual() {
    let cost = Radial {
        pair: pairs()[33],
        weight: 0.7,
        model: truth(),
    };
    let at = [[3.0, -4.0, 0.0], [0.05, 0.02, -0.01]];
    let evaluate = |at: &[[f64; 3]; 2]| {
        let mut out = [0.0; 2];
        cost.evaluate(&[&at[0][..2], &at[1]], &mut out, None);
        out
    };
    let (mut by_offset, mut by_params) = ([0.0; 4], [0.0; 6]);
    cost.evaluate(
        &[&at[0][..2], &at[1]],
        &mut [0.0; 2],
        Some(&mut [&mut by_offset, &mut by_params]),
    );
    for (block, column) in [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2)] {
        let step = if block == 0 { 1e-3 } else { 1e-6 };
        let (mut low, mut high) = (at, at);
        low[block][column] -= step;
        high[block][column] += step;
        let (low, high) = (evaluate(&low), evaluate(&high));
        for row in 0..2 {
            let expected = (high[row] - low[row]) / (2.0 * step);
            let got = if block == 0 {
                by_offset[row * 2 + column]
            } else {
                by_params[row * 3 + column]
            };
            assert!((got - expected).abs() < 1e-4 * expected.abs().max(1.0));
        }
    }
}

#[test]
fn a_lens_is_found_from_its_pairs() {
    let (found, median) = estimate_radial(SIZE, &pairs()).unwrap();
    assert!(median < 1e-3, "{median}");
    let truth = truth();
    for pair in pairs() {
        let off = found.undistort(pair.distorted) - truth.undistort(pair.distorted);
        assert!(off.norm() < 0.02, "{off}");
    }
    assert!(estimate_radial(SIZE, &[]).is_err());
}
