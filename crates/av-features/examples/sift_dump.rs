//! `sift_dump <width> <height> <image.f32> <out> <first octave> <levels> <peak> <edge>`:
//! every stage of the VLFeat port, as `baseline/sift/dump.c` writes it for upstream.
//! `baseline/compare_sift.py` compares the two.

use std::error::Error;
use std::io::Write;

use av_features::vlfeat::covdet::{Detector, Feature, Frame, Options};
use av_features::vlfeat::sift::{Sift, raw_descriptor};
use av_features::vlfeat::{Buffers, Gradient, polar_gradient};

const MAX_PATCH_DUMPS: usize = 100;
const RESOLUTION: usize = 15;
const SIDE: usize = 2 * RESOLUTION + 1;

struct Settings {
    width: usize,
    height: usize,
    first_octave: i32,
    levels: usize,
    peak: f64,
    edge: f64,
}

fn section(out: &mut Vec<u8>, name: &str, data: &[u8]) {
    let mut header = [0u8; 16];
    header[..name.len()].copy_from_slice(name.as_bytes());
    out.extend_from_slice(&header);
    out.extend_from_slice(&(data.len() as u64).to_le_bytes());
    out.extend_from_slice(data);
}

fn floats(out: &mut Vec<u8>, values: &[f32]) {
    out.extend(values.iter().flat_map(|v| v.to_le_bytes()));
}

fn features(out: &mut Vec<u8>, name: &str, features: &[Feature], oriented: bool) {
    let mut data = Vec::new();
    for feature in features {
        let Frame {
            x,
            y,
            a11,
            a12,
            a21,
            a22,
        } = feature.frame;
        let values = [
            x,
            y,
            a11,
            a12,
            a21,
            a22,
            feature.sigma,
            feature.peak_score,
            feature.edge_score,
            feature.orientation_score,
        ];
        floats(&mut data, &values[..if oriented { 10 } else { 9 }]);
    }
    section(out, name, &data);
}

fn dsp_sift(out: &mut Vec<u8>, image: &[f32], settings: &Settings) {
    let options = Options {
        first_octave: settings.first_octave,
        octave_resolution: settings.levels,
        peak_threshold: settings.peak,
        edge_threshold: settings.edge,
    };
    let mut buffers = Buffers::default();
    let (width, height) = (settings.width, settings.height);
    let detector = Detector::new(image, width, height, &options, &mut buffers);
    let mut found = detector
        .as_ref()
        .map_or_else(Vec::new, |d| d.detect(&mut buffers));
    features(out, "detected", &found, false);
    if let Some(detector) = &detector {
        found.retain(|feature| detector.is_inside(&feature.frame, 2.0));
    }
    features(out, "inside", &found, false);
    if let Some(detector) = &detector {
        detector.orient(&mut found);
    }
    features(out, "oriented", &found, true);

    let extent = 7.5;
    let sigma = 7.5 / (3.0 * f64::from(4 + 1) / 2.0) / (7.5 / RESOLUTION as f64);
    let scales = [1.0 / 6.0, 1.0, 3.0];
    let mut patch = vec![0.0f32; SIDE * SIDE];
    let mut gradient = vec![Gradient::default(); SIDE * SIDE];
    let (mut patches, mut gradients, mut descriptors) = (Vec::new(), Vec::new(), Vec::new());
    if let Some(detector) = &detector {
        for (i, feature) in found.iter().enumerate() {
            for scale in scales {
                let scaled = |a: f32| (f64::from(a) * scale) as f32;
                let frame = Frame {
                    a11: scaled(feature.frame.a11),
                    a12: scaled(feature.frame.a12),
                    a21: scaled(feature.frame.a21),
                    a22: scaled(feature.frame.a22),
                    ..feature.frame
                };
                detector.patch(&mut patch, RESOLUTION, extent, 1.0, &frame);
                polar_gradient(&patch, SIDE, SIDE, &mut gradient);
                let center = [RESOLUTION as f64; 2];
                let descriptor =
                    raw_descriptor(&gradient, SIDE, SIDE, center, sigma, 0.0).unwrap_or([0.0; 128]);
                if i < MAX_PATCH_DUMPS {
                    floats(&mut patches, &patch);
                    floats(&mut gradients, gradient.as_flattened());
                }
                floats(&mut descriptors, &descriptor);
            }
        }
    }
    section(out, "patches", &patches);
    section(out, "gradients", &gradients);
    section(out, "dsp_descriptors", &descriptors);
}

fn plain_sift(out: &mut Vec<u8>, image: &[f32], settings: &Settings) {
    let mut sift = Sift::new(
        settings.width,
        settings.height,
        settings.levels,
        settings.first_octave,
        &mut Buffers::default(),
    );
    sift.edge_threshold = settings.edge;
    sift.peak_threshold = settings.peak;
    let (mut keypoints, mut angles, mut descriptors) = (Vec::new(), Vec::new(), Vec::new());
    let mut more = sift.first_octave(image);
    while more {
        for k in sift.detect() {
            for value in [k.octave, k.ix as i32, k.iy as i32, k.is] {
                keypoints.extend(value.to_le_bytes());
            }
            floats(&mut keypoints, &[k.x, k.y, k.s, k.sigma, k.peak_value]);
            let found = sift.orientations(&k);
            angles.extend((found.len() as u64).to_le_bytes());
            for angle in found {
                angles.extend(angle.to_le_bytes());
                let descriptor = sift.descriptor(&k, angle).unwrap_or([0.0; 128]);
                floats(&mut descriptors, &descriptor);
            }
        }
        more = sift.next_octave();
    }
    section(out, "keypoints", &keypoints);
    section(out, "angles", &angles);
    section(out, "descriptors", &descriptors);
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [
        width,
        height,
        input,
        output,
        first_octave,
        levels,
        peak,
        edge,
    ] = arguments.as_slice()
    else {
        return Err(
            "usage: sift_dump <width> <height> <image.f32> <out> <first octave> \
                    <levels> <peak> <edge>"
                .into(),
        );
    };
    let settings = Settings {
        width: width.parse()?,
        height: height.parse()?,
        first_octave: first_octave.parse()?,
        levels: levels.parse()?,
        peak: peak.parse()?,
        edge: edge.parse()?,
    };
    let image: Vec<f32> = std::fs::read(input)?
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&bytes| f32::from_le_bytes(bytes))
        .collect();
    let mut out = Vec::new();
    dsp_sift(&mut out, &image, &settings);
    plain_sift(&mut out, &image, &settings);
    std::fs::File::create(output)?.write_all(&out)?;
    Ok(())
}
