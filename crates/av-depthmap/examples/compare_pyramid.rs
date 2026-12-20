//! Compares the image pyramid with upstream's: the dense image of a view, downscaled as
//! upstream does for processing, turned into levels of CIELAB.
//!
//! `compare_pyramid <image.exr> <upstream's .mipmap> <process downscale>`

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, ensure};
use av_depthmap::Pyramid;
use cubecl::prelude::CubeElement;
use half::f16;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let image = args.next().context("image")?;
    let dump = args.next().context("mipmap")?;
    let factor: usize = args.next().context("downscale")?.parse()?;

    let start = Instant::now();
    let linear = av_image::read_linear(Path::new(&image))?;
    let read = start.elapsed();
    let client = cubecl::metal::MetalDevice::default();
    let client = cubecl::Device::metal(client)?.client();
    let start = Instant::now();
    let (pixels, width, height) =
        av_depthmap::downscale(&client, &linear.pixels, linear.width, linear.height, factor);
    println!(
        "read {:.2} s, downscaled to {width}x{height} in {:.2} s",
        read.as_secs_f64(),
        start.elapsed().as_secs_f64()
    );

    let theirs: Vec<f16> = std::fs::read(&dump)?
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| f16::from_le_bytes(*b))
        .collect();
    let mut ours = Vec::new();
    for run in 0..2 {
        let start = Instant::now();
        let pyramid = Pyramid::build(&client, &pixels, width as u32, height as u32, 8);
        ours = pyramid.read(&client);
        println!("pyramid {run}: {:.3} s", start.elapsed().as_secs_f64());
        std::fs::write("tmp/scratch/ours.mipmap", f16::as_bytes(&ours))?;
    }
    ensure!(
        ours.len() == theirs.len(),
        "{} values, upstream has {}",
        ours.len(),
        theirs.len()
    );

    let (mut w, mut h, mut offset) = (width, height, 0);
    for level in 0..8 {
        let range = offset..offset + w * h * 4;
        let pairs = || ours[range.clone()].iter().zip(&theirs[range.clone()]);
        let equal = pairs().filter(|(a, b)| a.to_bits() == b.to_bits()).count();
        let largest = pairs()
            .map(|(a, b)| (a.to_f32() - b.to_f32()).abs())
            .fold(0.0, f32::max);
        println!(
            "level {level} {w}x{h}: {:.3} % equal, at most {largest} apart",
            100.0 * equal as f64 / range.len() as f64
        );
        offset = range.end;
        (w, h) = (w.div_ceil(2), h.div_ceil(2));
    }
    Ok(())
}
