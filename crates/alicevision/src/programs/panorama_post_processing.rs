//! `aliceVision_panoramaPostProcessing`: the finished panorama: without holes, in the color
//! space asked for, with smaller versions and a preview.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::ensure;
use av_image::{
    Attribute, ColorConfig, Packing, StripReader, StripWriter, color_space, exr_attributes,
    read_spec, write_rgb8,
};
use av_panorama::finish::finish;
use clap::{Arg, ArgMatches, Command};

use super::storage::StorageType;
use super::warped::{self, get, integer, path_argument, text};

/// The width of the preview if the one asked for does not do.
const PREVIEW: usize = 1000;

fn command() -> Command {
    Command::new("aliceVision_panoramaPostProcessing")
        .about(
            "Fills the holes of a panorama, converts its colors and makes smaller versions.\n\
             AliceVision panoramaPostProcessing",
        )
        .next_help_heading("Required parameters")
        .arg(path_argument("inputPanorama", Some('i')).help("Panorama of panoramaMerging."))
        .arg(path_argument("outputPanorama", Some('o')).help("Panorama to write, an EXR file."))
        .next_help_heading("Optional parameters")
        .arg(warped::storage_argument())
        .arg(
            Arg::new("compressionMethod")
                .long("compressionMethod")
                .value_parser([
                    "none", "auto", "rle", "zip", "zips", "piz", "pxr24", "b44", "b44a", "dwaa",
                    "dwab",
                ])
                .ignore_case(true)
                .default_value("auto")
                .help("How to compress the files. auto is zip, and so are dwaa and dwab for now."),
        )
        .arg(integer("compressionLevel", "0").help("Has no effect so far."))
        .arg(av_cli::boolean("fillHoles", false).help("Fill what no image shows."))
        .arg(av_cli::boolean("exportLevels", false).help("Write smaller versions, too."))
        .arg(integer("lastLevelMaxSize", "3840").help("Largest width of the smallest version."))
        .arg(integer("previewSize", "1000").help("Width of the preview."))
        .arg(
            Arg::new("outputColorSpace")
                .long("outputColorSpace")
                .value_parser(|name: &str| {
                    color_space(name)
                        .ok_or_else(|| "not a color space this program knows".to_owned())
                })
                .default_value("linear")
                .help("Color space of the panorama to write."),
        )
        .arg(
            Arg::new("outputPanoramaPreview")
                .long("outputPanoramaPreview")
                .short('p')
                .value_name("path")
                .default_value("")
                .help("Preview to write, a JPEG or PNG file."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    match post_process(&matches) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("{error:#}");
            ExitCode::FAILURE
        }
    }
}

fn packing(method: &str) -> Packing {
    match method {
        "none" => Packing::None,
        "rle" => Packing::Rle,
        "zips" => Packing::Zips,
        "piz" => Packing::Piz,
        "pxr24" => Packing::Pxr24,
        "b44" => Packing::B44,
        "b44a" => Packing::B44a,
        "dwaa" | "dwab" => {
            tracing::warn!("{method} compression cannot be written yet; zip is used");
            Packing::Zip
        }
        _ => Packing::Zip,
    }
}

/// How often the panorama has to be halved to be no wider than `last`.
fn smaller_versions(width: usize, last: i64) -> usize {
    (1..=8)
        .take_while(|k| width as f64 / f64::from(1 << (k - 1)) > last.max(1) as f64)
        .count()
}

fn post_process(arguments: &ArgMatches) -> anyhow::Result<()> {
    let input = Path::new(text(arguments, "inputPanorama"));
    let output = Path::new(text(arguments, "outputPanorama"));
    let is_exr = output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exr"));
    ensure!(is_exr, "the panorama can only be written as an EXR file");
    let storage: StorageType = get(arguments, "storageDataType");
    let target: &'static str = get(arguments, "outputColorSpace");
    warped::start_threads(arguments, 0)?;

    let image = StripReader::open(input)?;
    let (width, height) = (image.width, image.height);
    let metadata = read_spec(input)?.metadata;
    let source = match metadata.get("AliceVision:ColorSpace") {
        Some(name) => color_space(name).unwrap_or("linear"),
        None => "linear",
    };
    ensure!(
        source != "no_conversion",
        "the panorama is in the camera's own colors, which need its color profile (DCP); \
         these are not supported yet"
    );
    let target = if target == "no_conversion" {
        source
    } else {
        target
    };
    let mut attributes = exr_attributes(&metadata);
    let space = Attribute::Text(target.to_owned());
    attributes.insert("AliceVision:ColorSpace".to_owned(), space);

    let versions = if get(arguments, "exportLevels") {
        smaller_versions(width, get(arguments, "lastLevelMaxSize"))
    } else {
        0
    };
    let packing = packing(&text(arguments, "compressionMethod").to_lowercase());
    let mut writers = Vec::new();
    for k in 0..=versions {
        let size = (width >> k, height >> k);
        let path = if k == 0 {
            output.to_owned()
        } else {
            tracing::info!("smaller version of {}x{}", size.0, size.1);
            let stem = output.file_stem().unwrap_or_default().to_string_lossy();
            output.with_file_name(format!("{stem}_level_{}.exr", size.0))
        };
        let kept = storage.in_strips();
        writers.push(StripWriter::create(&path, size, kept, packing, &attributes));
    }

    let preview_path = text(arguments, "outputPanoramaPreview");
    let mut across = get::<i64>(arguments, "previewSize").max(0) as usize;
    if across > width || across < 2 {
        across = PREVIEW.min(width);
        tracing::info!("the preview cannot have the size asked for; it is {across} pixels wide");
    }
    let ratio = width as f64 / across as f64;
    let mut preview = Vec::with_capacity(across * (across / 2) * 3);

    let colors = ColorConfig::from_environment()?;
    let progress = av_cli::progress();
    progress.set_total(height as u64);
    let mut top = 0;
    finish(
        &image,
        get(arguments, "fillHoles"),
        versions,
        |k, mut rows| {
            let count = rows.len() / (width >> k);
            if k == 0 {
                while preview.len() < across * (across / 2) * 3 {
                    let y = (ratio * (preview.len() / (3 * across)) as f64) as usize;
                    if y >= top + count {
                        break;
                    }
                    let line = &rows[(y - top) * width..];
                    for x in 0..across {
                        preview.extend_from_slice(&line[(ratio * x as f64) as usize][..3]);
                    }
                }
                top += count;
                progress.set(top.min(height) as u64);
            }
            if source != target {
                colors.convert(input, source, target, width >> k, count, &mut rows)?;
            }
            storage.prepare(rows.as_flattened_mut());
            writers[k].write(rows)
        },
    )?;
    for writer in writers {
        writer.finish()?;
    }

    if !preview_path.is_empty() {
        let size = (across, across / 2);
        preview.resize(size.0 * size.1 * 3, 0.0);
        if source != "srgb" {
            colors.convert_rgb(input, source, "sRGB", size.0, size.1, &mut preview)?;
        }
        write_rgb8(Path::new(preview_path), size, &preview)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_halved_until_small_enough() {
        for (width, last, count) in [(10000, 3840, 2), (3840, 3840, 0), (7680, 3840, 1)] {
            assert_eq!(smaller_versions(width, last), count);
        }
        assert_eq!(smaller_versions(100_000, 1), 8);
    }
}
