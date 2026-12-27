//! "Recovering High Dynamic Range Radiance Maps from Photographs", Debevec and Malik 1997.

use faer::Mat;
use faer::linalg::solvers::Solve;
use rayon::prelude::*;

use crate::sampling::Sample;
use crate::{Curve, Error};

/// The response as a table with an entry for each quantized value, up to a factor. The larger
/// `smoothness`, the smoother it is.
pub fn debevec(groups: &[Vec<Sample>], weight: &Curve, smoothness: f32) -> Result<Curve, Error> {
    let count: usize = groups.iter().map(Vec::len).sum();
    tracing::info!("Debevec calibration with {count} samples.");
    if count == 0 {
        return Err(Error::NoSamples);
    }
    let channels: Vec<Vec<f32>> = (0..3)
        .into_par_iter()
        .map(|channel| solve(groups, weight, smoothness, channel))
        .collect();
    if channels.iter().flatten().any(|v| !v.is_finite()) {
        return Err(Error::Calibration("the equations have no solution"));
    }
    let channels = channels.try_into().expect("there are three channels");
    Ok(Curve { channels })
}

/// Least squares for the logarithms of the response's entries and of each sample's light. The
/// normal equations' part for the samples is diagonal, so these are taken out one by one;
/// upstream builds the whole matrices, which take gigabytes.
fn solve(groups: &[Vec<Sample>], weight: &Curve, smoothness: f32, channel: usize) -> Vec<f32> {
    let size = weight.size();
    let mut matrix = Mat::<f64>::zeros(size, size);
    let mut right = Mat::<f64>::zeros(size, 1);
    let mut entries: Vec<(usize, f64)> = Vec::new();
    for sample in groups.iter().flatten() {
        entries.clear();
        let (mut diagonal, mut light) = (0.0, 0.0);
        for description in &sample.descriptions {
            let time = f64::from(description.exposure.ln());
            // Other than `clamp`, this makes 0 of what is not a number.
            #[allow(clippy::manual_clamp)]
            let value = description.color[channel].max(0.0).min(1.0);
            let index = (value * (size - 1) as f32).round() as usize;
            let w = weight.at(value, channel).max(1e-6);
            let w = f64::from(w * w);
            matrix[(index, index)] += w;
            right[(index, 0)] += w * time;
            diagonal += w;
            light -= w * time;
            entries.push((index, w));
        }
        for &(i, a) in &entries {
            for &(j, b) in &entries {
                matrix[(i, j)] -= a * b / diagonal;
            }
            right[(i, 0)] += a * light / diagonal;
        }
    }
    // A small second derivative.
    for k in 0..size - 2 {
        let w = weight.channels[channel][k + 1];
        let row = [smoothness * w, -2.0 * smoothness * w, smoothness * w].map(f64::from);
        for (i, a) in row.iter().enumerate() {
            for (j, b) in row.iter().enumerate() {
                matrix[(k + i, k + j)] += a * b;
            }
        }
    }
    // The factor: 1 in the middle, whose logarithm is 0.
    matrix[(size / 2, size / 2)] += 1.0;
    let solution = matrix.partial_piv_lu().solve(&right);
    (0..size).map(|i| (solution[(i, 0)] as f32).exp()).collect()
}
