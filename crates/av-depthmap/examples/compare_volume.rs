//! Compares the similarity volume kernel with upstream's, from the values a baseline
//! `depthMapEstimation` writes with `ALICEVISION_SGM_DUMP=<folder>`.
//!
//! `cargo run --release -p av-depthmap --example compare_volume -- <folder>`

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use av_depthmap::{Camera, Float3, Pyramid, SimilaritySettings, SimilarityVolume, View};
use cubecl::Device;
use cubecl::metal::MetalDevice;

/// A half float, as upstream's images hold them.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from(bits >> 10 & 31);
    let mantissa = f32::from(bits & 1023);
    sign * match exponent {
        0 => mantissa * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1024.0 + mantissa) * 2f32.powi(exponent - 25),
    }
}

fn floats(path: &Path) -> Result<Vec<f32>> {
    let bytes = std::fs::read(path).with_context(|| path.display().to_string())?;
    Ok(bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect())
}

fn camera(path: &Path) -> Result<Camera> {
    let v = floats(path)?;
    let column = |i: usize| Float3 {
        x: v[i],
        y: v[i + 1],
        z: v[i + 2],
    };
    Ok(Camera {
        projection_x: column(0),
        projection_y: column(3),
        projection_z: column(6),
        projection_w: column(9),
        inverse_x: column(12),
        inverse_y: column(15),
        inverse_z: column(18),
        centre: column(21),
        forward: column(24),
    })
}

fn main() -> Result<()> {
    let folder = std::env::args()
        .nth(1)
        .context("usage: compare_volume <folder>")?;
    let folder = Path::new(&folder);
    let text = std::fs::read_to_string(folder.join("volume.txt"))?;
    let lines: HashMap<&str, Vec<&str>> = text
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(key, values)| (key, values.split(' ').collect()))
        .collect();
    let number = |key: &str, i: usize| -> Result<f32> {
        Ok(lines.get(key).with_context(|| format!("no {key}"))?[i].parse()?)
    };
    let whole = |key: &str, i: usize| -> Result<usize> { Ok(number(key, i)? as usize) };

    let client = Device::metal(MetalDevice::default())?.client();
    let pyramid = |name: &str, width: usize, height: usize| -> Result<Pyramid> {
        let bytes = std::fs::read(folder.join(format!("{name}.mipmap")))?;
        let pixels: Vec<f32> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| half(u16::from_le_bytes(*b)))
            .collect();
        Ok(Pyramid::new(&client, &pixels, width as u32, height as u32))
    };

    let (width, height, planes) = (whole("width", 0)?, whole("height", 0)?, whole("depths", 0)?);
    let settings = SimilaritySettings {
        downscale: 1 << whole("mipmap_level", 0)?,
        step: whole("step", 0)? as u32,
        half_window: whole("wsh", 0)? as u32,
        gamma_c: number("gamma_c", 0)?,
        gamma_p: number("gamma_p", 0)?,
        consistent_scale: whole("consistent_scale", 0)? != 0,
        origin: (whole("roi_x", 0)? as u32, whole("roi_y", 0)? as u32),
    };
    let rc_camera = camera(&folder.join("rc.camera"))?;
    let rc_pyramid = pyramid("rc", whole("rc_base", 0)?, whole("rc_base", 1)?)?;
    let mut others = Vec::new();
    while lines.contains_key(format!("tc{}", others.len()).as_str()) {
        let name = format!("tc{}", others.len());
        others.push((
            camera(&folder.join(format!("{name}.camera")))?,
            pyramid(&name, whole(&name, 4)?, whole(&name, 5)?)?,
            whole(&name, 0)?..whole(&name, 1)?,
        ));
    }

    // The first dispatch compiles the kernel; time it apart.
    let depths = floats(&folder.join("depths.f32"))?;
    let rc = View {
        camera: rc_camera,
        pyramid: &rc_pyramid,
    };
    let start = Instant::now();
    let mut warm = SimilarityVolume::new(&client, (width as u32, height as u32), &depths[..1]);
    warm.add(
        &client,
        &settings,
        rc,
        View {
            camera: others[0].0,
            pyramid: &others[0].1,
        },
        0..1,
    );
    warm.read(&client);
    println!(
        "first plane, with compilation: {:.2} s",
        start.elapsed().as_secs_f64()
    );

    let start = Instant::now();
    let mut volume = SimilarityVolume::new(&client, (width as u32, height as u32), &depths);
    for (camera, pyramid, range) in &others {
        volume.add(
            &client,
            &settings,
            rc,
            View {
                camera: *camera,
                pyramid,
            },
            range.clone(),
        );
    }
    let (best, second) = volume.read(&client);
    println!(
        "{width}x{height}x{planes}, {} other views: {:.2} s",
        others.len(),
        start.elapsed().as_secs_f64()
    );

    // Upstream's buffers are larger than the volume, and depth varies fastest in them.
    let (units_y, units_z) = (whole("volume_units", 1)?, whole("volume_units", 2)?);
    for (name, ours) in [("best", &best), ("second", &second)] {
        let theirs = std::fs::read(folder.join(format!("{name}.u8")))?;
        let mut counts = [0usize; 5]; // equal, 1, 2..10, more, invalid in only one
        let mut valid = 0usize;
        for z in 0..planes {
            for y in 0..height {
                for x in 0..width {
                    let a = ours[(z * height + y) * width + x];
                    let b = theirs[(x * units_y + y) * units_z + z];
                    if a == 255 && b == 255 {
                        continue;
                    }
                    valid += 1;
                    let bin = if a == 255 || b == 255 {
                        4
                    } else {
                        match a.abs_diff(b) {
                            0 => 0,
                            1 => 1,
                            2..=10 => 2,
                            _ => 3,
                        }
                    };
                    counts[bin] += 1;
                }
            }
        }
        let share = |i: usize| counts[i] as f64 / valid as f64 * 100.0;
        println!(
            "{name}: {valid} values; equal {:.3} %, off by 1 {:.3} %, by 2..10 {:.3} %, by more {:.3} %, in only one {:.4} %",
            share(0),
            share(1),
            share(2),
            share(3),
            share(4)
        );
    }
    Ok(())
}
