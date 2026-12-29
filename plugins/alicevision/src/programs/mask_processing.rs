//! `aliceVision_maskProcessing`: joins masks of the same images, or turns them around.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::Context;
use av_image::{ColorConfig, Mask, read_mask};
use clap::{Arg, ArgAction, ArgMatches, Command};
use rayon::prelude::*;

use super::masks;

fn command() -> Command {
    Command::new("aliceVision_maskProcessing")
        .about("AliceVision maskProcessing")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("inputs")
                .long("inputs")
                .short('i')
                .num_args(1..)
                .action(ArgAction::Append)
                .required(true)
                .help("Folders of masks (EXR files) with the same names. All but the first may also be one mask, for all of the first folder's."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output folder."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("operator")
                .long("operator")
                .value_parser(["or", "and", "not"])
                .ignore_case(true)
                .default_value("or")
                .help("What to keep: what any of the masks shows (or), what all of them show (and), or what the first does not (not)."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(process(&matches))
}

fn process(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [listing, working] =
        av_cli::progress().steps([("List the masks", 1.0), ("Put the masks together", 20.0)]);
    listing.start();
    let text = |name| arguments.get_one::<String>(name).expect("is present");
    let inputs: Vec<&str> = arguments
        .get_many::<String>("inputs")
        .expect("is required")
        .map(String::as_str)
        .filter(|input| !input.is_empty())
        .collect();
    let (first, others) = inputs.split_first().context("no folder is given")?;
    let operator = text("operator").to_ascii_lowercase();
    let output = text("output");
    let files = masks::list(first)?;
    std::fs::create_dir_all(output).with_context(|| format!("cannot create '{output}'"))?;
    let colors = ColorConfig::from_environment()?;
    let read = |file: &Path| -> anyhow::Result<Mask> {
        read_mask(file, &colors)
            .with_context(|| format!("cannot read the mask '{}'", file.display()))
    };

    listing.then(&working);
    working.set_total(files.len() as u64);
    files.par_iter().try_for_each(|file| {
        let mut mask = read(file)?;
        if operator == "not" {
            mask.set.iter_mut().for_each(|set| *set = !*set);
        } else {
            for other in others.iter().map(Path::new) {
                let path = match file.file_name() {
                    Some(name) if other.is_dir() => other.join(name),
                    _ => other.to_owned(),
                };
                if other.is_dir() && !path.exists() {
                    tracing::warn!("there is no mask '{}'", path.display());
                    continue;
                }
                let other = read(&path)?;
                if (other.width, other.height) != (mask.width, mask.height) {
                    tracing::warn!(
                        "'{}' is left out: its size is another than that of '{}'",
                        path.display(),
                        file.display()
                    );
                    continue;
                }
                for (own, other) in mask.set.iter_mut().zip(&other.set) {
                    *own = if operator == "and" {
                        *own && *other
                    } else {
                        *own || *other
                    };
                }
            }
        }
        masks::write(&mask, output, file)?;
        working.add(1);
        Ok(())
    })
}
