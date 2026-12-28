//! `scenePreview`: draws a mesh or the landmarks of a scene over its photos. The program of
//! upstream's node `ScenePreview`, which is a script for Blender alone.

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, ensure};
use av_image::{ColorConfig, RgbImage, read_mask, read_rgb, write_rgb8};
use av_mesh::Mesh;
use av_sfmdata::{SfmData, View};
use clap::{Arg, ArgMatches, Command, value_parser};

use crate::blender::{self, Exchange};
use crate::overlay::{Coverage, Frame, draw_points, paint};

const COLORS: [(&str, [u8; 3]); 5] = [
    ("Grey", [128, 128, 128]),
    ("White", [255, 255, 255]),
    ("Red", [230, 20, 20]),
    ("Green", [20, 200, 20]),
    ("Magenta", [230, 20, 190]),
];

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name);
    let color = |name| {
        text(name)
            .value_parser(COLORS.map(|(name, _)| name))
            .default_value("Red")
    };
    Command::new("scenePreview")
        .about("Draws a mesh or the landmarks of a scene over its photos")
        .arg(
            text("cameras")
                .required(true)
                .help("SfMData file with the photos and cameras."),
        )
        .arg(
            text("output")
                .short('o')
                .required(true)
                .help("Output folder for the pictures."),
        )
        .arg(text("model").default_value("").help(
            "Mesh to draw, with Blender, or SfMData file whose landmarks are drawn. \
                     Without, the landmarks of the file with the cameras are.",
        ))
        .arg(
            text("blenderCmd")
                .default_value("blender")
                .help("Blender's executable."),
        )
        .arg(av_cli::boolean("useMasks", true).help("Draw nothing where the masks are black."))
        .arg(
            text("masks")
                .default_value("")
                .help("Folder with the masks."),
        )
        .arg(
            text("particleSize")
                .value_parser(value_parser!(f64))
                .default_value("0.01")
                .help("Size of the landmarks, as a share of the focal length."),
        )
        .arg(color("particleColor").help("Color of the landmarks."))
        .arg(
            text("shading")
                .value_parser(["wireframe", "line_art"])
                .default_value("wireframe")
                .help("What to draw of the mesh: all edges, or outlines and creases."),
        )
        .arg(color("edgeColor").help("Color of the mesh's lines."))
        .arg(
            text("rangeStart")
                .value_parser(value_parser!(i64))
                .default_value("-1")
                .help("The first photo; -1 for all."),
        )
        .arg(
            text("rangeSize")
                .value_parser(value_parser!(u32))
                .default_value("1")
                .help("How many photos."),
        )
}

/// Runs the program with these arguments, those after its name.
pub fn run(arguments: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), arguments) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    let code = av_cli::finish(preview(&matches));
    // What is left to send.
    av_telemetry::finish();
    code
}

fn text<'a>(arguments: &'a ArgMatches, name: &str) -> &'a str {
    arguments.get_one::<String>(name).expect("has a value")
}

fn color(arguments: &ArgMatches, name: &str) -> [u8; 3] {
    let wanted = text(arguments, name);
    let found = COLORS.iter().find(|(name, _)| *name == wanted);
    found.expect("is one of them").1
}

/// Whether a file is a scene, whose landmarks are to be drawn, and not a mesh.
fn is_scene(file: &str) -> bool {
    let extension = Path::new(file).extension().unwrap_or_default();
    ["sfm", "json", "usda", "usdc", "usd", "abc"]
        .iter()
        .any(|scene| extension.eq_ignore_ascii_case(scene))
}

struct Output<'a> {
    folder: &'a Path,
    masks: Option<&'a Path>,
    color: [u8; 3],
    colors: ColorConfig,
}

impl Output<'_> {
    fn file(&self, view: &View) -> PathBuf {
        let stem = Path::new(&view.image.path).file_stem().unwrap_or_default();
        self.folder
            .join(format!("{}_preview.jpg", stem.to_string_lossy()))
    }

    /// By the view's identifier or the photo's name, as any type of image.
    fn mask(&self, view: &View) -> Option<PathBuf> {
        let stem = Path::new(&view.image.path).file_stem()?.to_string_lossy();
        [view.id.to_string(), stem.into_owned()]
            .iter()
            .flat_map(|name| ["exr", "png", "jpg"].map(|extension| (name, extension)))
            .map(|(name, extension)| {
                self.masks
                    .unwrap_or(Path::new(""))
                    .join(format!("{name}.{extension}"))
            })
            .find(|path| path.is_file())
    }

    /// Writes a photo with what covers it, if anything.
    fn write(&self, view: &View, coverage: Option<Coverage>) -> Result<()> {
        let source = Path::new(&view.image.path);
        let mut photo: RgbImage = read_rgb(source, &self.colors)?;
        if let Some(mut coverage) = coverage {
            let size = (photo.width, photo.height);
            ensure!(
                photo.width == coverage.width && photo.pixels.len() == coverage.values.len(),
                "'{}' does not have the size of its camera",
                source.display()
            );
            if self.masks.is_some() {
                match self.mask(view) {
                    Some(path) => {
                        let mask = read_mask(&path, &self.colors)?;
                        ensure!(
                            (mask.width, mask.height) == size,
                            "the mask '{}' does not have its photo's size",
                            path.display()
                        );
                        for (value, set) in coverage.values.iter_mut().zip(mask.set) {
                            *value *= f32::from(u8::from(set));
                        }
                    }
                    None => tracing::warn!("'{}' has no mask", source.display()),
                }
            }
            paint(&mut photo, &coverage, self.color);
        }
        let pixels: Vec<f32> = (photo.pixels.iter().flatten())
            .map(|&v| f32::from(v) / 255.0)
            .collect();
        let file = self.file(view);
        write_rgb8(&file, (photo.width, photo.height), &pixels)
            .with_context(|| format!("cannot write '{}'", file.display()))
    }
}

fn preview(arguments: &ArgMatches) -> Result<()> {
    let [reading, drawing] = av_cli::progress().steps([("Read the scene", 1.0), ("Draw", 20.0)]);
    reading.start();
    let input = text(arguments, "cameras");
    let scene: SfmData = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    let (skip, take) = match usize::try_from(*arguments.get_one::<i64>("rangeStart").unwrap()) {
        Ok(start) => (
            start,
            *arguments.get_one::<u32>("rangeSize").unwrap() as usize,
        ),
        Err(_) => (0, usize::MAX),
    };
    let model = text(arguments, "model");
    let masks = Path::new(text(arguments, "masks"));
    let use_masks = arguments.get_one("useMasks") == Some(&true) && !masks.as_os_str().is_empty();
    let has_points = model.is_empty() || is_scene(model);
    let edges = if has_points {
        "particleColor"
    } else {
        "edgeColor"
    };
    let output = Output {
        folder: Path::new(text(arguments, "output")),
        masks: use_masks.then_some(masks),
        color: color(arguments, edges),
        colors: ColorConfig::from_environment()?,
    };
    std::fs::create_dir_all(output.folder)
        .with_context(|| format!("cannot create the folder '{}'", output.folder.display()))?;
    let mut files = HashSet::new();
    if let Some(view) = (scene.views.values()).find(|view| !files.insert(output.file(view))) {
        anyhow::bail!(
            "two photos have the name of '{}', so their pictures would replace each other",
            view.image.path
        );
    }
    let views: Vec<&View> = scene.views.values().skip(skip).take(take).collect();
    drawing.set_total(views.len() as u64);

    if has_points {
        let own;
        let landmarks = if model.is_empty() {
            &scene.landmarks
        } else {
            own = av_sfmdata::load(Path::new(model))
                .with_context(|| format!("the SfMData file '{model}' cannot be read"))?;
            &own.landmarks
        };
        if landmarks.is_empty() {
            tracing::warn!("there are no landmarks to draw");
        }
        reading.then(&drawing);
        let size = *arguments.get_one::<f64>("particleSize").unwrap();
        for view in views {
            let drawn = scene.camera(view).map(|(camera, pose)| {
                let points = landmarks.values().map(|landmark| landmark.position);
                draw_points(camera, &pose, points, size)
            });
            output.write(view, drawn)?;
            drawing.add(1);
        }
        return Ok(());
    }

    let mesh =
        Mesh::read(Path::new(model)).with_context(|| format!("cannot read the mesh '{model}'"))?;
    ensure!(!mesh.triangles.is_empty(), "the mesh '{model}' is empty");
    reading.then(&drawing);
    let mut frames = Vec::new();
    let mut framed = Vec::new();
    for view in views {
        let camera = scene.camera(view);
        match camera
            .clone()
            .and_then(|(camera, pose)| Some((camera, Frame::new(camera, pose)?)))
        {
            Some((camera, frame)) => {
                frames.push(frame);
                framed.push((view, camera));
            }
            // Its photo as it is, so that the sequence stays whole.
            None => {
                if camera.is_some() {
                    tracing::warn!("no mesh is drawn on '{}': not a pinhole", view.image.path);
                }
                output.write(view, None)?;
                drawing.add(1);
            }
        }
    }
    if frames.is_empty() {
        tracing::warn!("no photo has a camera that the mesh can be drawn for");
        return Ok(());
    }
    let blender = blender::find(text(arguments, "blenderCmd"))?;
    let exchange = Exchange::new(output.folder.join(format!("blender-{}", skip)))?;
    let shading = text(arguments, "shading");
    blender::render(
        &blender,
        &exchange,
        &mesh,
        shading,
        &frames,
        |k, picture| {
            let (view, camera) = framed[k];
            let picture = read_rgb(picture, &output.colors)?;
            let drawn = frames[k].to_photo(camera, &picture);
            output.write(view, Some(drawn))?;
            drawing.add(1);
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::is_scene;

    #[test]
    fn scenes_are_told_from_meshes() {
        assert!(is_scene("/cache/NodalSfM/sfm.usda") && is_scene("points.ABC"));
        assert!(!is_scene("mesh.obj") && !is_scene("mesh.ply") && !is_scene(""));
    }
}
