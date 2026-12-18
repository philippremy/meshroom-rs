//! Filters and orderings applied to matches besides the geometry.

use std::collections::BTreeMap;

use av_core::IndexT;

use crate::matches::{IndMatch, PairwiseMatches};
use crate::regions::AllRegions;

/// Drops matches whose two points are closer than `min_motion` pixels, times 2 to the power
/// of the larger feature scale.
pub fn drop_still_matches(matches: &mut PairwiseMatches, regions: &AllRegions, min_motion: f64) {
    for (pair, per_desc) in matches {
        for (kind, matches) in per_desc {
            let first = &regions[kind][&pair.0].features;
            let second = &regions[kind][&pair.1].features;
            matches.retain(|m| {
                let (a, b) = (first[m.i as usize], second[m.j as usize]);
                let coefficient = 2f64.powf(f64::from(a.scale.max(b.scale)));
                let motion = f64::from((a.x - b.x).hypot(a.y - b.y));
                motion >= min_motion * coefficient
            });
        }
    }
}

/// Cells along each axis of an image.
const GRID: usize = 3;

struct Image<'a> {
    features: &'a [av_features::PointFeature],
    /// The width and height of a cell.
    cell: (f32, f32),
}

impl Image<'_> {
    fn cell(&self, feature: u32) -> usize {
        let f = self.features[feature as usize];
        // Features may lie outside the image.
        let along = |p: f32, size: f32| (p / size).floor().clamp(0.0, (GRID - 1) as f32) as usize;
        along(f.x, self.cell.0) + GRID * along(f.y, self.cell.1)
    }
}

/// Orders matches for the best ones to come first: by feature size, then, with `grid`,
/// taking turns between the cells of both images so that they spread over them. Keeps at
/// most `most` of each pair and type, unless it is 0.
///
/// `sizes` holds the width and height of each view's image.
pub fn order(
    matches: &mut PairwiseMatches,
    regions: &AllRegions,
    sizes: &BTreeMap<IndexT, (u64, u64)>,
    grid: bool,
    most: usize,
) {
    for (pair, per_desc) in matches {
        for (kind, matches) in per_desc {
            let image = |view: IndexT| {
                let (width, height) = sizes[&view];
                let cell = |size: u64| size.div_ceil(GRID as u64) as f32;
                Image {
                    features: &regions[kind][&view].features,
                    cell: (cell(width), cell(height)),
                }
            };
            let (first, second) = (image(pair.0), image(pair.1));
            let scale = |m: &IndMatch| {
                first.features[m.i as usize].scale + second.features[m.j as usize].scale
            };
            matches.sort_by(|a, b| scale(b).total_cmp(&scale(a)));
            if grid {
                *matches = spread(matches, &first, &second);
            }
            if most > 0 {
                matches.truncate(most);
            }
        }
    }
}

/// Puts each match into its cell of one of the two images, whichever has fewer, then takes
/// one match from each cell in turn.
fn spread(matches: &[IndMatch], first: &Image<'_>, second: &Image<'_>) -> Vec<IndMatch> {
    let mut cells = vec![Vec::new(); 2 * GRID * GRID];
    for &m in matches {
        let left = first.cell(m.i);
        let right = GRID * GRID + second.cell(m.j);
        let chosen = if cells[left].len() <= cells[right].len() {
            left
        } else {
            right
        };
        cells[chosen].push(m);
    }
    let longest = cells.iter().map(Vec::len).max().unwrap_or(0);
    (0..longest)
        .flat_map(|turn| cells.iter().filter_map(move |c| c.get(turn).copied()))
        .collect()
}
