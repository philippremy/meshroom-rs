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
