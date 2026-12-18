//! `extractSIFT`: the SIFT of VLFeat's `sift.c`.

use rayon::prelude::*;

use super::filter::{distances_to_stronger, sort_by_key, spread_over_grid};
use super::{ContrastFiltering, Describer, EDGE_THRESHOLD, Stored};
use crate::vlfeat::Buffers;
use crate::vlfeat::sift::{Keypoint, Sift};
use crate::{DescriberType, PointFeature, Regions};

/// A feature of one orientation. Its descriptor is converted at once, to keep the
/// candidates of all octaves small.
struct Described<D> {
    feature: PointFeature,
    peak: f32,
    descriptor: D,
}

pub(super) fn describe<D: Stored>(
    describer: &Describer,
    image: &[f32],
    width: usize,
    height: usize,
    buffers: &mut Buffers,
) -> Regions {
    let first_octave = describer.first_octave_for(width, height);
    let mut sift = Sift::new(width, height, describer.levels, first_octave, buffers);
    sift.edge_threshold = EDGE_THRESHOLD;
    if let Some(threshold) = describer.detection_threshold(image, width, height) {
        sift.peak_threshold = threshold;
    }
    let oriented = describer.kind != DescriberType::SiftUpright;

    let mut found = Vec::new();
    let mut more = sift.first_octave(image);
    while more {
        let keys = sift.detect();
        let chosen = choose(describer, &keys, (width, height));
        let of_keys: Vec<Vec<Described<D>>> = chosen
            .par_iter()
            .map(|&i| describe_keypoint(&sift, &keys[i], oriented))
            .collect();
        found.extend(of_keys.into_iter().flatten());
        more = sift.next_octave();
    }
    sift.recycle(buffers);

    let chosen = final_choice(describer, &found, (width, height));
    Regions {
        features: chosen.iter().map(|&i| found[i].feature).collect(),
        descriptors: D::collect(chosen.iter().map(|&i| found[i].descriptor).collect()),
    }
}

/// Which keypoints of an octave to describe.
fn choose(describer: &Describer, keys: &[Keypoint], size: (usize, usize)) -> Vec<usize> {
    use ContrastFiltering::*;
    let max = describer.max_features;
    let mut order: Vec<usize> = (0..keys.len()).collect();
    let position = |i: usize| (keys[i].x, keys[i].y);
    match describer.contrast {
        GridSort | GridSortScaleSteps | GridSortOctaves
            if describer.grid > 0 && keys.len() > max =>
        {
            match describer.contrast {
                GridSortScaleSteps => sort_by_key(&mut order, |i| {
                    (scale_step(keys[i].sigma, 3.0), keys[i].peak_value)
                }),
                GridSort => sort_by_key(&mut order, |i| keys[i].sigma * keys[i].peak_value),
                _ => sort_by_key(&mut order, |i| keys[i].peak_value),
            }
            spread_over_grid(&order, position, size, describer.grid, max)
        }
        NonExtremaFiltering => {
            let radius = distances_to_stronger(keys.len(), position, |i| keys[i].peak_value);
            sort_by_key(&mut order, |i| radius[i] * keys[i].sigma);
            order.truncate(max);
            order
        }
        _ => order,
    }
}

fn scale_step(scale: f32, steps: f32) -> i32 {
    (scale.log2() * steps) as i32
}

fn describe_keypoint<D: Stored>(sift: &Sift, key: &Keypoint, oriented: bool) -> Vec<Described<D>> {
    let angles = if oriented {
        sift.orientations(key)
    } else {
        vec![0.0]
    };
    angles
        .into_iter()
        .filter_map(|angle| {
            // VLFeat makes none for keypoints on the last row of their octave. Upstream
            // keeps them with whatever its buffer holds, another feature's descriptor.
            Some(Described {
                feature: PointFeature {
                    x: key.x,
                    y: key.y,
                    scale: key.sigma,
                    orientation: angle as f32,
                },
                peak: key.peak_value,
                descriptor: D::from_sift(&sift.descriptor(key, angle)?),
            })
        })
        .collect()
}

/// The order and number of the features of all octaves.
fn final_choice<D: Stored>(
    describer: &Describer,
    found: &[Described<D>],
    size: (usize, usize),
) -> Vec<usize> {
    use ContrastFiltering::*;
    let max = describer.max_features;
    let feature = |i: usize| found[i].feature;
    let position = |i: usize| (feature(i).x, feature(i).y);
    let mut order: Vec<usize> = (0..found.len()).collect();
    match describer.contrast {
        GridSortScaleSteps => sort_by_key(&mut order, |i| {
            (scale_step(feature(i).scale, 3.0), found[i].peak)
        }),
        GridSortOctaveSteps => sort_by_key(&mut order, |i| {
            (scale_step(feature(i).scale, 1.0), found[i].peak)
        }),
        GridSort => sort_by_key(&mut order, |i| feature(i).scale * found[i].peak),
        _ => sort_by_key(&mut order, |i| feature(i).scale),
    }
    if found.len() <= max {
        return order;
    }
    if describer.contrast == NonExtremaFiltering {
        // In the sorted order, as upstream has them here.
        let radius = distances_to_stronger(
            order.len(),
            |i| position(order[i]),
            |i| found[order[i]].peak,
        );
        let mut ranks: Vec<usize> = (0..order.len()).collect();
        sort_by_key(&mut ranks, |i| radius[i] * feature(order[i]).scale);
        ranks.truncate(max);
        return ranks.into_iter().map(|i| order[i]).collect();
    }
    if describer.grid > 0 {
        return spread_over_grid(&order, position, size, describer.grid, max);
    }
    order
}
