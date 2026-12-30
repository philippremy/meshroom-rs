//! How well points cover an image.

use std::collections::HashSet;

use nalgebra::Vector2;

/// Counts the cells that hold a point, on grids of `levels + 1` cell sizes, each a power of
/// two pixels, the largest one covering an image whose longer side is `max_size`. Finer
/// grids weigh less per cell, so that points spread out score higher than many in one spot.
pub fn coverage_score(points: &[Vector2<f64>], max_size: u64, levels: u32) -> f64 {
    let top = max_size.max(1).next_power_of_two().ilog2();
    let bottom = top.saturating_sub(levels).max(1);
    let mut cells = HashSet::new();
    let mut score = 0.0;
    for (step, level) in (bottom..=top).enumerate() {
        cells.clear();
        cells.extend(
            points
                .iter()
                .map(|p| ((p.x as u32) >> level, (p.y as u32) >> level)),
        );
        // A grid that is all one cell says nothing.
        if cells.len() > 1 {
            let weight = 2f64.powi(levels as i32 - step as i32 - 1);
            score += weight * cells.len() as f64;
        }
    }
    score
}

#[cfg(test)]
#[path = "../tests/unit/score.rs"]
mod tests;
