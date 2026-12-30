//! `aliceVision_sfmTransform`: moves a reconstruction into another coordinate system.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::hash::{BuildHasher, RandomState};
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_core::IndexT;
use av_features::DescriberType;
use av_matching::tracks;
use av_numeric::random::Mt19937;
use av_sfm::align::{self, Marker};
use av_sfm::similarity::Similarity;
use av_sfmdata::{Parts, SfmData};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use nalgebra::{Matrix3, Vector3};
use regex::Regex;

const METHODS: [&str; 13] = [
    "transformation",
    "manual",
    "auto",
    "auto_from_cameras",
    "auto_from_cameras_x_axis",
    "auto_from_landmarks",
    "from_single_camera",
    "from_center_camera",
    "from_markers",
    "from_gps",
    "from_lineup",
    "align_ground",
    "from_depthmaps",
];

fn method(name: &str) -> Result<String, String> {
    let name = name.to_ascii_lowercase();
    if METHODS.contains(&name.as_str()) {
        Ok(name)
    } else {
        Err(format!("expected one of {}", METHODS.join(", ")))
    }
}

/// `ID:x,y,z`, as upstream reads it: `=` may stand for the colon, and `;` or `_` for a comma.
fn marker(text: &str) -> Result<Marker, String> {
    let wrong = || format!("'{text}' is not a marker as ID:x,y,z");
    let (id, position) = text.split_once([':', '=']).ok_or_else(wrong)?;
    let position: Vec<f64> = position
        .split([',', ';', '_'])
        .map(str::parse)
        .collect::<Result<_, _>>()
        .map_err(|_| wrong())?;
    let [x, y, z] = position[..] else {
        return Err(wrong());
    };
    Ok(Marker {
        id: id.parse().map_err(|_| wrong())?,
        position: Vector3::new(x, y, z),
    })
}

fn command() -> Command {
    let text = |name: &'static str| Arg::new(name).long(name).default_value("");
    let flag = av_cli::boolean;

    Command::new("aliceVision_sfmTransform")
        .about("AliceVision sfmTransform")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("SfMData file to align."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Output SfMData scene."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("method")
                .long("method")
                .value_parser(method)
                .default_value("auto_from_cameras")
                .help(format!("Transform method: {}.", METHODS.join(", "))),
        )
        .arg(text("transformation").help(
            "For 'transformation': X,Y,Z;R;S aligns the axis X,Y,Z to +Y, turns about Y by R \
             degrees and scales by S. For 'from_single_camera' and \
             'auto_from_cameras_x_axis': a view's id or image file name.",
        ))
        .arg(text("manualTransform").help("For 'manual': tx,ty,tz,rx,ry,rz,s."))
        .arg(
            text("landmarksDescriberTypes")
                .short('d')
                .help("Comma separated describer types of the landmarks used. Empty: all."),
        )
        .arg(
            Arg::new("scale")
                .long("scale")
                .value_name("number")
                .value_parser(value_parser!(f64))
                .default_value("1")
                .help("Additional scale to apply."),
        )
        .arg(flag("applyScale", true).help("Apply the scale."))
        .arg(flag("applyRotation", true).help("Apply the rotation."))
        .arg(flag("applyTranslation", true).help("Apply the translation."))
        .arg(
            Arg::new("markers")
                .long("markers")
                .num_args(1..)
                .action(ArgAction::Append)
                .value_parser(marker)
                .help("For 'from_markers': marker numbers and coordinates, as ID:x,y,z."),
        )
        .arg(text("lineUp").help("LineUp file. 'from_lineup' is not ported."))
        .arg(text("tracksFile").help("Tracks file, for 'from_depthmaps'."))
        .arg(text("objectFile").help("Object file. 'from_lineup' is not ported."))
        .arg(text("outputViewsAndPoses").help("Path of an SfMData file with the cameras only."))
        .arg(
            Arg::new("randomSeed")
                .long("randomSeed")
                .value_name("integer")
                .value_parser(value_parser!(i32))
                .allow_negative_numbers(true)
                .default_value("5489")
                .help("Seed of the random numbers. -1: a different one each time."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(transform_scene(&matches))
}

fn get<'a>(arguments: &'a ArgMatches, name: &str) -> &'a str {
    arguments.get_one::<String>(name).expect("has a value")
}

/// The view a number or a file name pattern stands for, with `*`, `?`, `@` for digits and
/// `#` for a digit. It must have a camera.
fn view_named(sfm: &SfmData, expression: &str) -> anyhow::Result<IndexT> {
    let by_number = expression.parse::<IndexT>().ok().and_then(|number| {
        if sfm.views.contains_key(&number) {
            return Some(number);
        }
        // The id of an image a view was made from.
        sfm.views
            .values()
            .find(|view| view.ancestors.contains(&number))
            .map(|view| view.id)
    });
    let found = by_number.or_else(|| {
        let pattern = expression
            .replace('*', ".*")
            .replace('?', ".")
            .replace('@', "[0-9]+")
            .replace('#', "[0-9]");
        let pattern = Regex::new(&format!("^(?:{pattern})$")).ok()?;
        sfm.views
            .values()
            .find(|view| pattern.is_match(&view.image.path))
            .map(|view| view.id)
    });
    let view = found.with_context(|| format!("no view is '{expression}'"))?;
    ensure!(
        sfm.views
            .get(&view)
            .is_some_and(|v| sfm.camera(v).is_some()),
        "view '{expression}' is not reconstructed"
    );
    Ok(view)
}

fn numbers(text: &str, separator: char) -> Option<Vec<f64>> {
    text.split(separator)
        .map(|part| part.trim().parse().ok())
        .collect()
}

/// `X,Y,Z;R;S`.
fn axis_up(text: &str) -> anyhow::Result<Similarity> {
    let parse = || {
        let mut parts = text.split(';');
        let axis = numbers(parts.next()?, ',')?;
        let degrees: f64 = parts.next()?.trim().parse().ok()?;
        let scale: f64 = parts.next()?.trim().parse().ok()?;
        let [x, y, z] = axis[..] else {
            return None;
        };
        parts
            .next()
            .is_none()
            .then(|| align::axis_up(Vector3::new(x, y, z), degrees, scale))
    };
    parse().with_context(|| format!("--transformation '{text}' is not as X,Y,Z;R;S"))
}

/// `tx,ty,tz,rx,ry,rz,s`.
fn gizmo(text: &str) -> anyhow::Result<Similarity> {
    match numbers(text, ',').as_deref() {
        Some(&[tx, ty, tz, rx, ry, rz, scale]) => Ok(align::gizmo(
            Vector3::new(tx, ty, tz),
            Vector3::new(rx, ry, rz),
            scale,
        )),
        _ => bail!("--manualTransform needs tx,ty,tz,rx,ry,rz,s, not '{text}'"),
    }
}

fn describer_types(arguments: &ArgMatches) -> anyhow::Result<Vec<DescriberType>> {
    let names = get(arguments, "landmarksDescriberTypes");
    Ok(names
        .split(',')
        .filter(|name| !name.is_empty())
        .map(str::parse)
        .collect::<Result<_, _>>()?)
}

/// The one type of marker that the scene has and that is asked for.
fn marker_type(sfm: &SfmData, arguments: &ArgMatches) -> anyhow::Result<DescriberType> {
    let asked = describer_types(arguments)?;
    let found: BTreeSet<DescriberType> = sfm
        .landmarks
        .values()
        .map(|l| l.describer)
        .filter(|kind| {
            matches!(
                kind,
                DescriberType::Cctag3 | DescriberType::Cctag4 | DescriberType::AprilTag16h5
            ) && (asked.is_empty() || asked.contains(kind))
        })
        .collect();
    ensure!(
        found.len() == 1,
        "alignment from markers needs landmarks of exactly one type of marker, not {}",
        found.len()
    );
    Ok(*found.first().expect("has one"))
}

fn similarity(
    method: &str,
    sfm: &mut SfmData,
    arguments: &ArgMatches,
    generator: &mut Mt19937,
) -> anyhow::Result<Similarity> {
    let transformation = get(arguments, "transformation");
    Ok(match method {
        "transformation" | "from_single_camera" if transformation.is_empty() => {
            tracing::warn!("no --transformation: the transform is the identity");
            Similarity::default()
        }
        "transformation" => axis_up(transformation)?,
        "manual" => match get(arguments, "manualTransform") {
            "" => {
                tracing::warn!("no --manualTransform: the transform is the identity");
                Similarity::default()
            }
            text => gizmo(text)?,
        },
        "auto_from_cameras" => align::from_cameras(sfm),
        "auto" => align::automatic(sfm)?,
        "auto_from_cameras_x_axis" => {
            let named = (!transformation.is_empty())
                .then(|| view_named(sfm, transformation))
                .and_then(|found| {
                    found
                        .inspect_err(|error| tracing::warn!("{error:#}: taking the middle view"))
                        .ok()
                });
            let reference = named
                .or_else(|| align::middle_view(sfm))
                .context("no view has a camera")?;
            align::from_cameras_x_axis_facing(sfm, reference)?
        }
        "auto_from_landmarks" => align::from_landmarks(sfm, &describer_types(arguments)?),
        "from_single_camera" => align::from_view(sfm, view_named(sfm, transformation)?)?,
        "from_center_camera" => {
            let view = align::center_view(sfm).context("no view has a camera")?;
            align::from_view(sfm, view)?
        }
        "from_markers" => {
            let markers: Vec<Marker> = arguments
                .get_many("markers")
                .into_iter()
                .flatten()
                .copied()
                .collect();
            let kind = marker_type(sfm, arguments)?;
            align::from_markers(
                sfm,
                kind,
                &markers,
                *arguments.get_one("applyScale").expect("has a default"),
            )?
        }
        "from_gps" => align::from_gps(sfm, generator)?,
        "align_ground" => Similarity {
            translation: align::ground(sfm),
            ..Similarity::default()
        },
        "from_depthmaps" => {
            let file = get(arguments, "tracksFile");
            let tracks = tracks::load(Path::new(file))
                .with_context(|| format!("cannot read the tracks file '{file}'"))?;
            Similarity {
                scale: align::scale_from_depths(sfm, &tracks)?,
                ..Similarity::default()
            }
        }
        _ => bail!("--method {method} needs mesh reading and ray casting, which are not ported"),
    })
}

fn transform_scene(arguments: &ArgMatches) -> anyhow::Result<()> {
    let method = get(arguments, "method");
    let flag = |name| *arguments.get_one::<bool>(name).expect("has a default");
    ensure!(
        method != "from_markers" || arguments.contains_id("markers"),
        "--method from_markers needs --markers"
    );

    let [reading, transforming, writing] = av_cli::progress().steps([
        ("Read the scene", 4.0),
        ("Transform the scene", 1.0),
        ("Write the scene", 6.0),
    ]);
    reading.start();
    let input = get(arguments, "input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("the input SfMData file '{input}' cannot be read"))?;
    ensure!(
        sfm.views.values().any(|view| sfm.camera(view).is_some()),
        "the input SfMData file '{input}' has no view with a camera"
    );

    let seed = *arguments
        .get_one::<i32>("randomSeed")
        .expect("has a default");
    let mut generator = Mt19937::new(match seed {
        -1 => RandomState::new().hash_one(0) as u32,
        seed => seed as u32,
    });
    reading.then(&transforming);
    let mut found = similarity(method, &mut sfm, arguments, &mut generator)?;

    if !flag("applyRotation") {
        // Taken out of the translation too.
        found.translation = found.rotation.transpose() * found.translation;
        found.rotation = Matrix3::identity();
    }
    let user_scale = *arguments.get_one::<f64>("scale").expect("has a default");
    if flag("applyScale") {
        found.scale *= user_scale;
        found.translation *= user_scale;
    } else {
        if found.scale.abs() > 0.00001 {
            found.translation /= found.scale;
        }
        found.scale = 1.0;
    }
    if !flag("applyTranslation") {
        found.translation = Vector3::zeros();
    }

    tracing::info!(
        "transformation: scale {}, rotation {:?}, translation {:?}",
        found.scale,
        found.rotation,
        found.translation
    );
    align::apply(&mut sfm, &found);
    // `auto` looks for the ground in the turned and scaled scene.
    if method == "auto" && flag("applyTranslation") {
        let translation = align::ground(&sfm);
        align::apply(
            &mut sfm,
            &Similarity {
                translation,
                ..Similarity::default()
            },
        );
    }

    transforming.then(&writing);
    let save = |path: &str, parts| {
        av_sfmdata::save(&sfm, Path::new(path), parts)
            .with_context(|| format!("cannot write '{path}'"))
    };
    save(get(arguments, "output"), Parts::ALL)?;
    let cameras = get(arguments, "outputViewsAndPoses");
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
        save(cameras, parts)?;
    }
    Ok(())
}
