//! `aliceVision_panoramaMerging`: puts the parts of `panoramaCompositing` together.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_image::{Packing, StripReader, StripWriter, exr_attributes, read_spec};
use av_panorama::finish::{Part, assemble};
use av_panorama::raster::Region;
use clap::{ArgMatches, Command};

use super::storage::StorageType;
use super::warped::{self, Place, get, path_argument, text};

fn command() -> Command {
    Command::new("aliceVision_panoramaMerging")
        .about(
            "Merges all the image tiles created by the PanoramaCompositing.\n\
             AliceVision panoramaMerging",
        )
        .next_help_heading("Required parameters")
        .arg(path_argument("input", Some('i')).help("SfMData file of panoramaSeams."))
        .arg(
            path_argument("compositingFolder", Some('w'))
                .help("Folder with the parts of the panorama."),
        )
        .arg(path_argument("outputPanorama", Some('o')).help("Panorama to write, an EXR file."))
        .next_help_heading("Optional parameters")
        .arg(warped::storage_argument())
        .arg(
            av_cli::boolean("useTiling", true)
                .short('n')
                .help("Whether the panorama was composed in parts."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match merge(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn merge(arguments: &ArgMatches) -> anyhow::Result<()> {
    let sfm = warped::load(text(arguments, "input"))?;
    let folder = Path::new(text(arguments, "compositingFolder"));
    let output = Path::new(text(arguments, "outputPanorama"));
    ensure!(
        output
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exr")),
        "the panorama can only be written as an EXR file, not as '{}'",
        output.display()
    );
    let storage: StorageType = get(arguments, "storageDataType");
    warped::start_threads(arguments, 0)?;

    let paths: Vec<PathBuf> = if get(arguments, "useTiling") {
        let views = warped::views(&sfm)?;
        let names = views.iter().map(|(_, name)| warped::file(folder, name, ""));
        names.collect()
    } else {
        vec![warped::file(folder, "panorama", "")]
    };
    let mut panorama = None;
    let mut parts = Vec::new();
    for path in &paths {
        let place = Place::read(path)?;
        ensure!(
            *panorama.get_or_insert(place.panorama) == place.panorama,
            "'{}' is of another panorama than the rest",
            path.display()
        );
        parts.push(Part {
            region: place.region,
            image: StripReader::open(path)?,
        });
    }
    let panorama = panorama.context("the scene has no images with a camera")?;
    tracing::info!(
        "{} parts of a panorama of {}x{}",
        parts.len(),
        panorama.0,
        panorama.1
    );

    let mut attributes = exr_attributes(&read_spec(&paths[0])?.metadata);
    let region = Region {
        left: 0,
        top: 0,
        width: panorama.0 as i64,
        height: panorama.1 as i64,
    };
    Place { region, panorama }.add_to(&mut attributes);
    // Rows on their own are quick to read again.
    let kept = storage.in_strips();
    let mut writer = StripWriter::create(output, panorama, kept, Packing::Zips, &attributes);
    let progress = av_cli::progress();
    progress.set_total(panorama.1 as u64);
    assemble(&parts, panorama, |mut rows| {
        storage.prepare(rows.as_flattened_mut());
        progress.add((rows.len() / panorama.0) as u64);
        writer.write(rows)
    })?;
    writer.finish()?;
    Ok(())
}
