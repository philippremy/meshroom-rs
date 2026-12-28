//! `aliceVision_exportDistortion`: writes the undistortions of a scene's cameras for compositing
//! software, as nodes of Nuke and as maps.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_camera::{Intrinsic, Undistortion, UndistortionKind};
use av_core::{IndexT, format_g};
use av_image::{
    ColorConfig, Storage, contains, exr_attributes, read_linear_rgba, read_spec, sample_linear,
    write_exr_rgb, write_exr_rgba,
};
use av_sfmdata::{SfmData, View};
use clap::{Arg, ArgMatches, Command};
use nalgebra::Vector2;
use rayon::prelude::*;

use super::storage::StorageType;

fn command() -> Command {
    Command::new("aliceVision_exportDistortion")
        .about("AliceVision exportDistortion")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Folder for the exported files."),
        )
        .next_help_heading("Optional parameters")
        .arg(av_cli::boolean("exportNukeNode", true).help("Write a node for Nuke for each camera."))
        .arg(
            av_cli::boolean("exportAnimatedNukeNode", true)
                .help("Write a node for Nuke with a key for each frame, for each sequence."),
        )
        .arg(
            av_cli::boolean("exportSTMaps", true)
                .help("Write where each pixel goes, for and against the distortion."),
        )
        .arg(
            av_cli::boolean("exportLensGridsUndistorted", true)
                .short('e')
                .help("Write the scene's images without the distortion."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(export(&matches))
}

/// A number with all its digits.
fn full(value: f64) -> String {
    format_g(value, 17)
}

/// What Nuke's nodes want to know of a camera, in the units and directions of 3DEqualizer.
struct Lens {
    kind: UndistortionKind,
    size: (u32, u32),
    pixel_aspect: f64,
    /// In centimetres, as the focal length.
    filmback: [f64; 2],
    focal: f64,
    /// The centre of the distortion from that of the image, y up: in centimetres on the
    /// filmback, and relative to half the image's diagonal.
    center: [f64; 2],
    relative_center: [f64; 2],
    params: Vec<f64>,
    /// The focal length of the step to a rectilinear image, for the lens that has one, in
    /// centimetres.
    fisheye_focal: f64,
}

fn lens(camera: &Intrinsic, undistortion: &Undistortion) -> Lens {
    let (width, height) = undistortion.size();
    let ratio = undistortion.pixel_aspect_ratio();
    let squeezed = if undistortion.is_desqueezed() {
        1.0
    } else {
        ratio
    };
    let filmback = [
        camera.sensor_width * squeezed / 10.0,
        camera.sensor_height / 10.0,
    ];
    let offset = undistortion.offset;
    let mut params = undistortion.params.clone();
    // Angles are in degrees there.
    let angle = match undistortion.kind {
        UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye => Some(10),
        UndistortionKind::Radial4 => Some(6),
        UndistortionKind::RadialK3 | UndistortionKind::ClassicLd => None,
    };
    if let Some(angle) = angle.and_then(|k| params.get_mut(k)) {
        *angle = angle.to_degrees();
    }
    Lens {
        kind: undistortion.kind,
        size: (width, height),
        pixel_aspect: ratio,
        filmback,
        focal: camera.focal_length() / 10.0,
        center: [
            offset.x * filmback[0] / f64::from(width),
            -offset.y * filmback[1] / f64::from(height),
        ],
        relative_center: [
            offset.x / undistortion.diagonal,
            -offset.y / undistortion.diagonal,
        ],
        fisheye_focal: params.get(13).copied().unwrap_or(0.0) * undistortion.diagonal * filmback[0]
            / f64::from(width),
        params,
    }
}

/// The node of Nuke for a lens, or a group of nodes. `value` writes a number of it that may be
/// animated, and `pair` two that belong together.
fn nuke_node(
    lens: &Lens,
    value: impl Fn(&dyn Fn(&Lens) -> f64) -> String,
    pair: impl Fn(&dyn Fn(&Lens) -> [f64; 2]) -> String,
) -> String {
    let node = lens_node(lens, &value, pair);
    if lens.kind != UndistortionKind::Anamorphic4Fisheye {
        return node;
    }
    let mut fisheye = lens_lines(
        lens,
        "LD_3DE4_Radial_Fisheye_Equidistant_Degree_8",
        value(&|lens| lens.fisheye_focal),
        &value,
    );
    fisheye.push("}\n".to_owned());
    fisheye_group(&node, &fisheye.join("\n"))
}

const UNDISTORT: &str = "direction undistort \n";

/// A group that applies the anamorphic node and then the fisheye's, or their inverses in the
/// other order, as its knob `direction` says: as that of one of 3DEqualizer's nodes does.
fn fisheye_group(anamorphic: &str, fisheye: &str) -> String {
    let named = |node: &str, direction: &str, name: &str| {
        node.replacen(
            UNDISTORT,
            &format!("direction {direction} \nname {name} \n"),
            1,
        )
    };
    // A node takes its inputs from a stack, the last first, so what the switch has as its first
    // input is written last.
    [
        "Group {\n\
         name AV_3deanamorphic4fisheye\n\
         addUserKnob {20 AliceVision}\n\
         addUserKnob {4 direction M {undistort distort}}\n\
         }\n\
         Input {\n\
         inputs 0\n\
         name Input1\n\
         }\n\
         set AV_input [stack 0]\n",
        &named(fisheye, "distort", "Distort_Fisheye"),
        &named(anamorphic, "distort", "Distort_Anamorphic"),
        "push $AV_input\n",
        &named(anamorphic, "undistort", "Undistort_Anamorphic"),
        &named(fisheye, "undistort", "Undistort_Fisheye"),
        "Switch {\n\
         inputs 2\n\
         which {{parent.direction}}\n\
         name Direction\n\
         }\n\
         Output {\n\
         name Output1\n\
         }\n\
         end_group\n",
    ]
    .concat()
}

/// The start of a node of 3DEqualizer, with what all have.
fn lens_lines(
    lens: &Lens,
    name: &str,
    focal: String,
    value: &impl Fn(&dyn Fn(&Lens) -> f64) -> String,
) -> Vec<String> {
    vec![
        format!("{name} {{\n{}", UNDISTORT.trim_end_matches('\n')),
        format!("tde4_focal_length_cm {focal} "),
        "tde4_custom_focus_distance_cm 1.0 ".to_owned(),
        format!("tde4_filmback_width_cm {} ", full(lens.filmback[0])),
        format!("tde4_filmback_height_cm {} ", full(lens.filmback[1])),
        format!(
            "tde4_lens_center_offset_x_cm {} ",
            value(&|lens| lens.center[0])
        ),
        format!(
            "tde4_lens_center_offset_y_cm {} ",
            value(&|lens| lens.center[1])
        ),
        format!("tde4_pixel_aspect {} ", full(lens.pixel_aspect)),
        "field_of_view_xa_unit 0.0000000 ".to_owned(),
        "field_of_view_xb_unit 1.0000000 ".to_owned(),
        "field_of_view_ya_unit 0.0000000 ".to_owned(),
        "field_of_view_yb_unit 1.0000000 ".to_owned(),
    ]
}

fn lens_node(
    lens: &Lens,
    value: &impl Fn(&dyn Fn(&Lens) -> f64) -> String,
    pair: impl Fn(&dyn Fn(&Lens) -> [f64; 2]) -> String,
) -> String {
    let param = |k: usize| value(&|lens: &Lens| lens.params[k]);
    let (name, names): (_, &[&str]) = match lens.kind {
        UndistortionKind::RadialK3 => {
            let (w, h) = lens.size;
            return format!(
                "LensDistortion2 {{\n\n \
                 distortionModelPreset Custom\n \
                 distortionNumerator0 {}\n\n \
                 distortionNumerator1 {}\n \
                 distortionNumerator2 {}\n \
                 centre {}\n \
                 output Undistort\n \
                 distortionScalingType Format\n \
                 distortionScalingFormat \"{w} {h} 0 0 {w} {h} 1 AV_undist_fmt \"\n\n \
                 distortionOrder {{3 0}}\n \
                 normalisationType Diagonal\n \
                 distortInFisheyeSpace false\n\
                 }}\n",
                param(0),
                param(1),
                param(2),
                pair(&|lens| lens.relative_center),
            );
        }
        UndistortionKind::Anamorphic4 | UndistortionKind::Anamorphic4Fisheye => (
            "LD_3DE4_Anamorphic_Standard_Degree_4",
            &[
                "Cx02_Degree_2",
                "Cy02_Degree_2",
                "Cx22_Degree_2",
                "Cy22_Degree_2",
                "Cx04_Degree_4",
                "Cy04_Degree_4",
                "Cx24_Degree_4",
                "Cy24_Degree_4",
                "Cx44_Degree_4",
                "Cy44_Degree_4",
                "Lens_Rotation",
                "Squeeze_X",
                "Squeeze_Y",
            ],
        ),
        UndistortionKind::Radial4 => (
            "LD_3DE4_Radial_Standard_Degree_4",
            &[
                "Distortion_Degree_2",
                "U_Degree_2",
                "V_Degree_2",
                "Quartic_Distortion_Degree_4",
                "U_Degree_4",
                "V_Degree_4",
                "Phi_Cylindric_Direction",
                "B_Cylindric_Bending",
            ],
        ),
        UndistortionKind::ClassicLd => (
            "LD_3DE_Classic_LD_Model",
            &[
                "Distortion",
                "Anamorphic_Squeeze",
                "Curvature_X",
                "Curvature_Y",
                "Quartic_Distortion",
            ],
        ),
    };
    let mut lines = lens_lines(lens, name, value(&|lens| lens.focal), value);
    lines.extend((names.iter().enumerate()).map(|(k, name)| {
        // As upstream has them.
        let end = if name.starts_with("Squeeze") { "" } else { " " };
        format!("{name} {}{end}", param(k))
    }));
    lines.push("}\n".to_owned());
    lines.join("\n")
}

/// The node for one camera.
fn still_node(lens: &Lens) -> String {
    nuke_node(
        lens,
        |of| full(of(lens)),
        |of| {
            let [x, y] = of(lens);
            format!("{{{} {}}}", full(x), full(y))
        },
    )
}

/// The node for a sequence, with a key for each frame. All must have the same image size,
/// filmback and kind of lens.
fn animated_node(frames: &BTreeMap<IndexT, Lens>) -> Option<String> {
    let keys = |of: &dyn Fn(&Lens) -> f64| -> String {
        (frames.iter())
            .map(|(frame, lens)| format!("x{frame} {} ", full(of(lens))))
            .collect()
    };
    let (_, first) = frames.first_key_value()?;
    Some(nuke_node(
        first,
        |of| format!("{{{{curve {}}}}}", keys(of)),
        |of| {
            let (x, y) = (keys(&|lens| of(lens)[0]), keys(&|lens| of(lens)[1]));
            format!("{{{{curve {x}}} {{curve {y}}}}}")
        },
    ))
}

/// The name of a sequence's file: views of one kind of camera, in one place of a rig.
fn sequence_name(camera: &Intrinsic, undistortion: &Undistortion, view: &View) -> String {
    let kind = match undistortion.kind {
        UndistortionKind::RadialK3 => "radialk3",
        UndistortionKind::Anamorphic4 => "3deanamorphic4",
        UndistortionKind::ClassicLd => "3declassicld",
        UndistortionKind::Radial4 => "3deradial4",
        UndistortionKind::Anamorphic4Fisheye => "3deanamorphic4fisheye",
    };
    let (width, height) = undistortion.size();
    let mut name = format!("animated_{kind}");
    for value in [
        camera.sensor_width,
        camera.sensor_height,
        f64::from(width),
        f64::from(height),
        undistortion.pixel_aspect_ratio(),
    ] {
        name.push('_');
        name.push_str(&format_g(value, 6));
    }
    if undistortion.is_desqueezed() {
        name.push_str("_desqueezed");
    }
    if let Some(member) = &view.rig {
        name.push_str(&format!("_rig{}_{}", member.rig, member.sub_pose));
    }
    name.push_str(".nk");
    name
}

/// The nodes of the scene's sequences, by the names of their files.
fn animated_nodes(sfm: &SfmData) -> BTreeMap<String, String> {
    // `None` for what cannot be animated.
    let mut sequences: BTreeMap<String, Option<BTreeMap<IndexT, Lens>>> = BTreeMap::new();
    for view in sfm.views.values() {
        let Some(camera) = view.intrinsic.and_then(|id| sfm.intrinsics.get(&id)) else {
            continue;
        };
        let Some(undistortion) = &camera.undistortion else {
            continue;
        };
        let name = sequence_name(camera, undistortion, view);
        let sequence = (sequences.entry(name.clone())).or_insert_with(|| Some(BTreeMap::new()));
        let Some(frames) = sequence else {
            continue;
        };
        let Some(frame) = view.frame else {
            tracing::warn!("'{name}' is not written: some of its images have no frame number");
            *sequence = None;
            continue;
        };
        let lens = lens(camera, undistortion);
        let same = |other: &Lens| other.filmback == lens.filmback;
        if !frames.values().next().is_none_or(same) {
            tracing::warn!("'{name}' is not written: the size of the sensor changes");
            *sequence = None;
        } else if frames.insert(frame, lens).is_some() {
            tracing::warn!("'{name}' is not written: several images have the frame number {frame}");
            *sequence = None;
        }
    }
    (sequences.into_iter())
        .filter_map(|(name, frames)| Some((name, animated_node(&frames?)?)))
        .collect()
}

/// Where a pixel without distortion is with it.
fn distorted_pixel(camera: &Intrinsic, pixel: Vector2<f64>) -> Vector2<f64> {
    camera.camera_to_image(camera.add_distortion(camera.image_to_camera(pixel)))
}

/// For each pixel, where in the image to take it from: between 0 and 1 from the left and from
/// the bottom, twice, in red and green and in blue and alpha.
fn st_map(
    (width, height): (u32, u32),
    from: impl Fn(Vector2<f64>) -> Vector2<f64> + Sync,
) -> Vec<[f32; 4]> {
    let (right, bottom) = (f64::from(width) - 1.0, f64::from(height) - 1.0);
    (0..height)
        .into_par_iter()
        .flat_map_iter(|y| {
            let from = &from;
            (0..width).map(move |x| {
                let p = from(Vector2::new(f64::from(x), f64::from(y)));
                let (s, t) = ((p.x / right) as f32, ((bottom - p.y) / bottom) as f32);
                [s, t, s, t]
            })
        })
        .collect()
}

/// Writes an image as the camera would have taken it without distortion.
fn undistort_image(
    camera: &Intrinsic,
    source: &Path,
    output: &Path,
    colors: &ColorConfig,
) -> anyhow::Result<()> {
    let unread = || format!("cannot read the image '{}'", source.display());
    let mut metadata = read_spec(source).with_context(unread)?.metadata;
    metadata.insert("AliceVision:ColorSpace".to_owned(), "linear".to_owned());
    let image = read_linear_rgba(source, colors).with_context(unread)?;
    let (width, height) = (image.width, image.height);
    let mut pixels = vec![0.0f32; width * height * 3];
    (pixels.par_chunks_mut((width * 3).max(1)).enumerate()).for_each(|(y, row)| {
        for (x, out) in row.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            let p = distorted_pixel(camera, Vector2::new(x as f64, y as f64));
            if contains(width, height, p.y, p.x) {
                let from = sample_linear(&image.pixels, width, height, p.y as f32, p.x as f32);
                out.copy_from_slice(&from[..3]);
            }
        }
    });
    let storage = StorageType::HalfFinite.prepare(&mut pixels);
    let attributes = exr_attributes(&metadata);
    write_exr_rgb(output, (width, height), &pixels, storage, &attributes)
        .with_context(|| format!("cannot write '{}'", output.display()))
}

fn export(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is required");
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    let [reading, nodes, maps, grids] = av_cli::progress().steps([
        ("Read the scene", 1.0),
        ("Write the nodes", 1.0),
        ("Write the maps", 5.0),
        ("Undistort the images", 5.0),
    ]);
    reading.start();
    let input = text("input");
    let sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;
    let folder = PathBuf::from(text("output"));
    if folder.is_file() {
        bail!("the output '{}' is a file", folder.display());
    }
    std::fs::create_dir_all(&folder)
        .with_context(|| format!("cannot make the folder '{}'", folder.display()))?;
    let write = |name: &str, content: &str| {
        let path = folder.join(name);
        tracing::info!("writing '{}'", path.display());
        std::fs::write(&path, content).with_context(|| format!("cannot write '{}'", path.display()))
    };

    reading.then(&nodes);
    let mut cameras = Vec::new();
    for (&id, camera) in &sfm.intrinsics {
        match &camera.undistortion {
            Some(undistortion) => cameras.push((id, camera, undistortion)),
            None => tracing::info!("intrinsic {id} has no undistortion and is not exported"),
        }
    }
    if flag("exportAnimatedNukeNode") {
        for (name, node) in animated_nodes(&sfm) {
            write(&name, &node)?;
        }
    }
    if flag("exportNukeNode") {
        for &(id, camera, undistortion) in &cameras {
            let node = still_node(&lens(camera, undistortion));
            write(&format!("nukeLensDistortion_{id}.nk"), &node)?;
        }
    }

    nodes.then(&maps);
    let mut undefined = false;
    if flag("exportSTMaps") {
        maps.set_total(2 * cameras.len() as u64);
        for &(id, camera, _) in &cameras {
            let size = (camera.width, camera.height);
            let mut write = |name: &str, pixels: Vec<[f32; 4]>| {
                let path = folder.join(format!("stmap_{id}_{name}.exr"));
                maps.add(1);
                let nowhere = pixels.iter().flatten().any(|v| !v.is_finite());
                if nowhere {
                    tracing::error!(
                        "'{}' is not written: the lens has no place for some of the pixels, as \
                         they are 90 degrees or more from its axis; check the calibration",
                        path.display()
                    );
                    undefined = true;
                    return Ok(());
                }
                let size = (size.0 as usize, size.1 as usize);
                let attributes = BTreeMap::new();
                tracing::info!("writing '{}'", path.display());
                write_exr_rgba(&path, size, &pixels, Storage::Float, &attributes, None)
                    .with_context(|| format!("cannot write '{}'", path.display()))?;
                anyhow::Ok(())
            };
            write("distort", st_map(size, |p| camera.undistorted_pixel(p)))?;
            write("undistort", st_map(size, |p| distorted_pixel(camera, p)))?;
        }
    }

    maps.then(&grids);
    if flag("exportLensGridsUndistorted") {
        let colors = ColorConfig::from_environment()?;
        let views: Vec<_> = (sfm.views.values())
            .filter_map(|view| {
                let (_, camera, _) = cameras
                    .iter()
                    .find(|(id, ..)| view.intrinsic == Some(*id))?;
                Some((view, *camera))
            })
            .collect();
        grids.set_total(views.len() as u64);
        for (view, camera) in views {
            let output = folder.join(format!("lensgrid_{}_undistort.exr", view.id));
            undistort_image(camera, Path::new(&view.image.path), &output, &colors)?;
            grids.add(1);
        }
    }
    if undefined {
        bail!("some maps are not written");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use av_camera::CameraModel;

    use super::*;

    fn camera(kind: UndistortionKind) -> Intrinsic {
        let mut camera = Intrinsic::new(CameraModel::Pinhole, None, Some(kind), 200, 100);
        camera.sensor_width = 36.0;
        camera.sensor_height = 18.0;
        camera.scale = Vector2::new(200.0, 200.0);
        let undistortion = camera.undistortion.as_mut().unwrap();
        undistortion.offset = Vector2::new(2.0, 1.0);
        undistortion.params[0] = 0.25;
        camera
    }

    fn lens_of(camera: &Intrinsic) -> Lens {
        lens(camera, camera.undistortion.as_ref().unwrap())
    }

    #[test]
    fn a_still_node_has_the_numbers_of_the_lens() {
        let node = still_node(&lens_of(&camera(UndistortionKind::ClassicLd)));
        assert!(
            node.starts_with(
                "LD_3DE_Classic_LD_Model {\ndirection undistort \ntde4_focal_length_cm "
            )
        );
        assert!(node.contains("tde4_filmback_width_cm 3.6000000000000001 \n"));
        assert!(node.contains("tde4_lens_center_offset_x_cm 0.036"));
        assert!(node.contains("tde4_lens_center_offset_y_cm -0.018"));
        assert!(node.ends_with(
            "Distortion 0.25 \nAnamorphic_Squeeze 1 \nCurvature_X 0 \nCurvature_Y 0 \n\
             Quartic_Distortion 0 \n}\n"
        ));
        let node = still_node(&lens_of(&camera(UndistortionKind::RadialK3)));
        assert!(node.starts_with(
            "LensDistortion2 {\n\n distortionModelPreset Custom\n distortionNumerator0 0.25\n\n "
        ));
        assert!(node.contains(" \"200 100 0 0 200 100 1 AV_undist_fmt \"\n\n distortionOrder"));
    }

    #[test]
    fn a_fisheye_is_two_nodes_and_their_inverses() {
        let mut camera = camera(UndistortionKind::Anamorphic4Fisheye);
        let undistortion = camera.undistortion.as_mut().unwrap();
        undistortion.params[13] = 1.5;
        let focal = full(1.5 * undistortion.diagonal * 3.6 / 200.0);
        let node = still_node(&lens_of(&camera));
        assert!(node.starts_with("Group {\nname AV_3deanamorphic4fisheye\n"));
        assert!(node.ends_with("name Output1\n}\nend_group\n"));
        let order: Vec<_> = [
            "name Distort_Fisheye",
            "name Distort_Anamorphic",
            "push $AV_input",
            "name Undistort_Anamorphic",
            "name Undistort_Fisheye",
            "Switch {",
        ]
        .map(|part| node.find(part).unwrap())
        .to_vec();
        assert!(order.is_sorted());
        assert!(node.contains(&format!(
            "LD_3DE4_Radial_Fisheye_Equidistant_Degree_8 {{\ndirection distort \n\
             name Distort_Fisheye \ntde4_focal_length_cm {focal} \n"
        )));
        assert_eq!(node.matches("Cx02_Degree_2 0.25 \n").count(), 2);
    }

    #[test]
    fn angles_are_written_in_degrees() {
        let mut camera = camera(UndistortionKind::Anamorphic4);
        camera.undistortion.as_mut().unwrap().params[10] = std::f64::consts::PI / 2.0;
        let node = still_node(&lens_of(&camera));
        assert!(node.contains("Lens_Rotation 90 \nSqueeze_X 1\nSqueeze_Y 1\n}"));
    }

    #[test]
    fn an_animated_node_has_a_key_for_each_frame() {
        let mut second = camera(UndistortionKind::RadialK3);
        second.undistortion.as_mut().unwrap().params[0] = 0.5;
        let frames = BTreeMap::from([
            (12, lens_of(&second)),
            (7, lens_of(&camera(UndistortionKind::RadialK3))),
        ]);
        let node = animated_node(&frames).unwrap();
        assert!(node.contains("distortionNumerator0 {{curve x7 0.25 x12 0.5 }}\n"));
        assert!(node.contains(" centre {{curve x7 0.01"));
        assert!(node.contains(" } {curve x7 -0.00"));
    }

    #[test]
    fn a_map_without_distortion_is_the_image_itself() {
        let map = st_map((5, 3), |p| p);
        assert_eq!(map[0], [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(map[14], [1.0, 0.0, 1.0, 0.0]);
        assert_eq!(map[7], [0.5, 0.5, 0.5, 0.5]);
    }
}
