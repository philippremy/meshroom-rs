//! `extractDSPSIFT`: features of VLFeat's covariant detector, each described by the mean
//! of the SIFT descriptors of several domain sizes around it.

use rayon::prelude::*;

use super::filter::{distances_to_stronger, sort_by_key, spread_over_grid};
use super::{ContrastFiltering, Describer, EDGE_THRESHOLD, Stored};
use crate::vlfeat::covdet::{Detector, Feature, Options};
use crate::vlfeat::sift::raw_descriptor;
use crate::vlfeat::{Buffers, Gradient, polar_gradient};
use crate::{Descriptors, PointFeature, Regions};

/// Half the side of a patch, in samples.
const PATCH_RESOLUTION: usize = 15;
const PATCH_SIDE: usize = 2 * PATCH_RESOLUTION + 1;
/// Half the side of a patch, in multiples of the feature's scale.
const PATCH_EXTENT: f64 = 7.5;
const PATCH_SMOOTHING: f64 = 1.0;
/// The scale of the SIFT descriptor within a patch.
const PATCH_SIGMA: f64 =
    PATCH_EXTENT / (3.0 * (4.0 + 1.0) / 2.0) / (PATCH_EXTENT / PATCH_RESOLUTION as f64);

/// The domain sizes, as factors of the detected frame.
const SMALLEST_DOMAIN: f64 = 1.0 / 6.0;
const LARGEST_DOMAIN: f64 = 3.0;

/// Features this close to the border are dropped, in multiples of their scale.
const BOUNDARY_MARGIN: f64 = 2.0;

pub(super) fn describe(
    describer: &Describer,
    image: &[f32],
    width: usize,
    height: usize,
    buffers: &mut Buffers,
) -> Regions {
    let options = Options {
        first_octave: describer.first_octave_for(width, height),
        octave_resolution: describer.levels,
        peak_threshold: describer
            .detection_threshold(image, width, height)
            .unwrap_or(0.0),
        edge_threshold: EDGE_THRESHOLD,
    };
    // `None` for images too small for a single octave.
    let Some(detector) = Detector::new(image, width, height, &options, buffers) else {
        return Regions {
            features: Vec::new(),
            descriptors: Descriptors::Bytes(Vec::new()),
        };
    };
    let mut features = detector.detect(buffers);
    features.retain(|f| detector.is_inside(&f.frame, BOUNDARY_MARGIN));
    detector.orient(&mut features);

    let chosen = choose(describer, &features, (width, height));
    let descriptors: Vec<[u8; 128]> = chosen
        .par_iter()
        .map_init(Workspace::default, |workspace, &i| {
            let mean = workspace.descriptor(&detector, &features[i], describer.domain_sizes);
            <[u8; 128]>::from_sift(&mean)
        })
        .collect();
    detector.recycle(buffers);
    Regions {
        features: chosen.iter().map(|&i| point(&features[i])).collect(),
        descriptors: Descriptors::Bytes(descriptors),
    }
}

/// Which features to describe, in which order.
fn choose(describer: &Describer, features: &[Feature], size: (usize, usize)) -> Vec<usize> {
    use ContrastFiltering::*;
    let max = describer.max_features;
    let sigma = |i: usize| features[i].sigma;
    // With its sign, so that minima of the difference of Gaussians come last, as upstream.
    let peak = |i: usize| features[i].peak_score;
    let position = |i: usize| (features[i].frame.x, features[i].frame.y);
    let mut order: Vec<usize> = (0..features.len()).collect();
    match describer.contrast {
        GridSortScaleSteps => {
            sort_by_key(&mut order, |i| ((sigma(i).log2() * 3.0) as i32, peak(i)))
        }
        GridSortOctaveSteps => sort_by_key(&mut order, |i| (sigma(i).log2() as i32, peak(i))),
        GridSort => sort_by_key(&mut order, |i| sigma(i) * peak(i)),
        _ => sort_by_key(&mut order, sigma),
    }
    if describer.contrast == NonExtremaFiltering {
        if order.len() > max {
            // Upstream leaves the peaks it compares here all zero, so that its choice is
            // an accident of the sorting.
            let radius = distances_to_stronger(features.len(), position, |i| peak(i).abs());
            sort_by_key(&mut order, |i| radius[i]);
            order.truncate(max);
        }
    } else if describer.grid > 0 && describer.contrast != Static {
        if order.len() > max {
            order = spread_over_grid(&order, position, size, describer.grid, max);
        }
    } else {
        order.truncate(max);
    }
    order
}

fn point(feature: &Feature) -> PointFeature {
    let frame = &feature.frame;
    let (mut x, mut y) = (f64::from(frame.a11), f64::from(frame.a21));
    let squared = x * x + y * y;
    if squared > 0.0 {
        let norm = squared.sqrt();
        (x, y) = (x / norm, y / norm);
    }
    PointFeature {
        x: frame.x,
        y: frame.y,
        scale: feature.sigma,
        orientation: y.atan2(x) as f32,
    }
}

struct Workspace {
    patch: Vec<f32>,
    gradient: Vec<Gradient>,
    rows: Vec<[f32; 128]>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            patch: vec![0.0; PATCH_SIDE * PATCH_SIDE],
            gradient: vec![[0.0; 2]; PATCH_SIDE * PATCH_SIDE],
            rows: Vec::new(),
        }
    }
}

impl Workspace {
    fn descriptor(&mut self, detector: &Detector, feature: &Feature, sizes: usize) -> [f32; 128] {
        // One domain size means no pooling: the detected frame itself.
        let (smallest, step) = if sizes > 1 {
            (
                SMALLEST_DOMAIN as f32,
                ((LARGEST_DOMAIN - SMALLEST_DOMAIN) / sizes as f64) as f32,
            )
        } else {
            (1.0, 0.0)
        };
        self.rows.clear();
        for s in 0..sizes {
            let size = (s as f32).mul_add(step, smallest);
            let mut frame = feature.frame;
            frame.a11 *= size;
            frame.a12 *= size;
            frame.a21 *= size;
            frame.a22 *= size;
            detector.patch(
                &mut self.patch,
                PATCH_RESOLUTION,
                PATCH_EXTENT,
                PATCH_SMOOTHING,
                &frame,
            );
            polar_gradient(&self.patch, PATCH_SIDE, PATCH_SIDE, &mut self.gradient);
            let centre = [PATCH_RESOLUTION as f64; 2];
            let row = raw_descriptor(
                &self.gradient,
                PATCH_SIDE,
                PATCH_SIDE,
                centre,
                PATCH_SIGMA,
                0.0,
            );
            self.rows.push(row.unwrap_or([0.0; 128]));
        }
        mean(&self.rows)
    }
}

/// The mean of the rows, summed in the order Eigen uses: the first, then pairs of pairs.
fn mean(rows: &[[f32; 128]]) -> [f32; 128] {
    let Some((first, rest)) = rows.split_first() else {
        return [0.0; 128];
    };
    let mut sum = *first;
    let (fours, others) = rest.as_chunks::<4>();
    for [a, b, c, d] in fours {
        for (k, sum) in sum.iter_mut().enumerate() {
            *sum += (a[k] + b[k]) + (c[k] + d[k]);
        }
    }
    for row in others {
        for (sum, value) in sum.iter_mut().zip(row) {
            *sum += value;
        }
    }
    sum.map(|v| v / rows.len() as f32)
}
