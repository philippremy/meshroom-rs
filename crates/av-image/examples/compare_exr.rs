//! Compares the EXR images of two folders by file name: size, header attributes and pixels.
//!
//! cargo run --release -p av-image --example compare_exr -- <folder A> <folder B>

use std::collections::BTreeSet;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [a, b] = &args[..] else {
        return Err("usage: compare_exr <folder A> <folder B>".into());
    };
    let names = |folder: &str| -> std::io::Result<BTreeSet<String>> {
        Ok(std::fs::read_dir(folder)?
            .filter_map(|e| e.ok()?.file_name().into_string().ok())
            .filter(|n| n.ends_with(".exr"))
            .collect())
    };
    let (names_a, names_b) = (names(a)?, names(b)?);
    for only in names_a.symmetric_difference(&names_b) {
        println!("only in one folder: {only}");
    }
    for name in names_a.intersection(&names_b) {
        let (path_a, path_b) = (Path::new(a).join(name), Path::new(b).join(name));
        let (image_a, image_b) = (
            av_image::read_linear(&path_a)?,
            av_image::read_linear(&path_b)?,
        );
        if (image_a.width, image_a.height) != (image_b.width, image_b.height) {
            println!(
                "{name}: sizes {}x{} and {}x{}",
                image_a.width, image_a.height, image_b.width, image_b.height
            );
            continue;
        }
        let mut different = 0usize;
        let mut worst = 0.0f32;
        let mut worst_relative = 0.0f32;
        let mut sum = 0.0f64;
        // How many values differ by more than a thousandth, a hundredth and a tenth.
        let mut over = [0usize; 3];
        for (x, y) in image_a.pixels.iter().zip(&image_b.pixels) {
            let d = (x - y).abs();
            if d > 0.0 {
                different += 1;
                sum += f64::from(d);
                worst = worst.max(d);
                for (count, limit) in over.iter_mut().zip([1e-3, 1e-2, 1e-1]) {
                    *count += usize::from(d > limit);
                }
                worst_relative = worst_relative.max(d / x.abs().max(y.abs()).max(1e-3));
            }
        }
        let total = image_a.pixels.len();
        println!(
            "{name}: {different} of {total} values differ ({:.3} %), worst {worst:.3e} (relative {worst_relative:.3e}), mean difference {:.3e}",
            100.0 * different as f64 / total as f64,
            sum / total as f64
        );
        println!("    by more than 1e-3, 1e-2, 1e-1: {over:?}");
        let spec_a = av_image::read_spec(&path_a)?.metadata;
        let spec_b = av_image::read_spec(&path_b)?.metadata;
        for key in spec_a.keys().chain(spec_b.keys()).collect::<BTreeSet<_>>() {
            if spec_a.get(key) != spec_b.get(key) {
                println!("    {key}: {:?} / {:?}", spec_a.get(key), spec_b.get(key));
            }
        }
    }
    Ok(())
}
