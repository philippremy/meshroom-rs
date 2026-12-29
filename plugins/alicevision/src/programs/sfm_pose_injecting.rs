//! `aliceVision_sfmPoseInjecting`: gives views poses found elsewhere, such as in 3DEqualizer.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use av_sfmdata::{CameraPose, Parts, Pose, SfmData, load_external_alembic};
use clap::{Arg, ArgMatches, Command, value_parser};
use nalgebra::{Matrix3, Rotation3, Vector3};
use serde::Deserialize;

fn command() -> Command {
    Command::new("aliceVision_sfmPoseInjecting")
        .about("AliceVision SfM Pose injecting")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .help("Input SfMData file."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("SfMData output file with the injected poses."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("rotationFormat")
                .long("rotationFormat")
                .short('r')
                .value_parser(["EulerZXY"])
                .default_value("EulerZXY")
                .help("How rotations are given in a JSON file."),
        )
        .arg(
            Arg::new("framerate")
                .long("framerate")
                .value_parser(value_parser!(f64))
                .default_value("24")
                .help("Frames per second of an Alembic file, whose poses are given by time."),
        )
        .arg(
            av_cli::boolean("lockPoses", false)
                .help("Keep the poses as they are in later refinements."),
        )
        .arg(
            Arg::new("posesFilename")
                .long("posesFilename")
                .short('p')
                .default_value("")
                .help("Poses, a JSON or Alembic file. Empty: the scene is copied."),
        )
        .arg(
            Arg::new("offset")
                .long("offset")
                .value_parser(value_parser!(i64))
                .default_value("0")
                .help("Added to the file's frame numbers to get the views'."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(inject(&matches))
}

/// A pose in a JSON file: where the camera is in a world whose y is up, looking along -z, and its
/// angles in degrees.
#[derive(Deserialize)]
struct Placed {
    frame_no: i64,
    tx: f64,
    ty: f64,
    tz: f64,
    rx: f64,
    ry: f64,
    rz: f64,
}

impl Placed {
    /// In AliceVision's frame, where y is down.
    fn pose(&self) -> Pose {
        let turn =
            |axis, degrees: f64| *Rotation3::from_axis_angle(&axis, degrees.to_radians()).matrix();
        let to_world = turn(Vector3::y_axis(), self.ry)
            * turn(Vector3::x_axis(), self.rx)
            * turn(Vector3::z_axis(), self.rz);
        let flip = Matrix3::from_diagonal(&Vector3::new(1.0, -1.0, -1.0));
        Pose {
            rotation: flip * to_world.transpose() * flip,
            center: flip * Vector3::new(self.tx, self.ty, self.tz),
        }
    }
}

/// The poses of a file, with the numbers of their frames.
fn read_poses(path: &Path, frame_rate: f64) -> anyhow::Result<Vec<(i64, Pose)>> {
    let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    match extension.to_ascii_lowercase().as_str() {
        "json" => {
            let poses: Vec<Placed> = serde_json::from_slice(&std::fs::read(path)?)?;
            Ok(poses.iter().map(|p| (p.frame_no, p.pose())).collect())
        }
        "abc" => {
            let scene = load_external_alembic(path, frame_rate, 1920)?;
            let poses = scene.views.values().filter_map(|view| {
                let (_, pose) = scene.camera(view)?;
                Some((i64::from(view.frame?), pose))
            });
            Ok(poses.collect())
        }
        _ => bail!("only JSON and Alembic files (.json, .abc) can be read"),
    }
}

fn inject(arguments: &ArgMatches) -> anyhow::Result<()> {
    let text = |name| arguments.get_one::<String>(name).expect("is present");
    let [reading, writing] =
        av_cli::progress().steps([("Read the scene", 1.0), ("Write the scene", 1.0)]);
    reading.start();
    let input = text("input");
    let mut sfm = av_sfmdata::load(Path::new(input))
        .with_context(|| format!("cannot read the SfMData file '{input}'"))?;
    let file = text("posesFilename");
    if file.is_empty() {
        tracing::info!("no poses are given");
    } else {
        let frame_rate = *arguments
            .get_one::<f64>("framerate")
            .expect("has a default");
        let poses = read_poses(Path::new(file), frame_rate)
            .with_context(|| format!("cannot read the poses '{file}'"))?;
        let offset = *arguments.get_one::<i64>("offset").expect("has a default");
        let locked = arguments.get_one::<bool>("lockPoses") == Some(&true);
        let placed = place(&mut sfm, &poses, offset, locked);
        tracing::info!("{placed} views have got a pose, from {} poses", poses.len());
        if placed == 0 {
            tracing::warn!("no view has the number of one of the poses' frames plus {offset}");
        }
    }
    reading.then(&writing);
    let output = text("output");
    av_sfmdata::save(&sfm, Path::new(output), Parts::ALL)
        .with_context(|| format!("cannot write '{output}'"))
}

/// Gives the views the poses of their frames, and says how many have got one.
fn place(sfm: &mut SfmData, poses: &[(i64, Pose)], offset: i64, locked: bool) -> usize {
    let mut placed = 0;
    for (&id, view) in &mut sfm.views {
        let Some(number) = view.frame.map(i64::from) else {
            continue;
        };
        let own = poses
            .iter()
            .rev()
            .find(|(frame, _)| frame + offset == number);
        if let Some((_, pose)) = own {
            let camera = CameraPose {
                pose: pose.clone(),
                locked,
                rotation_only: false,
                removable: false,
                uncertainty: [0.0; 6],
            };
            sfm.poses.insert(*view.pose.get_or_insert(id), camera);
            placed += 1;
        }
    }
    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pose_goes_from_a_world_with_y_up_to_one_with_y_down() {
        let text =
            r#"[{"frame_no": 3, "tx": 1, "ty": 2.5, "tz": 3, "rx": -20, "ry": 90, "rz": 0}]"#;
        let read: Vec<Placed> = serde_json::from_str(text).unwrap();
        let pose = read[0].pose();
        assert_eq!(pose.center, Vector3::new(1.0, -2.5, -3.0));
        // Turned to the left by 90 degrees it looks along -x, and down by 20.
        let (sin, cos) = 20f64.to_radians().sin_cos();
        let ahead = pose.rotation.transpose() * Vector3::z();
        assert!(
            (ahead - Vector3::new(-cos, sin, 0.0)).norm() < 1e-12,
            "{ahead}"
        );
        assert!((pose.rotation.determinant() - 1.0).abs() < 1e-12);
    }
}
