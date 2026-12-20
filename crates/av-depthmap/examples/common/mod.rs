//! What the comparisons with upstream's dumps share.

use std::path::Path;

use anyhow::{Context, Result};
use av_depthmap::{Camera, DepthMap, Float3};

pub fn floats(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

pub fn camera(path: &Path) -> Result<Camera> {
    let v = floats(path)?;
    let column = |i: usize| Float3 {
        x: v[i],
        y: v[i + 1],
        z: v[i + 2],
    };
    Ok(Camera {
        projection_x: column(0),
        projection_y: column(3),
        projection_z: column(6),
        projection_w: column(9),
        inverse_x: column(12),
        inverse_y: column(15),
        inverse_z: column(18),
        centre: column(21),
        forward: column(24),
    })
}

/// How close two depth maps are, over the pixels either gives a depth.
pub fn compare_maps(name: &str, ours: &DepthMap, theirs: &DepthMap) {
    let channels = [
        ("depth", &ours.depth, &theirs.depth),
        ("thickness", &ours.thickness, &theirs.thickness),
        ("similarity", &ours.similarity, &theirs.similarity),
    ];
    let only_one = ours
        .depth
        .iter()
        .zip(&theirs.depth)
        .filter(|&(&a, &b)| (a > 0.0) != (b > 0.0))
        .count();
    for (channel, a, b) in channels {
        let pairs: Vec<(f32, f32)> = (0..a.len())
            .filter(|&i| ours.depth[i] > 0.0 && theirs.depth[i] > 0.0)
            .map(|i| (a[i], b[i]))
            .collect();
        // Similarities lie around zero, so their differences are not relative.
        let apart = |&(a, b): &(f32, f32)| {
            if channel == "similarity" {
                (a - b).abs()
            } else {
                ((a - b) / b).abs()
            }
        };
        let share = |limit: f32| {
            pairs.iter().filter(|p| apart(p) > limit).count() as f64 / pairs.len() as f64 * 100.0
        };
        println!(
            "{name}, {channel}: {} pixels; equal {:.2} %, over 1e-5 apart {:.3} %, over 0.1 % {:.3} %, over 1 % {:.3} % (at most {:.2e})",
            pairs.len(),
            100.0
                - pairs.iter().filter(|(a, b)| a != b).count() as f64 / pairs.len() as f64 * 100.0,
            share(1e-5),
            share(1e-3),
            share(1e-2),
            pairs.iter().map(apart).fold(0.0f32, f32::max),
        );
    }
    println!("{name}: a depth in only one of the two on {only_one} pixels");
}
