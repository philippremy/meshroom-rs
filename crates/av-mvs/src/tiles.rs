//! Images computed tile by tile: upstream's `TileParams`, and the merging of maps in `mapIO`.
//!
//! Tiles overlap, and where they do their maps fade from one into the other.

/// The buffer that upstream computes a tile in, and how far tiles overlap, in pixels of the
/// processed image. Map headers carry it.
#[derive(Debug, Clone, Copy)]
pub struct TileParams {
    pub width: u32,
    pub height: u32,
    pub padding: u32,
}

impl Default for TileParams {
    fn default() -> Self {
        Self {
            width: 1024,
            height: 1024,
            padding: 64,
        }
    }
}

/// A rectangle of the processed image, from `left` and `top` up to `right` and `bottom`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

impl Region {
    pub fn whole(width: u32, height: u32) -> Self {
        Self {
            left: 0,
            top: 0,
            right: width,
            bottom: height,
        }
    }

    pub fn width(&self) -> u32 {
        self.right.saturating_sub(self.left)
    }

    pub fn height(&self) -> u32 {
        self.bottom.saturating_sub(self.top)
    }

    pub fn is_empty(&self) -> bool {
        self.width() == 0 || self.height() == 0
    }

    /// The pixels of an image `factor` times smaller that this region touches.
    pub fn downscaled(&self, factor: u32) -> Self {
        Self {
            left: self.left / factor,
            top: self.top / factor,
            right: self.right.div_ceil(factor),
            bottom: self.bottom.div_ceil(factor),
        }
    }

    /// Whether a position in the full image, `factor` times larger than the processed one, lies
    /// in the region. Upstream drops the position's fraction first.
    pub fn contains(&self, x: f64, y: f64, factor: u32) -> bool {
        let inside = |v: f64, from: u32, to: u32| {
            let v = v as u32;
            v >= from * factor && v < to * factor
        };
        inside(x, self.left, self.right) && inside(y, self.top, self.bottom)
    }
}

/// Whether an image of this size fits into one tile. Upstream compares both sides with the
/// buffer's height.
pub fn one_tile(tiles: &TileParams, width: u32, height: u32) -> bool {
    width <= tiles.width && height <= tiles.height
}

/// The tiles of an image, column by column, clipped to it. Every image of a scene gets those of
/// the `largest`, as far as it reaches them, each starting at a multiple of `multiple` and
/// overlapping the next by the padding, which must be less than half of the buffer. A tile that
/// would lie within the one before it is left out.
pub fn tile_regions(
    tiles: &TileParams,
    largest: (u32, u32),
    image: (u32, u32),
    multiple: u32,
) -> Vec<Region> {
    if one_tile(tiles, largest.0, largest.1) {
        return vec![Region::whole(image.0, image.1)];
    }
    let side = |largest: u32, image: u32, buffer: u32| {
        let count = largest.div_ceil(buffer - 2 * tiles.padding);
        let apart = largest.div_ceil(multiple).div_ceil(count) * multiple;
        (0..count)
            .take_while(move |&i| i == 0 || i * apart + tiles.padding < image)
            .map(move |i| (i * apart, ((i + 1) * apart + tiles.padding).min(image)))
    };
    side(largest.0, image.0, tiles.width)
        .flat_map(|(left, right)| {
            side(largest.1, image.1, tiles.height).map(move |(top, bottom)| Region {
                left,
                top,
                right,
                bottom,
            })
        })
        .collect()
}

/// The depth and similarity maps of one view, put together from those of its tiles.
pub struct TileMerge {
    image: (u32, u32),
    /// Pixels of the processed image per value of a map.
    step: u32,
    /// The overlap, in values of a map.
    padding: u32,
    pixels: Vec<Merged>,
}

/// The values of the tiles that have a depth here, times their weights, and the weights.
#[derive(Clone, Copy, Default)]
struct Merged {
    depth: f32,
    similarity: f32,
    weight: f32,
}

impl TileMerge {
    pub fn new(width: u32, height: u32, step: u32, tiles: &TileParams) -> Self {
        let size = width.div_ceil(step) as usize * height.div_ceil(step) as usize;
        Self {
            image: (width, height),
            step,
            padding: tiles.padding / step,
            pixels: vec![Merged::default(); size],
        }
    }

    /// Adds the maps of the tile at `region`, row by row, a value per `step` pixels of it. A
    /// depth that is not above zero is none.
    pub fn add(&mut self, region: &Region, depth: &[f32], similarity: &[f32]) {
        let at = region.downscaled(self.step);
        let (width, height) = (at.width() as usize, at.height() as usize);
        assert_eq!(depth.len(), width * height);
        assert_eq!(similarity.len(), width * height);
        let across = self.ramp(at.width(), region.left > 0, region.right < self.image.0);
        let down = self.ramp(at.height(), region.top > 0, region.bottom < self.image.1);
        let full = self.image.0.div_ceil(self.step) as usize;
        for (y, share) in down.into_iter().enumerate() {
            let row = (at.top as usize + y) * full + at.left as usize;
            for (x, merged) in self.pixels[row..row + width].iter_mut().enumerate() {
                let i = y * width + x;
                if depth[i] > 0.0 {
                    let weight = across[x] * share;
                    merged.depth += depth[i] * weight;
                    merged.similarity += similarity[i] * weight;
                    merged.weight += weight;
                }
            }
        }
    }

    /// The weights along one side of a tile: they rise over the padding where another tile
    /// comes before, and fall over it where one follows, with a margin of two values at both
    /// ends of the slope. Upstream's weights of the sides and corners are products of these.
    fn ramp(&self, length: u32, before: bool, after: bool) -> Vec<f32> {
        let padding = i64::from(self.padding);
        // Upstream divides by zero or less for tiles that overlap by four values or fewer.
        let slope = (padding - 4).max(1) as f32;
        let share = |from_end: i64| ((from_end - 2) as f32 / slope).clamp(0.0, 1.0);
        let length = i64::from(length);
        (0..length)
            .map(|i| {
                let mut weight = 1.0;
                if before && i < padding {
                    weight *= share(i);
                }
                if after && i >= length - padding {
                    weight *= share(length - i);
                }
                weight
            })
            .collect()
    }

    /// The depth and similarity maps. A pixel without a depth in any tile has `-1` and `1`.
    ///
    /// Upstream takes the weights to add up to one and blends the `-1` of a tile without a
    /// depth into the others', which gives a depth that no tile found. Here the tiles with a
    /// depth count alone, and only as far as their weights add up.
    pub fn finish(self) -> (Vec<f32>, Vec<f32>) {
        self.pixels
            .into_iter()
            .map(|merged| {
                if merged.weight > 0.0 {
                    (
                        merged.depth / merged.weight,
                        merged.similarity / merged.weight,
                    )
                } else {
                    (-1.0, 1.0)
                }
            })
            .unzip()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiles(side: u32, padding: u32) -> TileParams {
        TileParams {
            width: side,
            height: side,
            padding,
        }
    }

    #[test]
    fn tiles_overlap_by_the_padding() {
        let regions = tile_regions(&tiles(1024, 64), (2016, 1512), (2016, 1512), 4);
        let columns: Vec<_> = regions
            .iter()
            .step_by(2)
            .map(|r| (r.left, r.right))
            .collect();
        assert_eq!(columns, [(0, 736), (672, 1408), (1344, 2016)]);
        let rows: Vec<_> = regions[..2].iter().map(|r| (r.top, r.bottom)).collect();
        assert_eq!(rows, [(0, 820), (756, 1512)]);
        // Upstream takes this for one tile, comparing the width with the height.
        assert!(!one_tile(&tiles(1512, 64), 2016, 1512));
        assert_eq!(
            tile_regions(&tiles(2016, 64), (2016, 1512), (2016, 1512), 4).len(),
            1
        );
        // A smaller image of the same scene gets only the tiles it needs.
        let small = tile_regions(&tiles(1024, 64), (2016, 1512), (700, 700), 4);
        assert_eq!(small, [Region::whole(700, 700)]);
    }

    fn size(region: &Region, step: u32) -> usize {
        let at = region.downscaled(step);
        (at.width() * at.height()) as usize
    }

    #[test]
    fn the_weights_of_overlapping_tiles_add_up_to_one() {
        let params = tiles(96, 16);
        let regions = tile_regions(&params, (160, 112), (160, 112), 2);
        assert!(regions.len() > 3);
        let mut merge = TileMerge::new(160, 112, 2, &params);
        for region in &regions {
            let ones = vec![1.0; size(region, 2)];
            merge.add(region, &ones, &ones);
        }
        assert!(merge.pixels.iter().all(|p| (p.weight - 1.0).abs() < 1e-6));
    }

    #[test]
    fn a_tile_without_depths_leaves_the_others_theirs() {
        let params = tiles(48, 16);
        let regions = tile_regions(&params, (80, 32), (80, 32), 2);
        let mut merge = TileMerge::new(80, 32, 2, &params);
        for (i, region) in regions.iter().enumerate() {
            let (depth, similarity) = if i == 1 { (-1.0, 1.0) } else { (2.0, 0.25) };
            let pixels = size(region, 2);
            merge.add(region, &vec![depth; pixels], &vec![similarity; pixels]);
        }
        let (depth, similarity) = merge.finish();
        // No value is a blend of a depth with none.
        assert!(depth.contains(&-1.0));
        for (&d, &s) in depth.iter().zip(&similarity) {
            assert!(d == -1.0 && s == 1.0 || (d - 2.0).abs() < 1e-5 && (s - 0.25).abs() < 1e-5);
        }
    }
}
