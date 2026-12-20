//! Compares the similarity volume kernel with upstream's, from the values a baseline
//! `depthMapEstimation` writes with `ALICEVISION_SGM_DUMP=<folder>`.
//!
//! `cargo run --release -p av-depthmap --example compare_volume -- <folder>`

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use av_depthmap::{
    Camera, DepthMap, Float3, OptimizeSettings, Pyramid, RetrieveSettings, SimilaritySettings,
    SimilarityVolume, View,
};
use cubecl::Device;
use cubecl::metal::MetalDevice;
use half::f16;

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
        let pixels: Vec<f16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f16::from_le_bytes(*b))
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
    let size = (width as u32, height as u32);
    let mut warm = SimilarityVolume::new(&client, size, &depths[..1]);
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
    let mut volume = SimilarityVolume::new(&client, size, &depths);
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
    let upstream = |name: &str| -> Result<Vec<u8>> {
        let all = std::fs::read(folder.join(format!("{name}.u8")))?;
        let mut values = vec![0; width * height * planes];
        for z in 0..planes {
            for y in 0..height {
                for x in 0..width {
                    values[(z * height + y) * width + x] = all[(x * units_y + y) * units_z + z];
                }
            }
        }
        Ok(values)
    };
    let their_best = upstream("best")?;
    let their_second = upstream("second")?;
    compare("best", &best, &their_best);
    compare("second", &second, &their_second);

    let Ok(text) = std::fs::read_to_string(folder.join("optimize.txt")) else {
        return Ok(());
    };
    let value = |text: &str, key: &str| -> Result<f32> {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .context("no key")?;
        Ok(line.trim().parse()?)
    };
    let optimize = OptimizeSettings {
        p1: value(&text, "p1")?,
        p2: value(&text, "p2")?,
    };
    let theirs = upstream("optimized")?;

    // Upstream's depth maps, where its dump has them.
    let retrieval = match std::fs::read_to_string(folder.join("retrieve.txt")) {
        Ok(text) => {
            let settings = RetrieveSettings {
                max_similarity: value(&text, "max_similarity")?,
                thickness_inflate: value(&text, "thickness_inflate")?,
            };
            let stride = text
                .lines()
                .find_map(|line| line.strip_prefix("map_units "))
                .and_then(|units| units.split(' ').next())
                .context("no map units")?
                .parse::<usize>()?;
            // Two values per pixel, in a buffer as large as the largest tile.
            let map = |name: &str| -> Result<[Vec<f32>; 2]> {
                let all = floats(&folder.join(name))?;
                Ok([0, 1].map(|k| {
                    (0..height)
                        .flat_map(|y| (0..width).map(move |x| (y * stride + x) * 2 + k))
                        .map(|at| all[at])
                        .collect()
                }))
            };
            let [depth, thickness] = map("depth_thickness.f32x2")?;
            let [_, similarity] = map("depth_sim.f32x2")?;
            let theirs = DepthMap {
                depth,
                thickness,
                similarity,
            };
            Some((settings, camera(&folder.join("rc1.camera"))?, theirs))
        }
        Err(_) => None,
    };

    let start = Instant::now();
    volume.optimize(&client, &settings, &optimize, &rc_pyramid);
    let (ours, _) = volume.read(&client);
    println!("optimisation: {:.2} s", start.elapsed().as_secs_f64());
    compare("optimised, from our volume", &ours, &theirs);
    best_planes(&ours, &theirs, width * height);
    if let Some((retrieve, camera, map)) = &retrieval {
        let start = Instant::now();
        let ours = volume.best_depths(&client, &settings, retrieve, camera);
        println!("retrieval: {:.3} s", start.elapsed().as_secs_f64());
        compare_maps("depth map, all ours", &ours, map);
    }

    // The optimisation alone: from upstream's volume.
    volume.set(&client, &their_best, &their_second);
    let start = Instant::now();
    volume.optimize(&client, &settings, &optimize, &rc_pyramid);
    let (alone, _) = volume.read(&client);
    println!(
        "optimisation again, compiled: {:.2} s",
        start.elapsed().as_secs_f64()
    );
    compare("optimised, from upstream's volume", &alone, &theirs);
    best_planes(&alone, &theirs, width * height);

    // The retrieval alone: from upstream's optimised volume.
    if let Some((retrieve, camera, map)) = &retrieval {
        volume.set(&client, &theirs, &their_second);
        let ours = volume.best_depths(&client, &settings, retrieve, camera);
        compare_maps("depth map, from upstream's optimised volume", &ours, map);
    }
    Ok(())
}

/// How many values agree, among those either side has.
fn compare(name: &str, ours: &[u8], theirs: &[u8]) {
    let mut counts = [0usize; 5]; // equal, 1, 2..10, more, invalid in only one
    let mut largest = 0;
    let mut valid = 0usize;
    for (&a, &b) in ours.iter().zip(theirs) {
        if a == 255 && b == 255 {
            continue;
        }
        valid += 1;
        let bin = if a == 255 || b == 255 {
            4
        } else {
            largest = largest.max(a.abs_diff(b));
            match a.abs_diff(b) {
                0 => 0,
                1 => 1,
                2..=10 => 2,
                _ => 3,
            }
        };
        counts[bin] += 1;
    }
    let share = |i: usize| counts[i] as f64 / valid as f64 * 100.0;
    println!(
        "{name}: {valid} values; equal {:.3} %, off by 1 {:.3} %, by 2..10 {:.3} %, by more {:.4} % (at most {largest}), in only one {:.4} %",
        share(0),
        share(1),
        share(2),
        share(3),
        share(4)
    );
}

/// The plane with the lowest value at each pixel, which is what the depth comes from.
fn best_planes(ours: &[u8], theirs: &[u8], pixels: usize) {
    let lowest = |volume: &[u8], at: usize| {
        (0..volume.len() / pixels)
            .map(|z| (volume[z * pixels + at], z))
            .min()
            .unwrap_or((255, 0))
    };
    let (mut both, mut same, mut near) = (0usize, 0usize, 0usize);
    for at in 0..pixels {
        let (a, b) = (lowest(ours, at), lowest(theirs, at));
        if a.0 == 255 || b.0 == 255 {
            continue;
        }
        both += 1;
        same += usize::from(a.1 == b.1);
        near += usize::from(a.1.abs_diff(b.1) <= 1);
    }
    println!(
        "  best plane of {both} pixels: same {:.2} %, within one {:.2} %",
        same as f64 / both as f64 * 100.0,
        near as f64 / both as f64 * 100.0
    );
}

/// How close two depth maps are, over the pixels either gives a depth.
fn compare_maps(name: &str, ours: &DepthMap, theirs: &DepthMap) {
    let channels = [
        ("depth", &ours.depth, &theirs.depth),
        ("thickness", &ours.thickness, &theirs.thickness),
        ("similarity", &ours.similarity, &theirs.similarity),
    ];
    let only_one = ours
        .depth
        .iter()
        .zip(&theirs.depth)
        .filter(|&(&a, &b)| (a > 0.0) != (b > 0.0))
        .count();
    for (channel, a, b) in channels {
        let pairs: Vec<(f32, f32)> = (0..a.len())
            .filter(|&i| ours.depth[i] > 0.0 && theirs.depth[i] > 0.0)
            .map(|i| (a[i], b[i]))
            .collect();
        // Similarities lie around zero, so their differences are not relative.
        let apart = |&(a, b): &(f32, f32)| {
            if channel == "similarity" {
                (a - b).abs()
            } else {
                ((a - b) / b).abs()
            }
        };
        let share = |limit: f32| {
            pairs.iter().filter(|p| apart(p) > limit).count() as f64 / pairs.len() as f64 * 100.0
        };
        println!(
            "{name}, {channel}: {} pixels; equal {:.2} %, over 1e-5 apart {:.3} %, over 0.1 % {:.3} %, over 1 % {:.3} % (at most {:.2e})",
            pairs.len(),
            100.0
                - pairs.iter().filter(|(a, b)| a != b).count() as f64 / pairs.len() as f64 * 100.0,
            share(1e-5),
            share(1e-3),
            share(1e-2),
            pairs.iter().map(apart).fold(0.0f32, f32::max),
        );
    }
    println!("{name}: a depth in only one of the two on {only_one} pixels");
}
