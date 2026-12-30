//! `aliceVision_importE57`: the points of laser scans, in regions that can be meshed on their own.

use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail, ensure};
use av_camera::{CameraModel, Intrinsic};
use av_features::DescriberType;
use av_fusecut::scans::{Region, thin};
use av_ingest::scans::ScanFile;
use av_sfmdata::{CameraPose, ImageInfo, Landmark, Observation, Parts, Pose, SfmData, View};
use clap::{Arg, ArgAction, ArgMatches, Command, value_parser};
use nalgebra::{Matrix3, Vector3};
use rayon::prelude::*;

use super::lidar::{self, Part};

/// How far the regions reach into each other, in metres.
const BORDER: f64 = 0.2;

fn command() -> Command {
    Command::new("aliceVision_importE57")
        .about("AliceVision importE57")
        .next_help_heading("Required parameters")
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .required(true)
                .num_args(1..)
                .action(ArgAction::Append)
                .help("Path to E57 files."),
        )
        .arg(
            Arg::new("output")
                .long("output")
                .short('o')
                .required(true)
                .help("Path to the output JSON file."),
        )
        .next_help_heading("Optional parameters")
        .arg(
            Arg::new("maxDensity")
                .long("maxDensity")
                .value_parser(value_parser!(f64))
                .default_value("0")
                .help("Ensure each point has no neighbour closer than maxDensity meters."),
        )
        .arg(
            Arg::new("minIntensity")
                .long("minIntensity")
                .value_parser(value_parser!(f64))
                .default_value("0.03")
                .help("Minimal intensity required to use LiDAR measure."),
        )
        .arg(
            Arg::new("maxPointsPerBlock")
                .long("maxPointsPerBlock")
                .value_parser(value_parser!(usize))
                .default_value("1000000")
                .help("Maximal number of points per computation block. 0: no limit."),
        )
}

pub fn run(args: Vec<OsString>) -> ExitCode {
    let matches = match av_cli::parse(command(), args) {
        Ok(matches) => matches,
        Err(code) => return code,
    };
    av_cli::finish(import(&matches))
}

/// The points of all scans, and the place each was measured from.
#[derive(Default)]
struct Cloud {
    points: Vec<Vector3<f64>>,
    scans: Vec<u32>,
    sensors: Vec<Vector3<f64>>,
}

impl Cloud {
    fn thin(&mut self, spacing: f64) {
        let distances: Vec<f64> = (self.points.par_iter().zip(&self.scans))
            .map(|(p, &scan)| (p - self.sensors[scan as usize]).norm())
            .collect();
        let keep = thin(&self.points, &distances, spacing);
        let mut kept = keep.iter();
        self.points.retain(|_| *kept.next().expect("one for each"));
        let mut kept = keep.iter();
        self.scans.retain(|_| *kept.next().expect("one for each"));
    }
}

/// From the frame of the scans, whose z is up, to that of the scenes, whose y is down.
fn to_scene(p: Vector3<f64>) -> Vector3<f64> {
    Vector3::new(p.x, -p.z, p.y)
}

fn import(arguments: &ArgMatches) -> anyhow::Result<()> {
    let number = |name| *arguments.get_one::<f64>(name).expect("has a default");
    let (spacing, min_intensity) = (number("maxDensity"), number("minIntensity"));
    ensure!(spacing >= 0.0, "--maxDensity is negative");
    let most = match arguments.get_one::<usize>("maxPointsPerBlock") {
        Some(0) | None => usize::MAX,
        Some(&most) => most,
    };
    let output = arguments.get_one::<String>("output").expect("is required");
    rayon::ThreadPoolBuilder::new()
        .num_threads(av_cli::threads(arguments, 0))
        .build_global()
        .context("cannot start the threads")?;

    let mut files = (arguments.get_many::<String>("input").expect("is required"))
        .map(|path| ScanFile::open(Path::new(path)))
        .collect::<Result<Vec<_>, _>>()?;
    let records: Vec<(usize, usize, u64)> = (files.iter().enumerate())
        .flat_map(|(f, file)| (0..file.len()).map(move |s| (f, s, file.records(s))))
        .collect();

    let [reading, thinning, dividing] = av_cli::progress().steps([
        ("Read the scans", 10.0),
        ("Thin the points out", 3.0),
        ("Write the regions", 5.0),
    ]);
    reading.start();
    let mut cloud = Cloud::default();
    let count = records.len();
    let steps: Vec<_> = (records.iter().enumerate())
        .map(|(i, r)| reading.step(&format!("Scan {} of {count}", i + 1), r.2.max(1) as f64))
        .collect();
    for (index, (&(file, scan, size), step)) in records.iter().zip(&steps).enumerate() {
        step.start();
        let scan = files[file].read(scan, min_intensity, step)?;
        if !scan.placed {
            tracing::warn!(
                "scan {index} does not say where the scanner stood: taken to be at the origin. \
                 If the file is a merged cloud, its surfaces may come out wrong."
            );
        }
        let read = scan.points.len();
        let mut one = Cloud {
            scans: vec![0; read],
            points: scan.points,
            sensors: vec![scan.sensor],
        };
        one.thin(spacing);
        tracing::info!(
            "scan {index}: {} of {read} valid points, {size} in the file",
            one.points.len()
        );
        // A scan without points still gets its view, as upstream's.
        cloud.sensors.push(scan.sensor);
        cloud
            .scans
            .resize(cloud.scans.len() + one.points.len(), index as u32);
        cloud.points.append(&mut one.points);
        step.finish();
    }
    reading.then(&thinning);
    if count > 1 {
        cloud.thin(spacing);
    }
    ensure!(
        u32::try_from(cloud.points.len()).is_ok(),
        "the scans have too many points: raise --maxDensity"
    );
    tracing::info!("{} points of {count} scans are left", cloud.points.len());
    cloud.points.par_iter_mut().for_each(|p| *p = to_scene(*p));

    thinning.then(&dividing);
    let Some(space) = Region::around(cloud.points.iter().copied()) else {
        bail!("the scans have no points: is --minIntensity too high?");
    };
    let size = space.max - space.min;
    tracing::info!(
        "the scans cover {:.1} x {:.1} x {:.1} m",
        size.x,
        size.y,
        size.z
    );
    let regions = space.divide(&cloud.points, most);
    tracing::info!("divided into {} regions", regions.len());

    let empty = scene(&cloud.sensors);
    let output_path = Path::new(output);
    lidar::create_parent(output_path)?;
    let mut parts = Vec::with_capacity(regions.len());
    dividing.set_total(regions.len() as u64);
    for (index, region) in regions.iter().enumerate() {
        let region = region.grown(BORDER);
        let path = output_path.with_file_name(format!("sfm_{index}.abc"));
        let mut scene = empty.clone();
        scene.landmarks = (cloud.points.iter().zip(&cloud.scans).enumerate())
            .filter(|(_, (p, _))| region.contains(p))
            .map(|(i, (&p, &scan))| (i as u32, landmark(i as u32, p, scan)))
            .collect();
        tracing::info!("region {index}: {} points", scene.landmarks.len());
        av_sfmdata::save(&scene, &path, Parts::ALL)
            .with_context(|| format!("cannot write '{}'", path.display()))?;
        parts.push(Part {
            sfm_path: path.display().to_string(),
            sub_mesh_path: String::new(),
            bb_min: region.min.into(),
            bb_max: region.max.into(),
        });
        dividing.add(1);
    }
    lidar::write(output, &parts)
}

/// A scene with a view for each place of the scanner. As upstream's, the views have no image
/// and a camera of one pixel.
fn scene(sensors: &[Vector3<f64>]) -> SfmData {
    let mut scene = SfmData::default();
    let intrinsic = Intrinsic::new(CameraModel::Equidistant, None, None, 1, 1);
    scene.intrinsics.insert(0, intrinsic);
    for (id, &sensor) in (0u32..).zip(sensors) {
        let pose = Pose {
            rotation: Matrix3::identity(),
            center: to_scene(sensor),
        };
        scene.poses.insert(
            id,
            CameraPose {
                pose,
                locked: false,
                rotation_only: false,
                removable: true,
                uncertainty: [0.0; 6],
            },
        );
        let view = View {
            id,
            pose: Some(id),
            rig: None,
            frame: None,
            image_group: None,
            intrinsic: Some(0),
            resection: None,
            independent_pose: true,
            image: ImageInfo {
                path: "nopath".to_owned(),
                width: 1,
                height: 1,
                ..Default::default()
            },
            ancestors: Vec::new(),
        };
        scene.views.insert(id, view);
    }
    scene
}

fn landmark(index: u32, position: Vector3<f64>, scan: u32) -> Landmark {
    let observation = Observation {
        feature: Some(index),
        scale: 1.0,
        ..Default::default()
    };
    Landmark {
        describer: DescriberType::Sift,
        parallax_robust: false,
        locked: false,
        reference_view: None,
        color: [255; 3],
        position,
        observations: [(scan, observation)].into(),
    }
}
