//! Choosing which features to keep. Indices go in and come out best first.

use std::cmp::Ordering;

use rayon::prelude::*;

/// Sorts descending by `key`. Ties keep their order.
pub(super) fn sort_by_key<K: PartialOrd>(order: &mut [usize], key: impl Fn(usize) -> K) {
    order.sort_by(|&a, &b| key(b).partial_cmp(&key(a)).unwrap_or(Ordering::Equal));
}

/// Keeps `max` features, taking them from all over the image: first those that are among
/// the best of their cell, then the best of the others.
pub(super) fn spread_over_grid(
    order: &[usize],
    position: impl Fn(usize) -> (f32, f32),
    (width, height): (usize, usize),
    grid: usize,
    max: usize,
) -> Vec<usize> {
    let cell_width = width as f64 / grid as f64;
    let cell_height = height as f64 / grid as f64;
    let mut counts = vec![0usize; grid * grid];
    let per_cell = max / counts.len();
    let (mut kept, mut others) = (Vec::new(), Vec::new());
    for &i in order {
        let (x, y) = position(i);
        let cell_x = ((f64::from(x) / cell_width) as usize).min(grid - 1);
        let cell_y = ((f64::from(y) / cell_height) as usize).min(grid - 1);
        let count = &mut counts[cell_x * grid + cell_y];
        *count += 1;
        // A cell so keeps one fewer than its share, as upstream does.
        if *count < per_cell {
            kept.push(i);
        } else {
            others.push(i);
        }
    }
    let missing = max.saturating_sub(kept.len()).min(others.len());
    kept.extend_from_slice(&others[..missing]);
    kept
}

/// For each of `count` features, the squared distance to the closest one with a larger peak.
pub(super) fn distances_to_stronger(
    count: usize,
    position: impl Fn(usize) -> (f32, f32) + Sync,
    peak: impl Fn(usize) -> f32 + Sync,
) -> Vec<f32> {
    (0..count)
        .into_par_iter()
        .map(|i| {
            let (x, y) = position(i);
            let own = peak(i);
            (0..count)
                .filter(|&j| peak(j) > own)
                .map(|j| {
                    let (other_x, other_y) = position(j);
                    let (dx, dy) = (other_x - x, other_y - y);
                    dx.mul_add(dx, dy * dy)
                })
                .fold(f32::MAX, f32::min)
        })
        .collect()
}
