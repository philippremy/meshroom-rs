//! "Modeling the Space of Camera Response Functions", Grossberg and Nayar 2004: the response is
//! the mean of many cameras' and a combination of the directions they differ in most.

use nalgebra::{DMatrix, DVector};

use crate::curve::{EMOR_SIZE, interpolate, inverse_emor};
use crate::sampling::Sample;
use crate::{Curve, Error};

/// How many directions are used.
const DIRECTIONS: usize = 5;

/// The response as a table of `quantization` entries.
pub fn grossberg(groups: &[Vec<Sample>], quantization: usize) -> Result<Curve, Error> {
    if quantization != EMOR_SIZE {
        return Err(Error::Quantization);
    }
    if groups.iter().all(Vec::is_empty) {
        return Err(Error::NoSamples);
    }
    let curves = inverse_emor();
    // The response rises: so do its differences, by the directions' weights.
    let steps = |curve: &[f32]| -> Vec<f64> {
        curve
            .windows(2)
            .map(|pair| f64::from(pair[1] - pair[0]) * (EMOR_SIZE - 1) as f64)
            .collect()
    };
    let mean_steps = DVector::from_vec(steps(&curves[0]));
    let direction_steps: Vec<Vec<f64>> = curves[1..].iter().map(|c| steps(c)).collect();
    let direction_steps = DMatrix::from_fn(DIRECTIONS, EMOR_SIZE - 1, |d, i| direction_steps[d][i]);

    let mut channels: [Vec<f32>; 3] = Default::default();
    for (channel, values) in channels.iter_mut().enumerate() {
        // Two images of a sample show the same light: g(a) - k g(b) = 0.
        let mut square = DMatrix::<f64>::zeros(DIRECTIONS, DIRECTIONS);
        let mut linear = DVector::<f64>::zeros(DIRECTIONS);
        for sample in groups.iter().flatten() {
            for pair in sample.descriptions.windows(2) {
                let ratio = f64::from(pair[0].exposure / pair[1].exposure);
                let [a, b] = [0, 1].map(|i: usize| pair[i].color[channel]);
                let row: [f64; DIRECTIONS + 1] = std::array::from_fn(|d| {
                    let at = |x| f64::from(interpolate(&curves[d], x));
                    at(a) - ratio * at(b)
                });
                for i in 0..DIRECTIONS {
                    for j in 0..DIRECTIONS {
                        square[(i, j)] += row[i + 1] * row[j + 1];
                    }
                    linear[i] += row[i + 1] * row[0];
                }
            }
        }
        let weights = quadratic_program(&square, &linear, &direction_steps, &mean_steps)
            .ok_or(Error::Calibration("the samples do not determine it"))?;
        *values = (0..EMOR_SIZE)
            .map(|i| {
                let change: f64 = (0..DIRECTIONS)
                    .map(|d| weights[d] * f64::from(curves[d + 1][i]))
                    .sum();
                (f64::from(curves[0][i]) + change) as f32
            })
            .collect();
    }
    Ok(Curve { channels })
}

/// The `x` with the least `x' square x / 2 + linear' x` of those for which `columns' x + offset`
/// is nowhere negative, by the dual method of Goldfarb and Idnani: from the minimum without
/// conditions, one broken condition after the other is met. `None` if `square` is not positive
/// definite or no `x` meets them all.
fn quadratic_program(
    square: &DMatrix<f64>,
    linear: &DVector<f64>,
    columns: &DMatrix<f64>,
    offset: &DVector<f64>,
) -> Option<DVector<f64>> {
    let factor = square.clone().cholesky()?;
    let mut x = -factor.solve(linear);
    // The conditions met exactly, with their multipliers.
    let mut active: Vec<(usize, f64)> = Vec::new();
    let tolerance = 1e-12 * offset.amax().max(1.0);
    for _ in 0..1000 {
        let slack = columns.tr_mul(&x) + offset;
        let (broken, least) = slack.argmin();
        if least >= -tolerance || active.iter().any(|&(i, _)| i == broken) {
            return Some(x);
        }
        let normal = columns.column(broken).into_owned();
        let mut multiplier = 0.0;
        loop {
            // The step that changes this condition and none of the active ones.
            let towards = factor.solve(&normal);
            let (direction, relief) = if active.is_empty() {
                (towards, DVector::zeros(0))
            } else {
                let normals =
                    DMatrix::from_fn(x.len(), active.len(), |i, j| columns[(i, active[j].0)]);
                let inverse = factor.solve(&normals);
                let relief = normals
                    .tr_mul(&inverse)
                    .lu()
                    .solve(&normals.tr_mul(&towards))?;
                (towards - inverse * &relief, relief)
            };
            // How far until a multiplier would turn negative, and until the condition is met.
            let blocking = (0..active.len())
                .filter(|&j| relief[j] > 0.0)
                .map(|j| (active[j].1 / relief[j], j))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            let gain = direction.dot(&normal);
            let full = if gain
                > 1e-14 * normal.norm_squared().max(f64::MIN_POSITIVE) * factor_scale(square)
            {
                -(normal.dot(&x) + offset[broken]) / gain
            } else {
                f64::INFINITY
            };
            let step = blocking.map_or(full, |(length, _)| length.min(full));
            if step.is_infinite() {
                return None;
            }
            if full.is_finite() {
                x += &direction * step;
            }
            for (j, (_, value)) in active.iter_mut().enumerate() {
                *value -= step * relief[j];
            }
            multiplier += step;
            if step == full {
                active.push((broken, multiplier));
                break;
            }
            active.remove(blocking.expect("it was the shorter step").1);
        }
    }
    None
}

/// The size of the entries of the inverse of `square`.
fn factor_scale(square: &DMatrix<f64>) -> f64 {
    1.0 / square.amax()
}

#[cfg(test)]
#[path = "../../tests/unit/calibration/grossberg.rs"]
mod tests;
