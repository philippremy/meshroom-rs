//! Finds the charts in the images `baseline/compare_color_checkers.py` made, and the
//! corrections for the colors it made.
//!
//! `cargo run --release -p av-calibration --example color_checkers -- <folder>`

use std::path::Path;

use av_calibration::color_checker::{Checker, Method, correction, detect, write};

fn numbers<const N: usize, T>(path: &Path, read: impl Fn([u8; N]) -> T) -> Vec<T> {
    let bytes = std::fs::read(path).unwrap();
    bytes.as_chunks::<N>().0.iter().map(|b| read(*b)).collect()
}

fn main() {
    let folder = std::env::args().nth(1).unwrap();
    let folder = Path::new(&folder);
    let list = std::fs::read_to_string(folder.join("images.txt")).unwrap();
    for line in list.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let [name, width, height, kind, most] = words[..] else {
            panic!("{line}");
        };
        let size = (width.parse().unwrap(), height.parse().unwrap());
        let pixels = numbers(&folder.join(format!("{name}.in")), f32::from_ne_bytes);
        let pixels = pixels.as_chunks::<4>().0;
        let start = std::time::Instant::now();
        let found = detect(pixels, size, kind.parse().unwrap(), most.parse().unwrap());
        let time = start.elapsed();
        println!("{name}: {} in {time:.0?}", found.len());
        write(&folder.join(format!("{name}.json")), &found).unwrap();
    }
    let colors = numbers(&folder.join("colors.in"), f64::from_ne_bytes);
    let charts = colors.as_chunks::<3>().0.as_chunks::<24>().0.iter();
    let matrices = charts.flat_map(|colors| {
        let checker = Checker {
            colors: colors.to_vec(),
            ..Checker::default()
        };
        let found = correction(&[(&checker, 1.0)], Method::Full).unwrap();
        // Row after row.
        found.matrix.transpose().as_slice().to_vec()
    });
    let bytes: Vec<u8> = matrices.flat_map(f64::to_ne_bytes).collect();
    std::fs::write(folder.join("matrices.out"), bytes).unwrap();
}
