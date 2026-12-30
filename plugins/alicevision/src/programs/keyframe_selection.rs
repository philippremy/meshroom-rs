//! `aliceVision_keyframeSelection`: chooses the frames of a video or an image sequence to start a
//! reconstruction from.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, ensure};
use av_core::format_g;
use av_image::{
    Attribute, ColorConfig, SensorDatabase, exr_attributes, read_linear_rgba, read_spec, to_linear,
    write_exr_rgb, write_rgb8,
};
use av_keyframe::flow::Plane;
use av_keyframe::selection::{
    CameraHint, Error, Frames, Media, ScoreOptions, Scores, list_frames, match_masks,
    ordered_views, scenes_from_images, score, select_by_motion, select_evenly, split_scene,
};
use av_numeric::random::Mt19937;
use av_sfmdata::{Parts, SfmData};
use av_system::progress::Progress;
use av_video::Video;
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use rayon::prelude::*;

use super::storage::StorageType;

fn command() -> Command {
    let file = |name: &'static str| Arg::new(name).long(name).required(true);
    let list = |name: &'static str| {
        Arg::new(name)
            .long(name)
            .num_args(0..)
            .action(ArgAction::Append)
    };
    let count = |name: &'static str, default: &'static str| {
        Arg::new(name)
            .long(name)
            .value_name("integer")
            .value_parser(value_parser!(u32))
            .default_value(default)
    };
    let flag = av_cli::boolean;
    Command::new("aliceVision_keyframeSelection")
        .about("AliceVision keyframeSelection")
        .next_help_heading("Required parameters")
        .arg(
            list("inputPaths")
                .required(true)
                .help("Videos, image sequence folders or SfMData files; several are the cameras of a rig."),
        )
        .arg(file("sensorDbPath").help("Camera sensor width database."))
        .arg(file("outputFolder").help("Folder for the keyframes that are written."))
        .arg(file("outputSfMDataKeyframes").help("SfMData file of the keyframes to write."))
        .arg(file("outputSfMDataFrames").help("SfMData file of the other frames to write."))
        .next_help_heading("Metadata parameters")
        .arg(list("brands").help("Camera makers, for images that do not say it."))
        .arg(list("models").help("Camera models, for images that do not say it."))
        .arg(
            list("mmFocals")
                .value_parser(value_parser!(f32))
                .help("Focal lengths in mm, for images that do not say it. 0: unknown."),
        )
        .next_help_heading("Algorithm parameters")
        .arg(count("maxNbOutFrames", "2000").help("Most keyframes. 0: no limit."))
        .arg(
            flag("renameKeyframes", false)
                .help("Number the written keyframes from 0, not as in the sequence."),
        )
        .arg(
            Arg::new("outputExtension")
                .long("outputExtension")
                .default_value("exr")
                .ignore_case(true)
                .value_parser(["none", "exr", "jpg", "png"])
                .help("Format of the written keyframes. none: write only the SfMData files; not for videos."),
        )
        .arg(
            Arg::new("storageDataType")
                .long("storageDataType")
                .value_parser(StorageType::parse)
                .default_value("float")
                .help("Storage data type of EXR files: float, half, halfFinite, auto."),
        )
        .arg(
            Arg::new("randomSeed")
                .long("randomSeed")
                .value_name("integer")
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help("Seed of the written images' unique identifiers. -1: a random one."),
        )
        .next_help_heading("Regular algorithm parameters")
        .arg(count("minFrameStep", "12").help("Fewest frames from one keyframe to the next."))
        .arg(
            count("maxFrameStep", "36")
                .help("Most frames from one keyframe to the next. 0: no limit."),
        )
        .next_help_heading("Smart algorithm parameters")
        .arg(
            flag("useSmartSelection", true)
                .help("Choose by motion and sharpness, not at even steps."),
        )
        .arg(count("minNbOutFrames", "40").help("Fewest keyframes."))
        .arg(
            Arg::new("pxDisplacement")
                .long("pxDisplacement")
                .value_name("number")
                .value_parser(value_parser!(f32))
                .default_value("10")
                .help("Motion between keyframes, in percent of the images' smaller side."),
        )
        .arg(
            count("rescaledWidthSharpness", "720")
                .help("Width of the images when measuring the sharpness. 0: their own."),
        )
        .arg(
            count("rescaledWidthFlow", "720")
                .help("Width of the images when measuring the motion. 0: their own."),
        )
        .arg(
            count("sharpnessWindowSize", "200")
                .help("Size of the window that the sharpness is measured in."),
        )
        .arg(count("flowCellSize", "90").help("Size of the cells that the motion is measured in."))
        .arg(count("minBlockSize", "10").help("Fewest frames in a row for one thread."))
        .arg(
            list("maskPaths")
                .help("Folders with masks, one for each input. Black parts are not looked at."),
        )
        .next_help_heading("Debug parameters")
        .arg(flag("exportScores", false).help("Write the sharpness and motion to a CSV file."))
        .arg(
            Arg::new("csvFilename")
                .long("csvFilename")
                .default_value("scores.csv")
                .help("Name of the CSV file."),
        )
        .arg(
            flag("exportSelectedFrames", false)
                .help("Add a column to the CSV file with 1 for keyframes."),
        )
        .arg(flag("skipSelection", false).help("Only measure the sharpness and motion."))
        .arg(
            flag("exportFlowVisualisation", false)
                .help("Write the motion as images, the direction as hue."),
        )
        .arg(flag("flowVisualisationOnly", false).help("Only write the motion as images."))
        .arg(flag("skipSharpnessComputation", false).help("Take all frames for equally sharp."))
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(select(&matches))
}

fn get<T: Clone + Send + Sync + 'static>(matches: &ArgMatches, name: &str) -> T {
    matches.get_one::<T>(name).expect("is present").clone()
}

fn count(matches: &ArgMatches, name: &str) -> usize {
    get::<u32>(matches, name) as usize
}

/// A list's values. Empty ones stand for what is not given.
fn list(matches: &ArgMatches, name: &str) -> Vec<String> {
    (matches.get_many::<String>(name).into_iter().flatten())
        .cloned()
        .collect()
}

/// An input: a scene, or a folder of images.
struct Input {
    media: Media,
    scene: Option<SfmData>,
}

fn read_input(path: &Path, masks: Option<&Path>) -> anyhow::Result<Input> {
    ensure!(path.exists(), "'{}' does not exist", path.display());
    let is_video = path.is_file() && av_video::is_video(path);
    let scene = if is_video || path.is_dir() || av_image::is_image(path) {
        None
    } else {
        let scene = av_sfmdata::load(path)
            .with_context(|| format!("cannot read the SfMData file '{}'", path.display()))?;
        Some(scene)
    };
    let frames = match &scene {
        Some(sfm) => Frames::Images(
            (ordered_views(sfm).iter())
                .map(|id| PathBuf::from(&sfm.views[id].image.path))
                .collect(),
        ),
        None if is_video => {
            let video = Video::open(path)?;
            let info = video.info();
            tracing::info!(
                "'{}': {} frames, {:.2} per second",
                path.display(),
                info.frames,
                info.rate
            );
            Frames::Video(video)
        }
        None => Frames::Images(list_frames(path)?),
    };
    ensure!(!frames.is_empty(), "'{}' has no images", path.display());
    let masks = match masks {
        Some(folder) => match_masks(&frames, list_frames(folder)?)
            .with_context(|| format!("masks of '{}'", folder.display()))?,
        None => Vec::new(),
    };
    Ok(Input {
        media: Media { frames, masks },
        scene,
    })
}

/// The folder for what is written of a camera: for a rig, each has its own.
fn camera_folder(folder: &Path, camera: usize, cameras: usize) -> anyhow::Result<PathBuf> {
    if cameras < 2 {
        return Ok(folder.to_owned());
    }
    let folder = folder.join("rig").join(camera.to_string());
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("cannot make the folder '{}'", folder.display()))?;
    Ok(folder)
}

/// Shows a flow: the direction as hue, and the length, from the least to the most, as
/// brightness.
fn draw_flow(path: &Path, [u, v]: &[Plane; 2]) -> Result<(), Error> {
    let lengths: Vec<f32> = (u.values.iter().zip(&v.values))
        .map(|(u, v)| u.hypot(*v))
        .collect();
    let least = lengths.iter().copied().fold(f32::INFINITY, f32::min);
    let most = lengths.iter().copied().fold(0.0, f32::max);
    let range = if most > least { most - least } else { 1.0 };
    let pixels: Vec<f32> = (u.values.iter().zip(&v.values).zip(&lengths))
        .flat_map(|((u, v), length)| {
            let value = (length - least) / range;
            let hue = v.atan2(*u).to_degrees().rem_euclid(360.0) / 60.0;
            // The rainbow, fully saturated.
            [5.0, 3.0, 1.0].map(|shift| {
                let k = (hue + shift) % 6.0;
                value * (1.0 - k.min(4.0 - k).clamp(0.0, 1.0))
            })
        })
        .collect();
    write_rgb8(path, (u.width, u.height), &pixels).map_err(|source| Error::Write {
        path: path.to_owned(),
        source: Box::new(source),
    })
}

fn write_scores(path: &Path, scores: &Scores, selected: Option<&[bool]>) -> anyhow::Result<()> {
    let mut text = "FrameNb;OpticalFlow;Sharpness;".to_owned();
    if selected.is_some() {
        text.push_str("Selected;");
    }
    text.push('\n');
    for (k, (sharpness, motion)) in scores.sharpness.iter().zip(&scores.motion).enumerate() {
        let (motion, sharpness) = (format_g(*motion, 6), format_g(*sharpness, 6));
        write!(text, "{k};{motion};{sharpness};")?;
        if let Some(selected) = selected {
            text.push(if selected[k] { '1' } else { '0' });
        }
        text.push('\n');
    }
    std::fs::write(path, text).with_context(|| format!("cannot write '{}'", path.display()))
}

/// How the keyframes are written.
struct Writing {
    extension: String,
    storage: StorageType,
    rename: bool,
    colors: ColorConfig,
}

/// Writes a camera's keyframes, each with an identifier of its own. Returns their files.
fn write_keyframes(
    writing: &Writing,
    folder: &Path,
    media: &Media,
    hint: &CameraHint,
    keyframes: &[(usize, u32)],
    progress: &Progress,
) -> anyhow::Result<Vec<PathBuf>> {
    let files: Vec<PathBuf> = (keyframes.iter().enumerate())
        .map(|(number, &(index, _))| {
            let number = if writing.rename { number } else { index };
            folder.join(format!("{number:05}.{}", writing.extension))
        })
        .collect();
    let work: Vec<_> = keyframes.iter().zip(&files).collect();
    // A thread goes through its part of a video once.
    let part = match media.frames {
        Frames::Images(_) => 1,
        Frames::Video(_) => work.len().div_ceil(rayon::current_num_threads()).max(1),
    };
    work.par_chunks(part).try_for_each(|work| {
        let mut reader = media.frames.reader();
        for &(&(index, unique), output) in work {
            let unwritten = || format!("cannot write '{}'", output.display());
            if writing.extension == "exr" {
                let (kept, size, mut pixels) = match &media.frames {
                    Frames::Images(images) => {
                        let source = &images[index];
                        let unread = || format!("cannot read the image '{}'", source.display());
                        let kept = read_spec(source).with_context(unread)?.metadata;
                        let image =
                            read_linear_rgba(source, &writing.colors).with_context(unread)?;
                        let pixels: Vec<f32> = (image.pixels.iter())
                            .flat_map(|&[r, g, b, _]| [r, g, b])
                            .collect();
                        (kept, (image.width, image.height), pixels)
                    }
                    Frames::Video(_) => {
                        let image = reader.read(index, &writing.colors)?;
                        let pixels = (image.pixels.iter().flatten())
                            .map(|&v| to_linear(f32::from(v) / 255.0))
                            .collect();
                        (BTreeMap::new(), (image.width, image.height), pixels)
                    }
                };
                let mut attributes = exr_attributes(&BTreeMap::from([(
                    "AliceVision:ColorSpace".to_owned(),
                    "linear".to_owned(),
                )]));
                let orientation = kept.get("Orientation").cloned();
                for (name, value) in [
                    ("Make", hint.make.clone()),
                    ("Model", hint.model.clone()),
                    ("Exif:ImageUniqueID", unique.to_string()),
                    ("Orientation", orientation.unwrap_or("1".to_owned())),
                ] {
                    if !value.is_empty() {
                        attributes.insert(name.to_owned(), Attribute::Text(value));
                    }
                }
                for (name, focal) in [
                    ("Exif:FocalLength", hint.focal_length),
                    ("Exif:FocalLengthIn35mmFilm", hint.focal_length_in_35mm),
                ] {
                    if let Some(focal) = focal {
                        let value = Attribute::Text(format_g(focal, 6));
                        attributes.insert(name.to_owned(), value);
                    }
                }
                let storage = writing.storage.prepare(&mut pixels);
                write_exr_rgb(output, size, &pixels, storage, &attributes)
                    .with_context(unwritten)?;
            } else {
                let image = reader.read(index, &writing.colors)?;
                let pixels: Vec<f32> = (image.pixels.iter().flatten())
                    .map(|&v| f32::from(v) / 255.0)
                    .collect();
                write_rgb8(output, (image.width, image.height), &pixels).with_context(unwritten)?;
            }
            progress.add(1);
        }
        anyhow::Ok(())
    })?;
    Ok(files)
}

fn select(arguments: &ArgMatches) -> anyhow::Result<()> {
    let flag = |name| get::<bool>(arguments, name);
    let [reading, scoring, writing, saving] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Measure sharpness and motion", 20.0),
        ("Write the keyframes", 3.0),
        ("Write the scenes", 1.0),
    ]);
    reading.start();
    let folder = PathBuf::from(get::<String>(arguments, "outputFolder"));
    ensure!(
        folder.is_dir(),
        "cannot find the folder '{}'",
        folder.display()
    );
    let paths: Vec<PathBuf> = (list(arguments, "inputPaths").into_iter())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    ensure!(!paths.is_empty(), "--inputPaths is empty");
    let masks: Vec<PathBuf> = (list(arguments, "maskPaths").into_iter())
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    ensure!(
        masks.is_empty() || masks.len() == paths.len(),
        "there must be as many --maskPaths as --inputPaths"
    );
    let (min_step, max_step) = (
        count(arguments, "minFrameStep"),
        count(arguments, "maxFrameStep"),
    );
    ensure!(
        max_step == 0 || min_step < max_step,
        "--minFrameStep must be smaller than --maxFrameStep"
    );
    let least = count(arguments, "minNbOutFrames");
    let most = count(arguments, "maxNbOutFrames");
    ensure!(least > 0, "--minNbOutFrames must be at least 1");

    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let colors = ColorConfig::from_environment()?;
    let inputs: Vec<Input> = (paths.iter().enumerate())
        .map(|(k, path)| read_input(path, masks.get(k).map(PathBuf::as_path)))
        .collect::<Result<_, _>>()?;
    let with_scene = inputs.iter().filter(|input| input.scene.is_some()).count();
    ensure!(
        with_scene == 0 || with_scene == inputs.len(),
        "--inputPaths must be either all videos and folders or all SfMData files"
    );
    let only_flow = flag("flowVisualisationOnly");
    let skip_selection = flag("skipSelection");
    let extension = get::<String>(arguments, "outputExtension").to_ascii_lowercase();
    ensure!(
        extension != "none"
            || only_flow
            || skip_selection
            || !inputs.iter().any(|input| input.media.frames.is_video()),
        "the keyframes of a video have to be written: --outputExtension must not be 'none'"
    );
    let media: Vec<Media> = inputs.iter().map(|input| input.media.clone()).collect();
    let frames = media.iter().map(|m| m.frames.len()).min().unwrap_or(0);
    let folders: Vec<PathBuf> = (0..media.len())
        .map(|camera| camera_folder(&folder, camera, media.len()))
        .collect::<Result<_, _>>()?;

    reading.then(&scoring);
    let smart = flag("useSmartSelection");
    let draw = only_flow || flag("exportFlowVisualisation");
    let export_scores = flag("exportScores") && !only_flow;
    let options = ScoreOptions {
        sharpness: !only_flow && !flag("skipSharpnessComputation"),
        sharpness_width: count(arguments, "rescaledWidthSharpness"),
        flow_width: count(arguments, "rescaledWidthFlow"),
        sharpness_window: count(arguments, "sharpnessWindowSize"),
        flow_cell: count(arguments, "flowCellSize"),
        min_block: count(arguments, "minBlockSize"),
    };
    let draw_flows = |camera: usize, frame: usize, flow: &[Plane; 2]| {
        draw_flow(&folders[camera].join(format!("OF_{frame:05}.png")), flow)
    };
    let scores = if smart || draw || skip_selection || export_scores {
        let flows = draw.then_some(&draw_flows as _);
        Some(score(&media, &options, &colors, flows, &scoring)?)
    } else {
        None
    };
    let table = folder.join(get::<String>(arguments, "csvFilename"));
    if only_flow || skip_selection {
        if let Some(scores) = scores.as_ref().filter(|_| export_scores) {
            write_scores(&table, scores, None)?;
        }
        scoring.then(&writing);
        writing.then(&saving);
        return Ok(());
    }

    let keyframes = match &scores {
        Some(scores) if smart => {
            select_by_motion(scores, get(arguments, "pxDisplacement"), least, most)
        }
        _ => select_evenly(frames, min_step, max_step, most),
    };
    tracing::info!("{} keyframes of {frames} frames", keyframes.len());
    tracing::debug!("the keyframes are {keyframes:?}");
    let mut selected = vec![false; frames];
    keyframes.iter().for_each(|&k| selected[k] = true);

    if let Some(scores) = scores.as_ref().filter(|_| export_scores) {
        let selected = flag("exportSelectedFrames").then_some(&selected[..]);
        write_scores(&table, scores, selected)?;
    }

    scoring.then(&writing);
    let texts = |name| list(arguments, name);
    let (brands, models) = (texts("brands"), texts("models"));
    let focals: Vec<f32> = (arguments.get_many("mmFocals").into_iter().flatten())
        .copied()
        .collect();
    let hints: Vec<CameraHint> = (0..media.len())
        .map(|k| {
            // What a video says itself, unless it is given.
            let video = match &media[k].frames {
                Frames::Video(video) => video.info().clone(),
                Frames::Images(_) => av_video::Info::default(),
            };
            let given = |texts: &[String], own: &str| {
                let given = texts.get(k).filter(|text| !text.is_empty());
                given.cloned().unwrap_or(own.to_owned())
            };
            let focal = focals.get(k).map(|&f| f64::from(f)).filter(|&f| f > 0.0);
            CameraHint {
                make: given(&brands, &video.make),
                model: given(&models, &video.model),
                focal_length: focal.or(video.focal_length),
                focal_length_in_35mm: (video.focal_length_in_35mm).filter(|_| focal.is_none()),
            }
        })
        .collect();
    let mut written = vec![Vec::new(); media.len()];
    if extension != "none" {
        let settings = Writing {
            extension,
            storage: get(arguments, "storageDataType"),
            rename: flag("renameKeyframes"),
            colors,
        };
        let mut random = Mt19937::new(super::seed(arguments));
        writing.set_total((keyframes.len() * media.len()) as u64);
        for (camera, media) in media.iter().enumerate() {
            let numbered: Vec<(usize, u32)> = (keyframes.iter())
                .map(|&k| (k, random.next_u32() >> 1))
                .collect();
            written[camera] = write_keyframes(
                &settings,
                &folders[camera],
                media,
                &hints[camera],
                &numbered,
                &writing,
            )?;
        }
    }

    writing.then(&saving);
    let mut scenes: Option<[SfmData; 2]> = None;
    for input in &inputs {
        let Some(sfm) = &input.scene else {
            continue;
        };
        let more = split_scene(sfm, &selected);
        match &mut scenes {
            Some(scenes) => {
                for (scene, more) in scenes.iter_mut().zip(more) {
                    scene.combine(more)?;
                }
            }
            None => scenes = Some(more),
        }
    }
    let scenes = match scenes {
        Some(scenes) => scenes,
        None => {
            let database = get::<String>(arguments, "sensorDbPath");
            let database = if database.is_empty() {
                SensorDatabase::parse("")
            } else {
                SensorDatabase::read(Path::new(&database))
                    .with_context(|| format!("cannot read the sensor database '{database}'"))?
            };
            scenes_from_images(&media, &written, &hints, &selected, &database, &saving)?
        }
    };
    for (scene, name) in (scenes.iter()).zip(["outputSfMDataKeyframes", "outputSfMDataFrames"]) {
        let output: String = get(arguments, name);
        av_sfmdata::save(scene, Path::new(&output), Parts::ALL)
            .with_context(|| format!("cannot write '{output}'"))?;
    }
    Ok(())
}
