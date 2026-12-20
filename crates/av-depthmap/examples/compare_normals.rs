//! Compares the normal map kernel with upstream's `depthMapFiltering --computeNormalMaps`.
//!
//! `cargo run --release -p av-depthmap --example compare_normals -- <folder>`, where the folder
//! holds upstream's `<viewId>_depthMap.exr` and `<viewId>_normalMap.exr`.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use av_depthmap::{Camera, Float3, normal_map};
use cubecl::Device;
use cubecl::metal::MetalDevice;
use exr::prelude::*;

/// An EXR image's channels, interleaved in the order `names`, with its attributes.
fn read(
    path: &Path,
    names: &[&str],
) -> Result<(u32, u32, Vec<f32>, LayerAttributes, ImageAttributes)> {
    let image = read_all_flat_layers_from_file(path).with_context(|| path.display().to_string())?;
    let layer = &image.layer_data[0];
    let (width, height) = (layer.size.width(), layer.size.height());
    let mut pixels = vec![0.0; width * height * names.len()];
    for (k, name) in names.iter().enumerate() {
        let channel = layer
            .channel_data
            .list
            .iter()
            .find(|channel| channel.name.to_string() == *name)
            .with_context(|| format!("no channel {name}"))?;
        for (i, value) in channel.sample_data.values_as_f32().enumerate() {
            pixels[i * names.len() + k] = value;
        }
    }
    Ok((
        width as u32,
        height as u32,
        pixels,
        layer.attributes.clone(),
        image.attributes,
    ))
}

/// A matrix or vector of doubles in the header.
fn attribute(layer: &LayerAttributes, image: &ImageAttributes, name: &str) -> Result<Vec<f64>> {
    let key = Text::from(name);
    let value = layer
        .other
        .get(&key)
        .or_else(|| image.other.get(&key))
        .with_context(|| format!("no {name}"))?;
    Ok(match value {
        AttributeValue::Custom { bytes, .. } => bytes
            .as_chunks::<8>()
            .0
            .iter()
            .map(|b| f64::from_le_bytes(*b))
            .collect(),
        other => bail!("{name} is {other:?}"),
    })
}

fn main() -> Result<()> {
    let folder = std::env::args()
        .nth(1)
        .context("usage: compare_normals <folder>")?;
    let folder = Path::new(&folder);
    let client = Device::metal(MetalDevice::default())?.client();

    let mut views: Vec<String> = std::fs::read_dir(folder)?
        .filter_map(|entry| {
            entry
                .ok()?
                .file_name()
                .into_string()
                .ok()?
                .strip_suffix("_depthMap.exr")
                .map(str::to_owned)
        })
        .collect();
    views.sort();
    ensure!(!views.is_empty(), "no depth maps in {}", folder.display());

    let mut angles = Vec::new();
    let mut only_one = 0usize;
    for view in &views {
        let (width, height, depth, layer, image) =
            read(&folder.join(format!("{view}_depthMap.exr")), &["Y"])?;
        let inverse = attribute(&layer, &image, "AliceVision:iCamArr")?;
        let centre = attribute(&layer, &image, "AliceVision:CArr")?;
        ensure!(inverse.len() == 9 && centre.len() == 3, "unexpected camera");
        // The header holds the matrix row by row.
        let column = |c: usize| Float3 {
            x: inverse[c] as f32,
            y: inverse[3 + c] as f32,
            z: inverse[6 + c] as f32,
        };
        let camera = Camera {
            inverse_x: column(0),
            inverse_y: column(1),
            inverse_z: column(2),
            centre: Float3 {
                x: centre[0] as f32,
                y: centre[1] as f32,
                z: centre[2] as f32,
            },
            ..Camera::default()
        };

        let start = Instant::now();
        let ours = normal_map(&client, camera, &depth, width, height);
        println!(
            "{view}: {width}x{height} in {:.1} ms",
            start.elapsed().as_secs_f64() * 1e3
        );

        let (_, _, theirs, ..) = read(
            &folder.join(format!("{view}_normalMap.exr")),
            &["R", "G", "B"],
        )?;
        for (a, b) in ours
            .as_chunks::<3>()
            .0
            .iter()
            .zip(theirs.as_chunks::<3>().0)
        {
            let has = |n: &[f32; 3]| *n != [-1.0, -1.0, -1.0];
            match (has(a), has(b)) {
                (true, true) => {
                    let a: [f64; 3] = std::array::from_fn(|i| f64::from(a[i]));
                    let b: [f64; 3] = std::array::from_fn(|i| f64::from(b[i]));
                    let dot: f64 = (0..3).map(|i| a[i] * b[i]).sum();
                    let cross = [
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                    ];
                    angles.push(
                        cross
                            .iter()
                            .map(|x| x * x)
                            .sum::<f64>()
                            .sqrt()
                            .atan2(dot)
                            .to_degrees(),
                    );
                }
                (false, false) => {}
                _ => only_one += 1,
            }
        }
    }
    ensure!(!angles.is_empty(), "no normals to compare");
    angles.sort_by(f64::total_cmp);
    let share = |limit: f64| {
        angles.iter().filter(|&&a| a > limit).count() as f64 / angles.len() as f64 * 100.0
    };
    println!(
        "{} normals; in only one of the two: {only_one}",
        angles.len()
    );
    println!(
        "degrees apart: median {:.4}, 99 % {:.4}, largest {:.2}; over 0.1: {:.4} %, over 1: {:.4} %",
        angles[angles.len() / 2],
        angles[angles.len() * 99 / 100],
        angles[angles.len() - 1],
        share(0.1),
        share(1.0),
    );
    Ok(())
}
