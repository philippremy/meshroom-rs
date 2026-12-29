//! `videoSegmentationSam3`: masks of what a text names, followed through a video. The program of
//! mrSegmentation's node `VideoSegmentationSam3`.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc::sync_channel;
use std::time::Instant;

use anyhow::{Context, Result};
use av_image::{ColorConfig, read_spec, write_rgb8};
use av_sfmdata::View;
use clap::{Arg, ArgMatches, Command, value_parser};
use plugin_neural::orientation::Orientation;

use crate::program::{Names, run_with, write};
use crate::sam3::tracker::Tracker;
use crate::sam3::{MASK_SIDE, Prompt, Sam3};
use crate::video::{FOUND, Mask, Video};
use crate::{masks, picture};

/// What the masks say they were made with.
const VERSION: &str = "sam3-Video";

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name);
    Command::new("videoSegmentationSam3")
        .about("Generates masks from a text prompt with SAM 3, for the frames of a video")
        .arg(
            text("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            text("output")
                .short('o')
                .required(true)
                .help("Output folder for the masks."),
        )
        .arg(
            text("segmentationModelPath")
                .help("The folder of the model's files, as Meshroom downloads it."),
        )
        .arg(
            text("prompt")
                .default_value("person")
                .help("What to find, one concept per line."),
        )
        .arg(
            av_cli::boolean("combineFwdAndBwdSeg", false)
                .help("Go through the video backward too, and combine the masks."),
        )
        .arg(
            av_cli::boolean("timeSlicing", false)
                .help("Start anew every so many frames, instead of following to the end."),
        )
        .arg(
            text("sliceSize")
                .value_parser(value_parser!(u32).range(1..))
                .default_value("16")
                .help("How many frames that is."),
        )
        .arg(av_cli::boolean("enableBonding", true).help("Close gaps where instances touch."))
        .arg(
            text("bondingKernelSize")
                .value_parser(value_parser!(u8).range(1..))
                .default_value("11")
                .help("How large a gap that closes, in pixels."),
        )
        .arg(av_cli::boolean("maskInvert", false).help("Mask everything else instead."))
        .arg(
            av_cli::boolean("keepFilename", true)
                .help("Name the masks as the images, and not by their views."),
        )
        .arg(
            text("extensionOut")
                .value_parser(["exr", "png", "jpg"])
                .default_value("exr")
                .help("The masks' file type."),
        )
}

/// Runs the program with these arguments, those after its name.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    run_with(command(), segment, arguments)
}

/// Images in the order of the video, given their places in it if they have one, and their paths.
fn in_order<T>(mut images: Vec<T>, of: impl Fn(&T) -> (Option<u32>, &Path)) -> Vec<T> {
    let mut frames: Vec<_> = images.iter().filter_map(|image| of(image).0).collect();
    frames.sort_unstable();
    frames.dedup();
    if frames.len() == images.len() {
        images.sort_by_key(|image| of(image).0);
    } else {
        images.sort_by(|a, b| of(a).1.cmp(of(b).1));
    }
    images
}

fn segment(arguments: &ArgMatches) -> Result<()> {
    let text = |name| {
        let value = arguments.get_one::<String>(name);
        value.expect("has a value").as_str()
    };
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let input = text("input");
    let scene = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    let folder = Path::new(text("output"));
    fs::create_dir_all(folder)
        .with_context(|| format!("cannot create the folder '{}'", folder.display()))?;
    let names = Names::new(arguments);
    names.check(scene.views.values())?;
    let views = in_order(scene.views.values().collect(), |view: &&View| {
        (view.frame, Path::new(&view.image.path))
    });
    if views.is_empty() {
        tracing::warn!("Nothing to segment.");
        return Ok(());
    }

    let prompts = text("prompt").lines().map(str::trim);
    let prompts: Vec<&str> = prompts.filter(|line| !line.is_empty()).collect();
    if prompts.is_empty() {
        tracing::warn!("There is no prompt: nothing is masked.");
    }
    let backward = flag("combineFwdAndBwdSeg");
    let [load, forth, back, save] = av_cli::progress().steps([
        ("Load the model", 1.0),
        ("Follow forward", 10.0),
        ("Follow backward", if backward { 10.0 } else { 0.0 }),
        ("Write the masks", 1.0),
    ]);
    let none = || -> Vec<Vec<Mask>> { views.iter().map(|_| Vec::new()).collect() };
    let (mut found, mut found_backward) = (none(), none());
    if !prompts.is_empty() {
        load.start();
        let model = arguments.get_one::<String>("segmentationModelPath");
        let model = Sam3::load(Path::new(
            model.context("segmentationModelPath is not set")?,
        ))?;
        let network = Network {
            tracker: model.tracker()?,
            prompts: (prompts.iter())
                .map(|prompt| model.prompt(prompt))
                .collect::<Result<_>>()?,
            colors: ColorConfig::from_environment()?,
            model,
        };
        load.finish();
        let slice = *arguments
            .get_one::<u32>("sliceSize")
            .expect("has a default");
        let slice = if flag("timeSlicing") {
            slice as usize
        } else {
            views.len()
        };
        let mut order: Vec<usize> = (0..views.len()).collect();
        for (progress, found) in [(forth, &mut found), (back, &mut found_backward)] {
            progress.set_total(order.len() as u64);
            progress.start();
            for part in order.chunks(slice) {
                network.follow(&views, part, found, || progress.add(1))?;
            }
            progress.finish();
            if !backward {
                break;
            }
            order.reverse();
        }
    }

    save.set_total(views.len() as u64);
    save.start();
    let bonding = *arguments
        .get_one::<u8>("bondingKernelSize")
        .expect("has a default");
    let bonding = if flag("enableBonding") {
        usize::from(bonding)
    } else {
        0
    };
    for ((view, found), found_backward) in views.iter().zip(found).zip(found_backward) {
        let spec = read_spec(Path::new(&view.image.path))?;
        let size = (spec.width as usize, spec.height as usize);
        let orientation = Orientation::of(&spec.metadata);
        let logits = |mask: &Mask| orientation.as_stored(&mask.logits(), (MASK_SIDE, MASK_SIDE));
        // Without a prompt nothing is masked, inverted or not.
        let mut mask = vec![prompts.is_empty(); size.0 * size.1];
        for found in [&found, &found_backward] {
            let all: Vec<_> = found.iter().map(logits).collect();
            masks::add(&mut mask, size, &all, MASK_SIDE, bonding);
        }
        if flag("maskInvert") && !prompts.is_empty() {
            mask.iter_mut().for_each(|on| *on = !*on);
        }
        write(&names.mask(view), size, &mask, VERSION, &prompts)?;
        write_colors(&names.colors(view), size, found, logits)?;
        save.add(1);
    }
    save.finish();
    Ok(())
}

/// Writes an image with a color for each thing.
fn write_colors(
    path: &Path,
    size: (usize, usize),
    mut found: Vec<Mask>,
    logits: impl Fn(&Mask) -> Vec<f32>,
) -> Result<()> {
    // Where they overlap, the surest one is seen.
    found.sort_by(|a, b| a.score.total_cmp(&b.score));
    let mut image = vec![[0.0; 3]; size.0 * size.1];
    for mask in &found {
        masks::paint(
            &mut image,
            size,
            &logits(mask),
            MASK_SIDE,
            color(mask.number),
        );
    }
    write_rgb8(path, size, image.as_flattened())?;
    Ok(())
}

/// Red, green and blue as upstream has them, then others that differ from those just before.
fn color(number: usize) -> [f32; 3] {
    match number {
        0..3 => std::array::from_fn(|i| if i == number { 1.0 } else { 0.0 }),
        _ => {
            // A golden section further around the color wheel each time.
            let hue = (number - 2) as f64 * 0.618_033_988_75 % 1.0;
            let bright = if number.is_multiple_of(2) { 1.0 } else { 0.7 };
            [0.0, 2.0 / 3.0, 1.0 / 3.0].map(|shift| {
                let around = ((hue + shift) % 1.0 * 6.0 - 3.0).abs() - 1.0;
                (around.clamp(0.0, 1.0) * bright) as f32
            })
        }
    }
}

struct Network {
    model: Sam3,
    tracker: Tracker,
    prompts: Vec<Prompt>,
    colors: ColorConfig,
}

impl Network {
    /// Follows what the prompts name through the views in this `order`, starting anew, and adds
    /// what it finds in each to `found`.
    fn follow(
        &self,
        views: &[&View],
        order: &[usize],
        found: &mut [Vec<Mask>],
        done: impl Fn(),
    ) -> Result<()> {
        // Numbers do not start anew: they are other things, as far as is known.
        let used = found.iter().flatten().map(|mask| mask.number + 1).max();
        // Each prompt gets numbers of its own, which are put in a row at the end.
        const APART: usize = 1 << 32;
        let mut videos: Vec<Video> = (0..self.prompts.len())
            .map(|i| Video::new(views.len(), i * APART))
            .collect();
        std::thread::scope(|scope| -> Result<()> {
            // The next images are read while the network is busy.
            let (sender, pictures) = sync_channel(1);
            scope.spawn(move || {
                for &place in order {
                    let path = Path::new(&views[place].image.path);
                    let picture = picture::read(path, &self.colors);
                    if sender.send((place, path, picture)).is_err() {
                        return;
                    }
                }
            });
            for (place, path, picture) in pictures {
                let started = Instant::now();
                let picture =
                    picture.with_context(|| format!("cannot segment '{}'", path.display()))?;
                let features = self.model.image(picture.values);
                let frame = self.tracker.frame(&features.whole);
                let mut counts = Vec::new();
                for (video, prompt) in videos.iter_mut().zip(&self.prompts) {
                    let instances = self.model.find(&features, prompt, FOUND)?;
                    let count = instances.len();
                    video.step(&self.tracker, &frame, place, instances)?;
                    counts.push(format!("{count} found, {} followed", video.followed()));
                }
                tracing::info!(
                    "{}: {}; {:.1} s",
                    path.display(),
                    counts.join("; "),
                    started.elapsed().as_secs_f64()
                );
                done();
            }
            Ok(())
        })?;
        let mut first = used.unwrap_or(0);
        for (i, video) in videos.into_iter().enumerate() {
            let (frames, next) = video.finish();
            for (&place, masks) in order.iter().zip(frames) {
                found[place].extend(masks.into_iter().map(|mut mask| {
                    mask.number = mask.number - i * APART + first;
                    mask
                }));
            }
            first += next - i * APART;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn views_are_in_the_order_of_the_video() {
        let sorted = |images: &[(Option<u32>, &'static str)]| -> Vec<&str> {
            let images = in_order(images.to_vec(), |&(frame, path)| (frame, Path::new(path)));
            images.into_iter().map(|image| image.1).collect()
        };
        let numbered = [(Some(10), "f_10"), (Some(9), "f_9"), (Some(11), "f_11")];
        assert_eq!(sorted(&numbered), ["f_9", "f_10", "f_11"]);
        assert_eq!(sorted(&[(None, "b"), (Some(3), "a")]), ["a", "b"]);
        // Two videos.
        let twice = [(Some(1), "b/1"), (Some(1), "a/1"), (Some(2), "a/2")];
        assert_eq!(sorted(&twice), ["a/1", "a/2", "b/1"]);
    }

    #[test]
    fn colors_differ() {
        assert_eq!(color(1), [0.0, 1.0, 0.0]);
        let colors: Vec<_> = (0..30).map(color).collect();
        for (i, a) in colors.iter().enumerate() {
            assert!(a.iter().any(|&v| v > 0.6), "{i}");
            for b in &colors[..i] {
                let off: f32 = a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum();
                assert!(off > 0.05, "{i}: {a:?}, {b:?}");
            }
        }
    }
}
