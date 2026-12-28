//! `aliceVision_sfmTransfer`: gives a scene the cameras and points that another has for the
//! same views.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_sfm::transfer;
use av_sfmdata::{Parts, SfmData, View};
use clap::{Arg, ArgAction, ArgMatches, Command};
use regex::Regex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    ViewId,
    FilePath,
    Metadata,
    PoseId,
    IntrinsicId,
}

fn method(name: &str) -> Result<Method, String> {
    match name.to_ascii_lowercase().as_str() {
        "from_viewid" => Ok(Method::ViewId),
        "from_filepath" => Ok(Method::FilePath),
        "from_metadata" => Ok(Method::Metadata),
        "from_poseid" => Ok(Method::PoseId),
        "from_intrinsicid" => Ok(Method::IntrinsicId),
        _ => Err(
            "expected from_viewid, from_filepath, from_metadata, from_poseid or from_intrinsicid"
                .to_owned(),
        ),
    }
}

fn command() -> Command {
    let file =
        |name: &'static str, short: char| Arg::new(name).long(name).short(short).required(true);
    Command::new("aliceVision_sfmTransfer")
        .about("AliceVision sfmTransfer")
        .next_help_heading("Required parameters")
        .arg(file("input", 'i').help("SfMData file whose views get the cameras and points."))
        .arg(file("output", 'o').help("Output SfMData scene."))
        .arg(file("reference", 'r').help("SfMData file that has them."))
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("method")
                .long("method")
                .value_parser(method)
                .default_value("from_viewid")
                .help(
                    "How the views of both are matched. from_viewid: by identifier. \
                     from_filepath: by what --fileMatchingPattern finds in the images' paths. \
                     from_metadata: by the metadata in --metadataMatchingList. from_poseid, \
                     from_intrinsicid: no views are matched, only poses or intrinsics of the \
                     same identifier are taken, whatever the transfer options say.",
                ),
        )
        .arg(
            Arg::new("fileMatchingPattern")
                .long("fileMatchingPattern")
                .default_value("")
                .help(
                    "Regular expression for from_filepath: views match whose groups find the \
                     same. Empty: the whole path is compared.",
                ),
        )
        .arg(
            Arg::new("metadataMatchingList")
                .long("metadataMatchingList")
                .num_args(1..)
                .action(ArgAction::Append)
                .default_values([
                    "Make",
                    "Model",
                    "Exif:BodySerialNumber",
                    "Exif:LensSerialNumber",
                ])
                .help("For from_metadata: the names of the metadata that must be the same."),
        )
        .arg(av_cli::boolean("transferPoses", true).help(
            "Take the poses. A view stays in its rig if it is in one in both scenes, and gets a \
             pose of its own otherwise.",
        ))
        .arg(av_cli::boolean("transferIntrinsics", true).help("Take the intrinsics."))
        .arg(
            av_cli::boolean("transferLandmarks", true)
                .help("Take the landmarks that the matched views see, if there are any."),
        )
        .arg(
            av_cli::boolean("transferSurveyPoints", true)
                .help("Take the survey points of the matched views."),
        )
        .arg(
            Arg::new("outputViewsAndPoses")
                .long("outputViewsAndPoses")
                .default_value("")
                .help("SfMData file to write with the views and cameras only."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(work(&matches))
}

fn load(path: &str) -> anyhow::Result<SfmData> {
    av_sfmdata::load(Path::new(path))
        .with_context(|| format!("cannot read the SfMData file '{path}'"))
}

/// What the groups of `pattern` find in the path of the view's image, or the path itself.
fn path_key(pattern: Option<&Regex>, view: &View) -> String {
    let path = &view.image.path;
    match pattern {
        None => path.clone(),
        Some(pattern) => pattern.captures(path).map_or_else(String::new, |found| {
            (found.iter().skip(1).flatten())
                .map(|part| part.as_str())
                .collect()
        }),
    }
}

fn work(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("has a value");
    let wanted = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let method = *arguments
        .get_one::<Method>("method")
        .expect("has a default");
    let by_views = !matches!(method, Method::PoseId | Method::IntrinsicId);
    let options = [
        "transferPoses",
        "transferIntrinsics",
        "transferLandmarks",
        "transferSurveyPoints",
    ];
    ensure!(
        !by_views || options.iter().any(|name| wanted(name)),
        "nothing to do: all transfer options are off"
    );
    let pattern = Some(text("fileMatchingPattern"))
        .filter(|pattern| !pattern.is_empty())
        .map(|pattern| Regex::new(&format!("^(?:{pattern})$")))
        .transpose()
        .context("--fileMatchingPattern")?;

    let [reading, transferring, writing] = av_cli::progress().steps([
        ("Read the scenes", 3.0),
        ("Transfer the cameras", 1.0),
        ("Write the scene", 3.0),
    ]);
    reading.start();
    let mut sfm = load(text("input"))?;
    let reference = load(text("reference"))?;

    reading.then(&transferring);
    let pairs = match method {
        Method::ViewId => (sfm.views.keys())
            .filter(|id| reference.views.contains_key(id))
            .map(|&id| (id, id))
            .collect(),
        Method::FilePath => {
            transfer::views_with_same(&sfm, &reference, |view| path_key(pattern.as_ref(), view))
        }
        Method::Metadata => {
            let names: Vec<&String> = (arguments.get_many("metadataMatchingList"))
                .expect("has a default")
                .collect();
            transfer::views_with_same(&sfm, &reference, |view| {
                (names.iter())
                    .filter_map(|&name| view.image.metadata.get(name))
                    .map(String::as_str)
                    .collect()
            })
        }
        Method::PoseId => {
            for id in sfm.views.values().filter_map(|view| view.pose) {
                if let Some(pose) = reference.poses.get(&id) {
                    sfm.poses.insert(id, pose.clone());
                }
            }
            Vec::new()
        }
        Method::IntrinsicId => {
            for (id, intrinsic) in &mut sfm.intrinsics {
                if let Some(theirs) = reference.intrinsics.get(id) {
                    intrinsic.clone_from(theirs);
                }
            }
            Vec::new()
        }
    };
    if by_views {
        ensure!(
            !pairs.is_empty(),
            "no view of one scene matches one of the other"
        );
        tracing::info!("{} of {} views match", pairs.len(), sfm.views.len());
        type Step = fn(&mut SfmData, &SfmData, &[transfer::Pair]);
        let steps: [Step; 4] = [
            transfer::poses,
            transfer::intrinsics,
            transfer::landmarks,
            transfer::survey_points,
        ];
        for (name, step) in options.into_iter().zip(steps) {
            if wanted(name) {
                step(&mut sfm, &reference, &pairs);
            }
        }
    }
    transfer::remove_unused(&mut sfm);

    transferring.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))?;
    let cameras = text("outputViewsAndPoses");
    if !cameras.is_empty() {
        let parts = Parts {
            views: true,
            intrinsics: true,
            extrinsics: true,
            ancestors: false,
            structure: false,
            observations: false,
            surveys: false,
            constraints: false,
        };
        av_sfmdata::save(&sfm, Path::new(cameras), parts)
            .with_context(|| format!("cannot write '{cameras}'"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meshrooms_pattern_finds_the_file_name() {
        let pattern = Regex::new(r"^(?:.*\/(.*?)\.\w{3})$").unwrap();
        let found = pattern.captures("/a/b.c/img_01.jpg").unwrap();
        assert_eq!(&found[1], "img_01");
    }
}
