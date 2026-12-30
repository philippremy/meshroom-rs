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
