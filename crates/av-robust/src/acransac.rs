//! A-contrario RANSAC: chooses the inlier threshold along with the model, by minimising the
//! number of false alarms (NFA).

use crate::ContrarioKernel;
use av_numeric::random::{Mt19937, sample};

/// What [`acransac`] found.
pub struct Estimate<M> {
    /// The points that fit the model, by increasing error. Empty if no model is meaningful.
    pub inliers: Vec<usize>,
    pub model: Option<M>,
    /// The threshold, in pixels.
    pub threshold: f64,
}

/// The base 10 logarithms of the binomial coefficients C(n, k), in single precision.
fn log_combination(k: usize, n: usize, log10: &[f32]) -> f32 {
    if k >= n || k == 0 {
        return 0.0;
    }
    let k = k.min(n - k);
    let mut sum = 0.0f32;
    for i in 1..=k {
        sum += log10[n - i + 1] - log10[i];
    }
    sum
}

struct Tables {
    /// C(n, k) for each k.
    of_n: Vec<f32>,
    /// C(k, sample) for each k.
    of_k: Vec<f32>,
}

impl Tables {
    fn new(sample_size: usize, n: usize) -> Self {
        let log10: Vec<f32> = (0..=n).map(|k| (k as f32).log10()).collect();
        Self {
            of_n: (0..=n).map(|k| log_combination(k, n, &log10)).collect(),
            of_k: (0..=n)
                .map(|m| log_combination(sample_size, m, &log10))
                .collect(),
        }
    }
}

struct Scorer<'a, F: Fn(f64) -> f64> {
    /// From an error to a distance.
    distance: F,
    sample_size: usize,
    log_alpha0: f64,
    dimension: f64,
    log_e0: f64,
    max_threshold: f64,
    tables: &'a Tables,
}

impl<F: Fn(f64) -> f64> Scorer<'_, F> {
    fn log_alpha(&self, error: f64) -> f64 {
        let residual = (self.distance)(error) + f64::from(f32::EPSILON);
        self.log_alpha0 + self.dimension * residual.log10()
    }

    fn nfa(&self, log_alpha: f64, k: usize) -> f64 {
        self.log_e0
            + log_alpha * (k - self.sample_size) as f64
            + f64::from(self.tables.of_n[k])
            + f64::from(self.tables.of_k[k])
    }

    /// The smallest NFA over the sorted errors, and the number of inliers it is reached with.
    fn best(&self, sorted: &[(f64, usize)]) -> (f64, usize) {
        let mut best = (f64::INFINITY, self.sample_size);
        for k in self.sample_size + 1..=sorted.len() {
            let error = sorted[k - 1].0;
            if error > self.max_threshold {
                break;
            }
            let nfa = self.nfa(self.log_alpha(error), k);
            if nfa < best.0 {
                best = (nfa, k);
            }
        }
        best
    }

    /// A value that [`Scorer::best`] cannot go below, found without sorting: the errors are
    /// counted into bins of about 6% and each rank takes the smallest error of its bin.
    fn lower_bound(&self, errors: &[f64], bins: &mut Vec<(usize, f64)>) -> f64 {
        // The binary exponent and the top 4 bits of the mantissa: monotone in the value.
        let key = |e: f64| (e.to_bits() >> 48) as i64;
        let mut range: Option<(i64, i64)> = None;
        for &e in errors {
            if e.is_nan() || e < 0.0 {
                return f64::NEG_INFINITY;
            }
            if e > 0.0 && e < f64::INFINITY {
                let k = key(e);
                range = Some(range.map_or((k, k), |(low, high)| (low.min(k), high.max(k))));
            }
        }
        let n = errors.len();
        if n == 0 {
            return f64::INFINITY;
        }
        let (min_key, max_key) = range.unwrap_or((0, 0));
        let first = min_key - 1;
        let span = (max_key + 1 - first) as usize;
        let mut shift = 0;
        while (span >> shift) + 1 > n.max(64) {
            shift += 1;
        }
        bins.clear();
        bins.resize((span >> shift) + 1, (0, f64::INFINITY));
        for &e in errors {
            let k = if e == 0.0 {
                first
            } else if e == f64::INFINITY {
                max_key + 1
            } else {
                key(e)
            };
            let bin = &mut bins[((k - first) as usize) >> shift];
            bin.0 += 1;
            bin.1 = bin.1.min(e);
        }
        let mut bound = f64::INFINITY;
        let mut rank = 0;
        for &(count, smallest) in bins.iter() {
            if count == 0 {
                continue;
            }
            let begin = rank + 1;
            rank += count;
            if smallest > self.max_threshold {
                break;
            }
            let log_alpha = self.log_alpha(smallest);
            for k in begin.max(self.sample_size + 1)..=rank {
                bound = bound.min(self.nfa(log_alpha, k));
            }
        }
        bound
    }
}

/// Finds the model with the fewest false alarms. `precision` bounds the threshold, in the
/// kernel's units of distance; infinite leaves it to the estimation.
pub fn acransac<K: ContrarioKernel>(
    kernel: &K,
    generator: &mut Mt19937,
    iterations: usize,
    precision: f64,
) -> Estimate<K::Model> {
    let sample_size = kernel.min_samples();
    let n = kernel.len();
    let mut found = Estimate {
        inliers: Vec::new(),
        model: None,
        threshold: 0.0,
    };
    if n <= sample_size {
        return found;
    }

    let max_threshold = if precision == f64::INFINITY {
        f64::INFINITY
    } else {
        kernel.largest_error(precision)
    };
    let tables = Tables::new(sample_size, n);
    let scorer = Scorer {
        distance: |error| kernel.distance(error),
        sample_size,
        log_alpha0: kernel.log_alpha0(),
        dimension: kernel.error_dimension(),
        log_e0: ((kernel.max_models() * (n - sample_size)) as f64).log10(),
        max_threshold,
        tables: &tables,
    };

    let mut errors = Vec::with_capacity(n);
    let mut sorted: Vec<(f64, usize)> = Vec::with_capacity(n);
    let mut bins = Vec::new();
    let mut indices: Vec<usize> = (0..n).collect();
    let mut drawn = Vec::new();
    let mut models = Vec::new();

    let mut min_nfa = f64::INFINITY;
    let mut error_max = f64::INFINITY;
    let mut reserve = iterations / 10;
    let mut iterations = iterations - reserve;
    let mut contrario = precision == f64::INFINITY;

    let mut iteration = 0;
    while iteration < iterations {
        if contrario {
            sample(generator, indices.len(), sample_size, &mut drawn);
            for value in &mut drawn {
                *value = indices[*value];
            }
        } else {
            sample(generator, n, sample_size, &mut drawn);
        }
        models.clear();
        kernel.fit(&drawn, &mut models);

        let mut better = false;
        for model in &models {
            kernel.errors(model, &mut errors);
            if !contrario {
                let inliers = errors.iter().filter(|&&e| e <= max_threshold).count();
                if inliers as f64 > 2.5 * sample_size as f64 {
                    contrario = true;
                }
            }
            if !contrario {
                continue;
            }
            // Skip the sort when this model cannot beat the best one.
            if min_nfa != f64::INFINITY && scorer.lower_bound(&errors, &mut bins) - 1e-6 >= min_nfa
            {
                continue;
            }
            sorted.clear();
            sorted.extend(errors.iter().copied().zip(0..));
            sorted.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let (nfa, count) = scorer.best(&sorted);
            if nfa < min_nfa {
                better = true;
                min_nfa = nfa;
                found.inliers.clear();
                found
                    .inliers
                    .extend(sorted[..count].iter().map(|&(_, i)| i));
                error_max = sorted[count - 1].0;
                found.model = Some(model.clone());
            }
        }

        if !contrario && iteration > reserve * 2 {
            break;
        }
        // On a meaningful model, or at the end, keep on sampling among its inliers.
        if contrario && ((better && min_nfa < 0.0) || (iteration + 1 == iterations && reserve != 0))
        {
            if found.inliers.is_empty() {
                iterations += 1;
                reserve = reserve.saturating_sub(1);
            } else {
                indices.clone_from(&found.inliers);
                if reserve != 0 {
                    iterations = iteration + 1 + reserve;
                    reserve = 0;
                }
            }
        }
        iteration += 1;
    }

    if min_nfa >= 0.0 {
        found.inliers.clear();
    }
    if found.inliers.is_empty() {
        found.threshold = error_max;
    } else {
        if let Some(model) = &mut found.model {
            kernel.unnormalize(model);
        }
        found.threshold = kernel.unnormalize_error(error_max);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_bound_never_exceeds_the_best() {
        let mut random = Mt19937::new(2);
        let mut bins = Vec::new();
        for trial in 0..2000 {
            let n = 8 + random.uniform(500) as usize;
            let errors: Vec<f64> = (0..n)
                .map(|_| match random.uniform(20) {
                    0 => 0.0,
                    1 => f64::INFINITY,
                    2 => 1.0,
                    _ => {
                        let magnitude = random.uniform(30) as i32 - 20;
                        f64::from(random.uniform(1000)) * 2f64.powi(magnitude)
                    }
                })
                .collect();
            let tables = Tables::new(7, n);
            // Errors are squared distances in half of the trials, distances in the other.
            let squared = trial % 5 < 3;
            let scorer = Scorer {
                distance: |e: f64| if squared { e.sqrt() } else { e },
                sample_size: 7,
                log_alpha0: -6.0,
                dimension: if trial % 2 == 0 { 1.0 } else { 2.0 },
                log_e0: ((3 * (n - 7)) as f64).log10(),
                max_threshold: if trial % 3 == 0 { 100.0 } else { f64::INFINITY },
                tables: &tables,
            };
            let mut sorted: Vec<(f64, usize)> = errors.iter().copied().zip(0..).collect();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            let best = scorer.best(&sorted).0;
            let bound = scorer.lower_bound(&errors, &mut bins);
            assert!(bound - 1e-6 <= best, "trial {trial}: {bound} > {best}");
        }
    }
}
