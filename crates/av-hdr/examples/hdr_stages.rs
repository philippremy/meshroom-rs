//! Every stage of making an HDR image, on images of raw floats, for baseline/compare_hdr.py.
//!
//! `hdr_stages make FOLDER WIDTH HEIGHT EXPOSURE...` makes two groups of images of made-up
//! scenes; `hdr_stages run FOLDER OUTPUT WIDTH HEIGHT EXPOSURE...` writes what each stage gives.

use std::path::Path;

use av_hdr::sampling::{Bracket, Options, Sample, Selection, extract, write};
use av_hdr::{Curve, Function, Highlights, MergeOptions, calibration, correct_highlights, merge};
use av_numeric::random::Mt19937;

const QUANTIZATION: usize = 1024;

fn floats(path: &Path, values: &[f32]) {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(path, bytes).unwrap();
}

fn make(folder: &Path, (width, height): (usize, usize), exposures: &[f64]) {
    let mut generator = Mt19937::new(7);
    let mut random = || (f64::from(generator.next_u32()) / 4_294_967_296.0) as f32;
    let reach = 1.2 / (exposures[0] * exposures[exposures.len() - 1]).sqrt() as f32;
    for group in 0..2 {
        // Smooth light with some edges and some noise, over a large range.
        let waves: Vec<[f32; 4]> = (0..6)
            .map(|_| [random() * 0.05, random() * 0.05, random() * 6.0, random()])
            .collect();
        let light: Vec<[f32; 3]> = (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as f32, (i / width) as f32);
                let wave: f32 = waves
                    .iter()
                    .map(|[a, b, c, d]| (x * a + y * b + c).sin() * d)
                    .sum();
                let edge = if (x + 2.0 * y) % 230.0 < 80.0 {
                    0.3
                } else {
                    1.0
                };
                let light = reach * edge * (wave * 4.0).exp();
                [light, light * 0.8, light * (0.6 + 0.2 * (x * 0.01).sin())]
            })
            .collect();
        for (k, &exposure) in exposures.iter().enumerate() {
            let values: Vec<f32> = light
                .iter()
                .flatten()
                .map(|v| {
                    let value = (v * exposure as f32).min(1.0).powf(1.0 / 1.4);
                    ((value + (random() - 0.5) * 0.004).clamp(0.0, 1.0) * 255.0).round() / 255.0
                })
                .collect();
            floats(&folder.join(format!("{group}_{k}.raw")), &values);
        }
    }
}

fn run(folder: &Path, output: &Path, size: (usize, usize), exposures: &[f64]) {
    let read = |group: usize, k: usize| -> Vec<[f32; 3]> {
        let bytes = std::fs::read(folder.join(format!("{group}_{k}.raw"))).unwrap();
        let values: Vec<f32> = bytes
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&b| f32::from_le_bytes(b))
            .collect();
        values.as_chunks::<3>().0.to_vec()
    };
    let images: Vec<Vec<Vec<[f32; 3]>>> = (0..2)
        .map(|group| (0..exposures.len()).map(|k| read(group, k)).collect())
        .collect();

    let mut options = Options {
        block_size: 256,
        radius: 5,
        max_count: 200,
        quantization: QUANTIZATION,
        seed: Mt19937::DEFAULT_SEED,
        grid: false,
    };
    let mut samples: Vec<Vec<Sample>> = Vec::new();
    let mut selection = Selection::new(QUANTIZATION, Mt19937::DEFAULT_SEED);
    for (group, images) in images.iter().enumerate() {
        let brackets: Vec<Bracket> = images
            .iter()
            .zip(exposures)
            .enumerate()
            .map(|(k, (pixels, &exposure))| Bracket {
                view: (group * 100 + k) as u32,
                exposure,
                pixels,
            })
            .collect();
        for grid in [false, true] {
            options.grid = grid;
            let found = extract(&brackets, size, &options).unwrap();
            let kind = if grid { "grid" } else { "even" };
            write(&output.join(format!("{kind}_{group}.dat")), &found).unwrap();
            if !grid {
                selection.add(group, &found);
                samples.push(found);
            }
        }
    }
    selection.reduce(60_000);
    let used: Vec<Vec<Sample>> = samples
        .iter()
        .enumerate()
        .map(|(group, samples)| selection.used(group, samples))
        .collect();
    for (group, used) in used.iter().enumerate() {
        write(&output.join(format!("used_{group}.dat")), used).unwrap();
    }

    let save = |name: &str, curve: &Curve| {
        floats(
            &output.join(format!("{name}.curve")),
            &curve.channels.concat(),
        );
    };
    let triangle = Curve::weight(Function::Triangle, QUANTIZATION);
    let mut debevec = calibration::debevec(&used, &triangle, QUANTIZATION as f32).unwrap();
    debevec.scale();
    save("debevec", &debevec);
    save(
        "grossberg",
        &calibration::grossberg(&used, QUANTIZATION).unwrap(),
    );
    save(
        "laguerre",
        &calibration::laguerre(&used, QUANTIZATION).unwrap(),
    );
    save("linear", &Curve::linear(QUANTIZATION));

    let pixels: Vec<&[[f32; 3]]> = images[0].iter().map(Vec::as_slice).collect();
    for (name, function) in [
        ("gaussian", Function::Gaussian),
        ("triangle", Function::Triangle),
        ("plateau", Function::Plateau),
    ] {
        let weight = Curve::weight(function, QUANTIZATION);
        save(name, &weight);
        for reference in 0..exposures.len() {
            let options = MergeOptions {
                min_significant: 0.05,
                max_significant: 0.995,
                reference,
                reference_exposure: exposures[reference],
                light_masks: true,
            };
            let response = Curve::linear(QUANTIZATION);
            let mut merged = merge(&pixels, exposures, &weight, &response, &options);
            let save = |stage: &str, values: &[[f32; 3]]| {
                let path = output.join(format!("{name}_{reference}_{stage}.image"));
                floats(&path, values.as_flattened());
            };
            save("radiance", &merged.radiance);
            let masks = merged.masks.take().unwrap();
            save("low", &masks.low);
            save("high", &masks.high);
            save("nomid", &masks.no_mid);
            let highlights = Highlights {
                factor: 0.7,
                lux: 120_000.0,
            };
            let exposure = exposures[reference];
            correct_highlights(&mut merged.radiance, pixels[0], size, exposure, highlights);
            save("highlights", &merged.radiance);
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let numbers = |from: usize| -> ((usize, usize), Vec<f64>) {
        let size = [0, 1].map(|i| arguments[from + i].parse().unwrap());
        let exposures = arguments[from + 2..].iter().map(|a| a.parse().unwrap());
        ((size[0], size[1]), exposures.collect())
    };
    let folder = Path::new(&arguments[1]);
    if arguments[0] == "make" {
        let (size, exposures) = numbers(2);
        make(folder, size, &exposures);
    } else {
        let (size, exposures) = numbers(3);
        run(folder, Path::new(&arguments[2]), size, &exposures);
    }
}
