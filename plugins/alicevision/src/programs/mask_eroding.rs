//! `aliceVision_maskEroding`: takes a border off what masks show.

use std::ffi::OsString;
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_image::{ColorConfig, Mask, read_mask};
use clap::{Arg, ArgMatches, Command, value_parser};
use rayon::prelude::*;

use super::masks;

fn command() -> Command {
    let number = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(i64))
            .default_value(default)
    };
    Command::new("aliceVision_maskEroding")
        .about("AliceVision maskEroding")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Folder of the masks (EXR files)."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output folder."),
        )
        .next_help_heading("Optional parameters")
        .arg(number("radius", "5").help("Width of the border, in pixels."))
        .arg(number("rangeIteration", "0").help("Which part of the masks to do."))
        .arg(number("rangeBlocksCount", "1").help("Into how many parts they are divided."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(erode_all(&matches))
}

/// Keeps a pixel if the square around it, as far as it is in the image, is all set.
fn erode(mask: &Mask, radius: usize) -> Mask {
    let (width, height) = (mask.width, mask.height);
    // A square is all set if its rows are, and those rows are all set in its columns.
    let along = |set: &dyn Fn(usize) -> bool, count: usize, out: &mut dyn FnMut(usize)| {
        // The last pixel that is not set, and how far on they are known.
        let (mut hole, mut known) = (None, 0);
        for at in 0..count {
            let end = (at + radius + 1).min(count);
            while known < end {
                if !set(known) {
                    hole = Some(known);
                }
                known += 1;
            }
            if hole.is_none_or(|hole| hole + radius < at) {
                out(at);
            }
        }
    };
    let mut rows = vec![false; mask.set.len()];
    for y in 0..height {
        let row = &mask.set[y * width..][..width];
        along(&|x| row[x], width, &mut |x| rows[y * width + x] = true);
    }
    let mut set = vec![false; mask.set.len()];
    for x in 0..width {
        along(&|y| rows[y * width + x], height, &mut |y| {
            set[y * width + x] = true;
        });
    }
    Mask { width, height, set }
}

fn erode_all(arguments: &ArgMatches) -> anyhow::Result<()> {
    let [listing, working] =
        av_cli::progress().steps([("List the masks", 1.0), ("Erode the masks", 20.0)]);
    listing.start();
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let number = |name| *arguments.get_one::<i64>(name).expect("has a default");
    let radius = number("radius");
    ensure!(radius >= 0, "--radius is negative");
    let files = masks::list(text("input"))?;
    let (iteration, blocks) = (number("rangeIteration"), number("rangeBlocksCount"));
    let files = &files[super::part(files.len(), iteration, blocks)];
    let output = text("output");
    std::fs::create_dir_all(output).with_context(|| format!("cannot create '{output}'"))?;
    let colors = ColorConfig::from_environment()?;

    listing.then(&working);
    working.set_total(files.len() as u64);
    files.par_iter().try_for_each(|file| {
        let mask = read_mask(file, &colors)
            .with_context(|| format!("cannot read the mask '{}'", file.display()))?;
        masks::write(&erode(&mask, radius as usize), output, file)?;
        working.add(1);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_border_is_taken_off_around_holes_but_not_at_the_image_sides() {
        let (width, height) = (23, 17);
        let set: Vec<bool> = (0..width * height).map(|k| k % 97 != 41).collect();
        let mask = Mask { width, height, set };
        for radius in [0, 1, 3, 30] {
            let found = erode(&mask, radius);
            for (k, &kept) in found.set.iter().enumerate() {
                let (x, y) = (k % width, k / width);
                let expected = (y.saturating_sub(radius)..=(y + radius).min(height - 1)).all(|j| {
                    (x.saturating_sub(radius)..=(x + radius).min(width - 1))
                        .all(|i| mask.set[j * width + i])
                });
                assert_eq!(kept, expected, "{radius}: {x}, {y}");
            }
        }
    }
}
