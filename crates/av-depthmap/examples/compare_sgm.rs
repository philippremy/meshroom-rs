//! Semi-global matching from a scene and its images alone, against upstream's: the cameras, the
//! choice of views, the depth list, the image pyramids and the depth map.
//!
//! `compare_sgm <scene> <images folder> <dump folder> <view id> [depth.raw]`
//!
//! The last argument names a file to write our depth map to, in `f32`, row by row.
//!
//! The dump is written by a baseline `depthMapEstimation` with `ALICEVISION_SGM_DUMP`, run with
//! `--downscale 8 --maxTCams 5`.

use std::collections::HashMap;
use std::path::Path;
use std::time::Instant;

use anyhow::{Context, Result};
use av_depthmap::{
    Camera, DepthListSettings, DepthMap, Float3, OptimizeSettings, Pyramid, RetrieveSettings,
    SimilaritySettings, SimilarityVolume, View, depth_list,
};
use av_mesh::{Cameras, Region, ViewAngles, nearest_cameras, nearest_cameras_in_image};
use cubecl::Device;
use cubecl::metal::MetalDevice;
use half::f16;

mod common;
use common::{camera, compare_maps, floats};

const DOWNSCALE: u32 = 8;
const MAX_VIEWS: usize = 5;

fn values(camera: &Camera) -> [f32; 27] {
    let columns: [Float3; 9] = [
        camera.projection_x,
        camera.projection_y,
        camera.projection_z,
        camera.projection_w,
        camera.inverse_x,
        camera.inverse_y,
        camera.inverse_z,
        camera.centre,
        camera.forward,
    ];
    std::array::from_fn(|i| {
        let c = columns[i / 3];
        [c.x, c.y, c.z][i % 3]
    })
}

/// The number of equal values and the largest relative difference.
fn apart(ours: &Camera, theirs: &Camera) -> (usize, f32) {
    let (a, b) = (values(ours), values(theirs));
    let equal = a.iter().zip(&b).filter(|(a, b)| a == b).count();
    let largest = a
        .iter()
        .zip(&b)
        .map(|(a, b)| (a - b).abs() / b.abs().max(1.0))
        .fold(0.0, f32::max);
    (equal, largest)
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [scene, images, folder, view, ..] = &args[..] else {
        anyhow::bail!("usage: compare_sgm <scene> <images folder> <dump folder> <view id>");
    };
    let folder = Path::new(folder);
    let start = Instant::now();
    let sfm = av_sfmdata::load(Path::new(scene))?;
    let cameras = Cameras::load(&sfm, Some(Path::new(images)), DOWNSCALE)?;
    let rc = cameras.of_view(view.parse()?).context("no camera")?;
    println!("scene and cameras: {:.2} s", start.elapsed().as_secs_f64());

    let start = Instant::now();
    let angles = ViewAngles::default();
    let candidates = nearest_cameras(&cameras, &sfm, rc, angles, MAX_VIEWS);
    let tcs = nearest_cameras_in_image(
        &cameras,
        &sfm,
        rc,
        Region::whole(cameras.cameras[rc].width, cameras.cameras[rc].height),
        &candidates,
        MAX_VIEWS,
    );
    let selected = start.elapsed();
    let start = Instant::now();
    let settings = DepthListSettings::default();
    let list = depth_list(&cameras, &sfm, rc, &tcs, &settings).context("no depths")?;
    println!(
        "choice of views: {:.3} s, depth list: {:.3} s",
        selected.as_secs_f64(),
        start.elapsed().as_secs_f64()
    );

    let text = std::fs::read_to_string(folder.join("volume.txt"))?;
    let lines: HashMap<&str, Vec<&str>> = text
        .lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(key, values)| (key, values.split(' ').collect()))
        .collect();
    let number = |key: &str, i: usize| -> Result<f32> {
        Ok(lines.get(key).with_context(|| format!("no {key}"))?[i].parse()?)
    };
    let whole = |key: &str, i: usize| -> Result<u32> { Ok(number(key, i)? as u32) };
    let at = |index: usize, downscale: u32| {
        Camera::at_downscale(&cameras.cameras[index], downscale).context("camera")
    };

    let (equal, largest) = apart(
        &at(rc, settings.scale)?,
        &camera(&folder.join("rc.camera"))?,
    );
    println!("reference camera: {equal} of 27 values equal, at most {largest:.1e} apart");
    // Views that score the same come in no fixed order upstream, so theirs are found by camera.
    let mut theirs_of = Vec::new();
    for &(tc, ref range) in &list.views {
        let ours = at(tc, settings.scale)?;
        let mut closest = (f32::INFINITY, 0, 0);
        for i in 0..list.views.len() {
            let theirs = camera(&folder.join(format!("tc{i}.camera")))?;
            let (equal, largest) = apart(&ours, &theirs);
            if largest < closest.0 {
                closest = (largest, equal, i);
            }
        }
        let (largest, equal, i) = closest;
        let name = format!("tc{i}");
        println!(
            "view {}: upstream's {name}, {equal} of 27 values equal, at most {largest:.1e} apart; depths {}..{}, upstream's {}..{}",
            cameras.cameras[tc].view,
            range.start,
            range.end,
            whole(&name, 0)?,
            whole(&name, 1)?
        );
        theirs_of.push(name);
    }
    let their_depths = floats(&folder.join("depths.f32"))?;
    let equal = list
        .depths
        .iter()
        .zip(&their_depths)
        .filter(|(a, b)| a == b)
        .count();
    let largest = list
        .depths
        .iter()
        .zip(&their_depths)
        .map(|(a, b)| ((a - b) / b).abs())
        .fold(0.0, f32::max);
    println!(
        "depths: {} (upstream {}), {equal} equal, at most {largest:.1e} apart",
        list.depths.len(),
        their_depths.len()
    );

    let client = Device::metal(MetalDevice::default())?.client();
    let start = Instant::now();
    let pyramid = |index: usize| -> Result<Pyramid> {
        let linear = av_image::read_linear(&cameras.cameras[index].path)?;
        let (pixels, width, height) = av_depthmap::downscale(
            &client,
            &linear.pixels,
            linear.width,
            linear.height,
            DOWNSCALE as usize,
        );
        Ok(Pyramid::build(
            &client,
            &pixels,
            width as u32,
            height as u32,
            8,
        ))
    };
    let rc_pyramid = pyramid(rc)?;
    let others = list
        .views
        .iter()
        .map(|&(tc, ref range)| Ok((at(tc, settings.scale)?, pyramid(tc)?, range.clone())))
        .collect::<Result<Vec<_>>>()?;
    println!(
        "{} image pyramids: {:.2} s",
        others.len() + 1,
        start.elapsed().as_secs_f64()
    );
    for (i, (name, ours)) in std::iter::once(("rc".to_owned(), &rc_pyramid))
        .chain(theirs_of.iter().cloned().zip(others.iter().map(|o| &o.1)))
        .enumerate()
    {
        let theirs = std::fs::read(folder.join(format!("{name}.mipmap")))?;
        let ours = ours.read(&client);
        let equal = ours
            .iter()
            .zip(theirs.as_chunks::<2>().0)
            .filter(|(a, b)| a.to_bits() == f16::from_le_bytes(**b).to_bits())
            .count();
        if i == 0 || equal != ours.len() {
            println!("pyramid {name}: {equal} of {} values equal", ours.len());
        }
    }

    // Semi-global matching, with the settings upstream ran with.
    let text = |file: &str| std::fs::read_to_string(folder.join(file));
    let value = |text: &str, key: &str| -> Result<f32> {
        let line = text
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .context("no key")?;
        Ok(line.trim().parse()?)
    };
    let step = whole("step", 0)?;
    let similarity = SimilaritySettings {
        downscale: settings.scale,
        step,
        half_window: whole("wsh", 0)?,
        gamma_c: number("gamma_c", 0)?,
        gamma_p: number("gamma_p", 0)?,
        consistent_scale: false,
        origin: (0, 0),
    };
    let optimize_text = text("optimize.txt")?;
    let optimize = OptimizeSettings {
        p1: value(&optimize_text, "p1")?,
        p2: value(&optimize_text, "p2")?,
    };
    let retrieve_text = text("retrieve.txt")?;
    let retrieve = RetrieveSettings {
        max_similarity: value(&retrieve_text, "max_similarity")?,
        thickness_inflate: value(&retrieve_text, "thickness_inflate")?,
    };
    let reference = &cameras.cameras[rc];
    let size = (
        reference.width.div_ceil(settings.scale * step),
        reference.height.div_ceil(settings.scale * step),
    );

    let start = Instant::now();
    let rc_view = View {
        camera: at(rc, settings.scale)?,
        pyramid: &rc_pyramid,
    };
    let mut volume = SimilarityVolume::new(&client, size, &list.depths);
    for (camera, pyramid, range) in &others {
        let other = View {
            camera: *camera,
            pyramid,
        };
        volume.add(
            &client,
            &similarity,
            rc_view,
            other,
            range.start as usize..range.end as usize,
        );
    }
    volume.optimize(&client, &similarity, &optimize, &rc_pyramid);
    let ours = volume.best_depths(&client, &similarity, &retrieve, &at(rc, 1)?);
    println!(
        "volume, optimisation and depth map, with compilation: {:.2} s",
        start.elapsed().as_secs_f64()
    );

    let (width, height) = (size.0 as usize, size.1 as usize);
    let stride: usize = retrieve_text
        .lines()
        .find_map(|line| line.strip_prefix("map_units "))
        .and_then(|units| units.split(' ').next())
        .context("no map units")?
        .parse()?;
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
    compare_maps("depth map", &ours, &theirs);
    if let Some(path) = args.get(4) {
        let bytes: Vec<u8> = ours.depth.iter().flat_map(|d| d.to_le_bytes()).collect();
        std::fs::write(path, bytes)?;
    }
    Ok(())
}
