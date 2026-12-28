//! `aliceVision_convertSfMFormat`: converts scenes between file formats, optionally keeping
//! only some of their contents.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::Context;
use av_core::IndexT;
use av_features::DescriberType;
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgMatches, Command, value_parser};
use regex::Regex;

fn command() -> Command {
    Command::new("aliceVision_convertSfMFormat")
        .about("AliceVision convertSfMFormat")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("SfMData file, or the folder of a ground truth dataset."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .value_parser(value_parser!(PathBuf))
                .help("Path to the output SfMData file."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("describerTypes")
                .long("describerTypes")
                .short('d')
                .value_name("types")
                .help(format!(
                    "Comma separated describer types of the landmarks to keep. Without any, \
                     all landmarks are dropped. Not applied to a .ply input, which has none. \
                     Known types: {}.",
                    DescriberType::ALL
                        .iter()
                        .map(|t| t.name())
                        .collect::<Vec<_>>()
                        .join(", ")
                )),
        )
        .arg(
            Arg::new("imageWhiteList")
                .long("imageWhiteList")
                .value_name("filters")
                .num_args(1..)
                .help(
                    "Views to keep: UIDs, image file names, or patterns for the image path \
                     ('#' matches a digit, '@' one or more digits, '?' one character and '*' \
                     any number of characters).",
                ),
        )
        .arg(av_cli::boolean("views", true).help("Export views."))
        .arg(av_cli::boolean("intrinsics", true).help("Export intrinsics."))
        .arg(av_cli::boolean("extrinsics", true).help("Export extrinsics."))
        .arg(av_cli::boolean("structure", true).help("Export structure."))
        .arg(av_cli::boolean("surveys", true).help("Export surveys."))
        .arg(av_cli::boolean("observations", true).help("Export observations."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(convert(&matches))
}

fn parts(matches: &ArgMatches) -> Parts {
    let flag = |name| matches.get_one::<bool>(name) == Some(&true);
    let parts = Parts {
        views: flag("views"),
        ancestors: flag("views"),
        intrinsics: flag("intrinsics"),
        extrinsics: flag("extrinsics"),
        structure: flag("structure"),
        observations: flag("observations"),
        surveys: flag("surveys"),
        constraints: flag("structure"),
    };
    let none = Parts {
        views: false,
        ancestors: false,
        intrinsics: false,
        extrinsics: false,
        structure: false,
        observations: false,
        surveys: false,
        constraints: false,
    };
    // Asking for nothing means asking for everything.
    if parts == none { Parts::ALL } else { parts }
}

fn convert(matches: &ArgMatches) -> anyhow::Result<()> {
    let path = |name| {
        matches
            .get_one::<PathBuf>(name)
            .filter(|p| !p.as_os_str().is_empty())
            .with_context(|| format!("invalid {name} filename"))
    };
    let (input, output) = (path("input")?, path("output")?);

    let [reading, writing] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Write the scene", 1.0)]);
    reading.start();
    let mut data =
        av_sfmdata::load(input).with_context(|| format!("cannot read '{}'", input.display()))?;

    if let Some(filters) = matches.get_many::<String>("imageWhiteList") {
        keep_views(&mut data, &filters.map(String::as_str).collect::<Vec<_>>());
    }
    // The points of a .ply file have no describer type to select them by.
    if input.extension() != Some(OsStr::new("ply")) {
        keep_describers(
            &mut data,
            matches
                .get_one::<String>("describerTypes")
                .map_or("", String::as_str),
        )?;
    }

    reading.then(&writing);
    av_sfmdata::save(&data, output, parts(matches))
        .with_context(|| format!("cannot save '{}'", output.display()))
}

/// Upstream's patterns: the wildcards below, within an otherwise ordinary regular expression
/// that must match the whole path. An invalid one matches nothing.
fn pattern(filter: &str) -> Option<Regex> {
    let expression = filter
        .replace('*', ".*")
        .replace('?', ".")
        .replace('@', "[0-9]+")
        .replace('#', "[0-9]");
    Regex::new(&format!("^(?:{expression})$"))
        .inspect_err(|error| tracing::warn!("cannot use '{filter}' as a pattern: {error}"))
        .ok()
}

/// Drops the views that no filter selects, with the poses and observations only they use.
fn keep_views(data: &mut SfmData, filters: &[&str]) {
    let filters: Vec<_> = filters.iter().map(|&f| (f, pattern(f))).collect();
    let removed: Vec<IndexT> = data
        .views
        .values()
        .filter(|view| {
            let path = Path::new(&view.image.path);
            !filters.iter().any(|(filter, regex)| {
                path.file_name() == Some(OsStr::new(filter))
                    || path.file_stem() == Some(OsStr::new(filter))
                    || *filter == view.id.to_string()
                    || regex.as_ref().is_some_and(|r| r.is_match(&view.image.path))
            })
        })
        .map(|view| view.id)
        .collect();

    let mut poses = Vec::new();
    for id in &removed {
        if let Some(view) = data.views.remove(id)
            && view.is_pose_independent()
        {
            poses.extend(view.pose);
        }
    }
    for pose in poses {
        if !data.views.values().any(|view| view.pose == Some(pose)) {
            data.poses.remove(&pose);
        }
    }

    data.landmarks.retain(|_, landmark| {
        for id in &removed {
            landmark.observations.remove(id);
        }
        // A reference to a removed view would make the file unreadable.
        landmark.reference_view = landmark
            .reference_view
            .filter(|id| data.views.contains_key(id));
        !landmark.observations.is_empty()
    });

    let kept = |id: &IndexT| data.views.contains_key(id);
    data.rotation_priors
        .retain(|prior| kept(&prior.first) && kept(&prior.second));
    data.constraints_2d
        .retain(|c| kept(&c.first_view) && kept(&c.second_view));
}

/// Drops the landmarks and constraints of other describer types, and the constraints on the
/// landmarks that are gone.
fn keep_describers(data: &mut SfmData, types: &str) -> anyhow::Result<()> {
    let types = match types {
        "" => Vec::new(),
        types => types
            .split(',')
            .map(str::parse)
            .collect::<Result<Vec<DescriberType>, _>>()?,
    };
    if types.is_empty() && !data.landmarks.is_empty() {
        tracing::warn!(
            "no describer types given: dropping all {} landmarks",
            data.landmarks.len()
        );
    }
    data.landmarks
        .retain(|_, landmark| types.contains(&landmark.describer));
    data.constraints_2d
        .retain(|constraint| types.contains(&constraint.describer));
    data.constraint_points
        .retain(|_, point| data.landmarks.contains_key(&point.landmark));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards() {
        let matches = |filter, path| pattern(filter).unwrap().is_match(path);
        assert!(matches("*/IMG_####.JPG", "/a/IMG_1024.JPG"));
        assert!(matches("*_@.JPG", "/a/IMG_7.JPG"));
        assert!(!matches("IMG_1024.JPG", "/a/IMG_1024.JPG"));
        assert!(pattern("(").is_none());
    }
}
