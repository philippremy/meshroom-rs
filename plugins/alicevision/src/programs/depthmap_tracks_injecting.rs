//! `aliceVision_depthmapTracksInjecting`: gives the observations of tracks the depths that depth
//! maps have there.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_core::IndexT;
use av_matching::tracks::{self, StoredTracks};
use clap::{Arg, ArgMatches, Command};
use rayon::prelude::*;

fn command() -> Command {
    let required = |name: &'static str, help: &'static str| {
        Arg::new(name).long(name).required(true).help(help)
    };
    Command::new("aliceVision_depthmapTracksInjecting")
        .about("AliceVision DepthMapTracksInjecting")
        .next_help_heading("Required parameters")
        .arg(required("input", "SfMData file.").short('i'))
        .arg(required("tracksFilename", "Tracks input file."))
        .arg(required("output", "Tracks output file.").short('o'))
        .arg(required(
            "depthSource",
            "Folder of the depth maps, depth_<image>.exr: the distance along the camera's axis.",
        ))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(inject(&matches))
}

/// The depth at a position in an image of this size. `None` outside of the map and where it has
/// none.
fn depth_at(map: &av_image::Map, size: (u64, u64), position: [f64; 2]) -> Option<f64> {
    let index = |position: f64, size: u64, count: usize| {
        let i = (position * count as f64 / size as f64).floor();
        (i >= 0.0 && i < count as f64).then_some(i as usize)
    };
    let x = index(position[0], size.0, map.width)?;
    let y = index(position[1], size.1, map.height)?;
    let depth = f64::from(map.values[y * map.width + x]);
    (depth.is_finite() && depth > 0.0).then_some(depth)
}

fn inject(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| {
        let value = arguments.get_one::<String>(name);
        value.expect("is required").as_str()
    };
    let [reading, injecting, writing] = av_cli::progress().steps([
        ("Read the tracks", 2.0),
        ("Look up the depths", 2.0),
        ("Write the tracks", 2.0),
    ]);
    reading.start();
    let input = text("input");
    let sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    let file = text("tracksFilename");
    let mut all: StoredTracks = tracks::load(Path::new(file))
        .with_context(|| format!("cannot read the tracks file '{file}'"))?;
    let per_view = tracks::per_view(&all);
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let folder = Path::new(text("depthSource"));
    let views: Vec<_> = (sfm.views.iter())
        .filter_map(|(&id, view)| Some((id, view, per_view.get(&id)?)))
        .collect();
    reading.then(&injecting);
    injecting.set_total(views.len() as u64);
    /// The depths of a view's tracks, by their numbers.
    type Found = Vec<(usize, f64)>;
    let found: Vec<Option<(IndexT, Found)>> = (views.par_iter())
        .map(|&(id, view, numbers)| {
            let stem = Path::new(&view.image.path).file_stem().unwrap_or_default();
            let path = folder.join(format!("depth_{}.exr", stem.to_string_lossy()));
            let map = path.exists().then(|| av_image::read_exr_map(&path));
            injecting.add(1);
            let Some(map) = map.transpose()? else {
                tracing::warn!("there is no depth map '{}'", path.display());
                return Ok(None);
            };
            let size = (view.image.width, view.image.height);
            let depths: Found = (numbers.iter())
                .filter_map(|&number| {
                    let position = all[&number].observation(id)?.coords;
                    Some((number, depth_at(&map, size, position)?))
                })
                .collect();
            tracing::info!(
                "'{}': {} of {} tracks have a depth",
                path.display(),
                depths.len(),
                numbers.len()
            );
            Ok(Some((id, depths)))
        })
        .collect::<Result<_, av_image::Error>>()?;
    if !views.is_empty() && found.iter().all(Option::is_none) {
        bail!(
            "the folder '{}' has no depth map of any of the images",
            folder.display()
        );
    }
    for (view, depths) in found.into_iter().flatten() {
        for (number, depth) in depths {
            let track = all.get_mut(&number).expect("was just looked up");
            if let Some((_, o)) = track.observations.iter_mut().find(|(v, _)| *v == view) {
                o.depth = depth;
            }
        }
    }

    injecting.then(&writing);
    let output = text("output");
    tracks::save_stored(&all, Path::new(output))
        .with_context(|| format!("cannot write the tracks file '{output}'"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depths_are_looked_up_in_smaller_maps() {
        let map = av_image::Map {
            width: 2,
            height: 2,
            values: vec![1.0, 2.0, f32::INFINITY, 0.0],
        };
        let at = |x, y| depth_at(&map, (200, 100), [x, y]);
        assert_eq!(at(99.9, 49.9), Some(1.0));
        assert_eq!(at(100.0, 0.0), Some(2.0));
        assert_eq!(at(0.0, 50.0), None);
        assert_eq!(at(150.0, 75.0), None);
        assert_eq!(at(200.0, 0.0), None);
        assert_eq!(at(-0.1, 0.0), None);
    }
}
