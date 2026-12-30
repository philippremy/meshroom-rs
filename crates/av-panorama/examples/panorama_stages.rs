//! What each stage of joining a panorama gives, on images of raw numbers, for
//! baseline/compare_panorama.py.
//!
//! `panorama_stages make FOLDER WIDTH HEIGHT LEVELS SEED` makes images of a made-up scene and
//! labels; `panorama_stages run FOLDER OUTPUT` writes what each stage gives.

use std::path::{Path, PathBuf};

use av_numeric::random::Mt19937;
use av_panorama::compose::{Images, Layout, Method, Overlay, compose};
use av_panorama::feather::feather;
use av_panorama::raster::{Raster, Region, Rgb};
use av_panorama::seams::{GraphCut, NOBODY, Strongest, distances};

fn write<T: Copy + Send + Sync, const N: usize>(
    path: &Path,
    image: &Raster<T>,
    bytes: impl Fn(T) -> [u8; N],
) {
    let mut out = (image.width as u32).to_le_bytes().to_vec();
    out.extend((image.height as u32).to_le_bytes());
    out.extend(image.values.iter().flat_map(|&v| bytes(v)));
    std::fs::write(path, out).unwrap();
}

fn read<T: Copy + Send + Sync, const N: usize>(
    path: PathBuf,
    value: impl Fn([u8; N]) -> T,
) -> Raster<T> {
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let size = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
    let values = bytes[8..].as_chunks::<N>().0.iter().map(|&v| value(v));
    Raster::new(size(0), size(4), values.collect())
}

fn floats<const N: usize, const B: usize>(values: [f32; N]) -> [u8; B] {
    let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
    bytes.try_into().unwrap()
}

fn color(bytes: [u8; 12]) -> Rgb {
    [0, 4, 8].map(|k| f32::from_le_bytes(bytes[k..k + 4].try_into().unwrap()))
}

fn make(folder: &Path, (width, height): (usize, usize), levels: usize, seed: u32) {
    let mut generator = Mt19937::new(seed);
    let mut random = || f64::from(generator.next_u32()) / 4_294_967_296.0;
    let waves: Vec<[f64; 4]> = (0..9)
        .map(|k| {
            let turns = (random() * 9.0 * f64::from(k + 1)).round();
            [
                turns,
                random() * 0.3,
                random() * 6.0,
                1.0 / f64::from(k + 2),
            ]
        })
        .collect();
    let count = 7;
    let mut list = format!("{width} {height} {levels} {count}\n");
    for k in 0..count {
        let w = width / 4 + (random() * 40.0) as usize;
        let h = height / 2 + (random() * height as f64 / 3.0) as usize;
        let left = (k * width / count + (random() * 20.0) as usize) % width;
        let top = (random() * (height - h) as f64) as usize;
        list += &format!("{left} {top}\n");
        let gain = 0.6 + 0.8 * random();
        let ghost = (random() * w as f64, random() * h as f64);
        let place = |x: usize, y: usize| {
            let (x, y) = (x as f64 / w as f64 - 0.5, y as f64 / h as f64 - 0.5);
            (x * x + y * y).sqrt()
        };
        let mask = Raster::from_fn(w, h, |x, y| u8::from(place(x, y) < 0.56) * 255);
        let weights = Raster::from_fn(w, h, |x, y| (1.0 - 1.4 * place(x, y)).max(0.0) as f32);
        let colors = Raster::from_fn(w, h, |x, y| {
            if mask.at(x, y) == 0 {
                return [1.0, 0.0, 0.0];
            }
            let turn = (x + left) as f64 / width as f64 * std::f64::consts::TAU;
            let wave: f64 = waves
                .iter()
                .map(|[a, b, c, d]| (turn * a + (y + top) as f64 * b + c).sin() * d)
                .sum();
            // Something that only this image shows.
            let near = (x as f64 - ghost.0).hypot(y as f64 - ghost.1) < 14.0;
            let light = gain * (1.2 * wave).exp() * if near { 3.0 } else { 1.0 };
            [light, light * 0.8, 0.3 + 0.2 * light].map(|v| v as f32)
        });
        write(&folder.join(format!("{k}_mask.exr")), &mask, |v| [v]);
        write(
            &folder.join(format!("{k}_weight.exr")),
            &weights,
            f32::to_le_bytes,
        );
        write(&folder.join(format!("{k}.exr")), &colors, floats::<3, 12>);
    }
    std::fs::write(folder.join("list.txt"), list).unwrap();
}

struct Files<'a>(&'a Path);

impl Images for Files<'_> {
    type Error = std::convert::Infallible;
    fn colors(&self, id: u32) -> Result<Raster<Rgb>, Self::Error> {
        Ok(read(self.0.join(format!("{id}.exr")), color))
    }
    fn mask(&self, id: u32) -> Result<Raster<bool>, Self::Error> {
        let path = self.0.join(format!("{id}_mask.exr"));
        Ok(read(path, |[v]: [u8; 1]| v != 0))
    }
    fn weights(&self, id: u32) -> Result<Raster<f32>, Self::Error> {
        let path = self.0.join(format!("{id}_weight.exr"));
        Ok(read(path, f32::from_le_bytes))
    }
}

fn run(folder: &Path, output: &Path) {
    let list = std::fs::read_to_string(folder.join("list.txt")).unwrap();
    let numbers: Vec<usize> = list
        .split_whitespace()
        .map(|v| v.parse().unwrap())
        .collect();
    let (size, levels) = ((numbers[0], numbers[1]), numbers[2]);
    let files = Files(folder);
    let places: Vec<(usize, usize)> = numbers[4..].chunks(2).map(|p| (p[0], p[1])).collect();
    let mut strongest = Strongest::new(size.0, size.1);
    let mut regions = Vec::new();
    for (k, &(left, top)) in (0u32..).zip(&places) {
        let (Ok(colors), Ok(mask), Ok(weights)) =
            (files.colors(k), files.mask(k), files.weights(k));
        let filled = feather(&colors, &mask);
        write(
            &output.join(format!("feather_{k}")),
            &filled,
            floats::<3, 12>,
        );
        write(
            &output.join(format!("distance_{k}")),
            &distances(&mask),
            |d| ((d * d).round() as i32).to_le_bytes(),
        );
        strongest.add(k, (left, top), &weights, &mask);
        regions.push(Region {
            left: left as i64,
            top: top as i64,
            width: mask.width as i64,
            height: mask.height as i64,
        });
    }
    let first = strongest.into_labels();
    write(&output.join("labels_first"), &first, u32::to_le_bytes);
    for count in [1, levels] {
        let mut graph = GraphCut::new(first.clone(), count);
        for (k, region) in (0u32..).zip(&regions) {
            let (Ok(colors), Ok(mask)) = (files.colors(k), files.mask(k));
            graph.add((region.left, region.top), &colors, &mask);
        }
        let labels = graph.run(&av_system::progress::Progress::new(""));
        write(
            &output.join(format!("labels_cut{count}")),
            &labels,
            u32::to_le_bytes,
        );
    }

    let labels = read(folder.join("labels"), u32::from_le_bytes);
    for (name, method) in [
        ("replace", Method::Replace),
        ("alpha", Method::Alpha),
        ("multiband", Method::Multiband),
    ] {
        std::fs::create_dir_all(output.join(name)).unwrap();
        let layout = Layout::new(size, (0u32..).zip(regions.iter().copied()), method, 0);
        for k in 0..regions.len() as u32 {
            let region = layout.region(k).unwrap();
            let Ok(part) = compose(
                &layout,
                &region,
                method,
                &labels,
                &files,
                Overlay::default(),
            );
            write(
                &output.join(name).join(format!("{k}.exr")),
                &part,
                floats::<4, 16>,
            );
        }
    }
}

fn main() {
    let arguments: Vec<String> = std::env::args().collect();
    let folder = Path::new(&arguments[2]);
    let number = |k: usize| arguments[k].parse::<usize>().unwrap();
    if arguments[1] == "make" {
        let size = (number(3), number(4));
        make(folder, size, number(5), number(6) as u32);
        // Labels a third as large, for blending: whole blocks, some of images not seen there.
        let labels = Raster::from_fn(size.0 / 3, size.1 / 3, |x, y| {
            let label = ((x + y / 4) * 7 / (size.0 / 3)) as u32 % 8;
            if label == 7 { NOBODY } else { label }
        });
        write(&folder.join("labels"), &labels, u32::to_le_bytes);
    } else {
        run(folder, Path::new(&arguments[3]));
    }
}
