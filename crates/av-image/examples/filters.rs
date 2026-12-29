//! Applies each filter of `imageProcessing` to the images `baseline/compare_filters.py` made.
//!
//! `cargo run --release -p av-image --example filters -- <folder> <width> <height>`

use std::path::Path;

use av_image::filters::*;

fn main() {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let folder = Path::new(&arguments[0]);
    let size = (arguments[1].parse().unwrap(), arguments[2].parse().unwrap());

    let load = |name: &str| -> Vec<Pixel> {
        let bytes = std::fs::read(folder.join(name)).unwrap();
        let read = |b: &[u8; 16]| {
            std::array::from_fn(|k| f32::from_ne_bytes(b[4 * k..][..4].try_into().unwrap()))
        };
        bytes.as_chunks::<16>().0.iter().map(read).collect()
    };
    let run = |input: &str, name: &str, filter: &dyn Fn(&mut Vec<Pixel>)| {
        let mut pixels = load(input);
        filter(&mut pixels);
        let values = pixels.as_flattened().iter();
        let bytes: Vec<u8> = values.flat_map(|v| v.to_ne_bytes()).collect();
        std::fs::write(folder.join(format!("{name}.out")), bytes).unwrap();
    };

    run("broken.in", "nonfinite", &|p| {
        fix_non_finite(p, size);
    });
    run("holes.in", "fill", &|p| fill_holes(p, size));
    let run = |name: &str, filter: &dyn Fn(&mut Vec<Pixel>)| run("photo.in", name, filter);
    run("contrast", &|p| contrast(p, 3.5));
    for side in [3, 4, 5] {
        run(&format!("median{side}"), &|p| *p = median(p, size, side));
    }
    for width in [1, 3, 5, 9] {
        run(&format!("sharpen{width}"), &|p| {
            *p = sharpen(p, size, width as f32, 1.7, 0.05);
        });
    }
    let uniform = Noise::Uniform {
        low: -0.1,
        high: 0.3,
    };
    let gaussian = Noise::Gaussian {
        mean: 0.1,
        deviation: 0.2,
    };
    let salt = Noise::Salt {
        value: 0.7,
        portion: 0.2,
    };
    run("uniform", &|p| noise(p, size, uniform, false));
    run("gaussian", &|p| noise(p, size, gaussian, true));
    run("salt", &|p| noise(p, size, salt, true));
    run("bilateral0", &|p| *p = bilateral(p, size, 0, 2.5, 0.3));
    run("bilateral7", &|p| *p = bilateral(p, size, 7, 4.0, 0.1));
    run("clahe4", &|p| equalize_histogram(p, size, 8, 4.0));
    run("clahe0", &|p| equalize_histogram(p, size, 7, 0.0));
    for (name, strength, color_strength, template, search) in
        [("nlm7", 5.0, 10.0, 7, 21), ("nlm5", 20.0, 3.0, 5, 11)]
    {
        let options = NonLocalMeans {
            strength,
            color_strength,
            template,
            search,
        };
        run(name, &|p| non_local_means(p, size, options));
    }
    for orientation in 1..=8 {
        run(&format!("orientation{orientation}"), &|p| {
            *p = reorient(std::mem::take(p), size, orientation).0;
        });
    }
}
