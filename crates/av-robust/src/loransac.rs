//! LO-RANSAC: RANSAC which refines each new best model on its inliers.

use crate::LeastSquaresKernel;
use av_numeric::random::{Mt19937, sample};

struct Scored<'a, K: LeastSquaresKernel> {
    kernel: &'a K,
    threshold: f64,
}

impl<K: LeastSquaresKernel> Scored<'_, K> {
    /// The sum of all errors, and the points with an error below the threshold.
    fn score(&self, model: &K::Model, threshold: f64, inliers: &mut Vec<usize>) -> f64 {
        inliers.clear();
        let mut cost = 0.0;
        for i in 0..self.kernel.len() {
            let error = self.kernel.error(i, model);
            cost += error;
            if error < threshold {
                inliers.push(i);
            }
        }
        cost
    }

    /// Iteratively reweighted least squares, with a threshold that shrinks to the wanted one.
    fn reweighted(&self, model: &mut K::Model, inliers: &mut Vec<usize>) -> f64 {
        const STEPS: usize = 4;
        let factor = 2f64.sqrt();
        let needed = self.kernel.min_samples_least_squares();
        let mut theta = self.threshold;
        let step = (factor * theta - theta) / (STEPS - 1) as f64;
        let failed = |inliers: &mut Vec<usize>| {
            inliers.clear();
            f64::INFINITY
        };

        self.score(model, theta, inliers);
        if inliers.len() < needed {
            return failed(inliers);
        }
        let mut models = Vec::new();
        self.kernel.fit_least_squares(inliers, None, &mut models);
        if models.is_empty() {
            return failed(inliers);
        }
        theta *= factor;
        for _ in 0..STEPS {
            self.score(&models[0], theta, inliers);
            if inliers.len() < needed {
                return failed(inliers);
            }
            let weights: Vec<f64> = inliers
                .iter()
                .map(|&i| 1.0 / self.kernel.error(i, &models[0]).max(0.001).powi(2))
                .collect();
            models.clear();
            self.kernel
                .fit_least_squares(inliers, Some(&weights), &mut models);
            if models.len() != 1 {
                return f64::INFINITY;
            }
            theta -= step;
        }
        *model = models.swap_remove(0);
        self.score(model, theta, inliers)
    }

    /// Improves a model by fitting samples of its inliers.
    fn optimize(
        &self,
        generator: &mut Mt19937,
        best: &mut K::Model,
        best_inliers: &mut Vec<usize>,
    ) -> f64 {
        const REPETITIONS: usize = 10;
        const SAMPLE: usize = 10;
        let needed = self.kernel.min_samples_least_squares();
        let mut best_score = self.score(best, self.threshold, best_inliers);
        let mut base = Vec::new();
        self.score(best, self.threshold * 2f64.sqrt(), &mut base);
        let mut models = Vec::new();
        self.kernel.fit_least_squares(&base, None, &mut models);
        let Some(first) = models.first() else {
            return best_score;
        };
        self.score(first, self.threshold, &mut base);
        let size = SAMPLE.min(base.len() / 2);
        if size <= needed {
            return best_score;
        }
        let mut drawn = Vec::new();
        for _ in 0..REPETITIONS {
            sample(generator, base.len(), size, &mut drawn);
            for value in &mut drawn {
                *value = base[*value];
            }
            models.clear();
            self.kernel.fit_least_squares(&drawn, None, &mut models);
            if models.is_empty() {
                continue;
            }
            let mut model = models.swap_remove(0);
            let mut inliers = Vec::new();
            let score = self.reweighted(&mut model, &mut inliers);
            if inliers.len() > best_inliers.len()
                || (inliers.len() == best_inliers.len() && score < best_score)
            {
                best_score = score;
                *best = model;
                *best_inliers = inliers;
            }
        }
        best_score
    }
}

/// The model with the most points within `threshold` (in the units of the kernel's errors),
/// and those points.
pub fn lo_ransac<K: LeastSquaresKernel>(
    kernel: &K,
    threshold: f64,
    generator: &mut Mt19937,
) -> (Option<K::Model>, Vec<usize>) {
    const OUTLIER_PROBABILITY: f64 = 1e-2;
    const MOST_ITERATIONS: usize = 4096;
    let min_samples = kernel.min_samples();
    let n = kernel.len();
    let mut best_model = None;
    let mut best_inliers = Vec::new();
    if n < min_samples {
        return (best_model, best_inliers);
    }
    let scored = Scored { kernel, threshold };
    let mut iterations = 100;
    let mut iteration = 0;
    let mut drawn = Vec::new();
    let mut models = Vec::new();
    let mut inliers = Vec::new();
    while iteration < iterations {
        sample(generator, n, min_samples, &mut drawn);
        models.clear();
        kernel.fit(&drawn, &mut models);
        for model in &models {
            scored.score(model, threshold, &mut inliers);
            if best_inliers.len() > inliers.len() {
                continue;
            }
            let mut model = model.clone();
            if inliers.len() > kernel.min_samples_least_squares() {
                scored.optimize(generator, &mut model, &mut inliers);
            }
            best_model = Some(model);
            std::mem::swap(&mut best_inliers, &mut inliers);
            let ratio = best_inliers.len() as f64 / n as f64;
            if ratio > 0.0 {
                let needed = OUTLIER_PROBABILITY.ln() / (1.0 - ratio.powi(min_samples as i32)).ln();
                // Negative infinity, when every point fits, becomes 0.
                iterations = (needed as usize).min(MOST_ITERATIONS);
            }
        }
        iteration += 1;
    }
    if !best_inliers.is_empty()
        && let Some(model) = &mut best_model
    {
        kernel.unnormalize(model);
    }
    (best_model, best_inliers)
}
