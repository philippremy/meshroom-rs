//! Makes a mesh of a made-up room that a laser scanner measured from two places, and compares it
//! with the room.

#[allow(dead_code, reason = "this test needs no photographs")]
mod common;

use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::process::Command;

use av_mesh::Mesh;
use e57::{E57Writer, Record, RecordValue, Transform, Translation};
use nalgebra::{Rotation3, UnitQuaternion, Vector3};

/// From the origin to here, in metres; z is up.
const ROOM: [f64; 3] = [4.0, 3.0, 2.5];

/// Where the scanner stood, and how it was turned around the vertical.
fn places() -> [(Vector3<f64>, Rotation3<f64>); 2] {
    [
        (Vector3::new(1.0, 1.0, 1.2), Rotation3::identity()),
        (
            Vector3::new(3.1, 2.0, 1.4),
            Rotation3::from_axis_angle(&Vector3::z_axis(), 0.7),
        ),
    ]
}

/// How far the wall is from a place in the room.
fn range(from: &Vector3<f64>, direction: &Vector3<f64>) -> f64 {
    (0..3)
        .map(|a| {
            let wall = if direction[a] > 0.0 { ROOM[a] } else { 0.0 };
            (wall - from[a]) / direction[a]
        })
        .filter(|far| far.is_finite())
        .fold(f64::INFINITY, f64::min)
}

/// Scans the room. One measurement in fifty hits dust on its way, which returns little light,
/// and one gets no answer.
fn scan(path: &Path) {
    let mut file = E57Writer::from_file(path, "room").unwrap();
    for (number, (sensor, turn)) in places().into_iter().enumerate() {
        let prototype = vec![
            Record::CARTESIAN_X_F64,
            Record::CARTESIAN_Y_F64,
            Record::CARTESIAN_Z_F64,
            Record::CARTESIAN_INVALID_STATE,
            Record::INTENSITY_U16,
        ];
        let mut cloud = file
            .add_pointcloud(&format!("scan {number}"), prototype)
            .unwrap();
        let q = UnitQuaternion::from_rotation_matrix(&turn);
        cloud.set_transform(Some(Transform {
            rotation: e57::Quaternion {
                w: q.w,
                x: q.i,
                y: q.j,
                z: q.k,
            },
            translation: Translation {
                x: sensor.x,
                y: sensor.y,
                z: sensor.z,
            },
        }));
        let (columns, rows) = (480, 240);
        for i in 0..columns * rows {
            let around = f64::from(i % columns) * TAU / f64::from(columns);
            let up = (f64::from(i / columns) + 0.5) * PI / f64::from(rows) - PI / 2.0;
            let ray = Vector3::new(up.cos() * around.cos(), up.cos() * around.sin(), up.sin());
            let mut far = range(&sensor, &(turn * ray));
            let (mut invalid, mut intensity) = (0, 30_000);
            match i % 50 {
                7 => (far, intensity) = (far * 0.6, 300),
                23 => (far, invalid) = (0.0, 2),
                _ => {}
            }
            let p = ray * far;
            cloud
                .add_point(vec![
                    RecordValue::Double(p.x),
                    RecordValue::Double(p.y),
                    RecordValue::Double(p.z),
                    RecordValue::Integer(invalid),
                    RecordValue::Integer(intensity),
                ])
                .unwrap();
        }
        cloud.finalize().unwrap();
    }
    file.finalize().unwrap();
}

/// How much of each wall the mesh has, as a share of the wall. All of the mesh must be on walls.
fn walls(mesh: &Mesh) -> [f64; 6] {
    // The mesh is in the frame of the scenes, whose y is down.
    let points: Vec<Vector3<f64>> = (mesh.points.iter())
        .map(|p| Vector3::new(p.x, p.z, -p.y))
        .collect();
    let off = |p: &Vector3<f64>, wall: usize| {
        let at = if wall % 2 == 0 { 0.0 } else { ROOM[wall / 2] };
        (p[wall / 2] - at).abs()
    };
    for p in &points {
        let nearest = (0..6).map(|w| off(p, w)).fold(f64::INFINITY, f64::min);
        assert!(nearest < 0.03, "{p} is not on a wall");
    }
    let mut areas = [0.0; 6];
    for t in &mesh.triangles {
        let [a, b, c] = t.map(|i| points[i as usize]);
        let center = (a + b + c) / 3.0;
        let wall = (0..6)
            .min_by(|&v, &w| off(&center, v).total_cmp(&off(&center, w)))
            .unwrap();
        areas[wall] += (b - a).cross(&(c - a)).norm() / 2.0;
    }
    std::array::from_fn(|w| areas[w] * ROOM[w / 2] / ROOM.iter().product::<f64>())
}

/// Runs a program on each part of the regions, as Meshroom does.
fn run(program: &str, folder: &Path, input: &str, name: &str, parts: usize, more: &[&str]) {
    for part in 0..parts {
        let status = Command::new(env!("CARGO_BIN_EXE_alicevision"))
            .arg(program)
            .arg("--input")
            .arg(folder.join(input))
            .arg("--output")
            .arg(folder.join(name))
            .arg("--outputJson")
            .arg(folder.join(name).join("scene.json"))
            .args(["--rangeStart", &part.to_string()])
            .args(["--rangeSize", &parts.to_string()])
            .args(more)
            .status()
            .unwrap();
        assert!(status.success());
    }
}

fn mesh_room(name: &str, most: &str) -> (usize, Mesh) {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).unwrap();
    let file = folder.join("room.e57");
    scan(&file);
    let status = Command::new(env!("CARGO_BIN_EXE_alicevision"))
        .args(["importE57", "--maxDensity", "0.01"])
        .args(["--maxPointsPerBlock", most, "--input"])
        .arg(&file)
        .arg("--output")
        .arg(folder.join("scene.json"))
        .status()
        .unwrap();
    assert!(status.success());
    let list = std::fs::read(folder.join("scene.json")).unwrap();
    let regions = serde_json::from_slice::<serde_json::Value>(&list).unwrap();
    let regions = regions.as_array().unwrap().len();
    let seed = ["--randomSeed", "1"];
    run(
        "lidarMeshing",
        &folder,
        "scene.json",
        "mesh",
        regions,
        &seed,
    );
    run(
        "lidarDecimating",
        &folder,
        "mesh/scene.json",
        "small",
        regions,
        &[],
    );
    let output = folder.join("output.obj");
    let status = Command::new(env!("CARGO_BIN_EXE_alicevision"))
        .arg("lidarMerging")
        .arg("--input")
        .arg(folder.join("small/scene.json"))
        .arg("--output")
        .arg(&output)
        .status()
        .unwrap();
    assert!(status.success());
    let mesh = Mesh::read(&output).unwrap();
    (regions, mesh)
}

#[test]
fn a_room_in_one_region() {
    let _one = common::ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (regions, mesh) = mesh_room("laser-scans-whole", "0");
    assert_eq!(regions, 1);
    let walls = walls(&mesh);
    assert!(walls.iter().all(|w| (0.97..1.03).contains(w)), "{walls:?}");
    // Flat walls need few points.
    assert!(mesh.points.len() < 20_000, "{}", mesh.points.len());
}

#[test]
fn a_room_in_several_regions() {
    let _one = common::ONE.lock().unwrap_or_else(|e| e.into_inner());
    let (regions, mesh) = mesh_room("laser-scans-parts", "50000");
    assert!(regions > 3, "{regions}");
    // Where the regions reach into each other, the walls are there twice.
    let walls = walls(&mesh);
    assert!(walls.iter().all(|w| (0.97..1.9).contains(w)), "{walls:?}");
}

/// Meshroom's template, through its engine. Needs the port built with the same profile, with its
/// links: `cargo test --release -p alicevision --test laser_scans -- --ignored`.
#[test]
#[ignore = "needs the links to the programs"]
fn the_template_makes_the_room() {
    const NAME: &str = "test-laser-scans";
    let _one = common::ONE.lock().unwrap_or_else(|e| e.into_inner());
    let work = common::prepare(NAME);
    let file = work.join("room.e57");
    scan(&file);
    let (mut project, context) = common::open(NAME, "lidarMeshing.mgt");
    let registry = meshroom_core::registry();
    for (path, value) in [
        ("input", serde_json::json!([file.to_str().unwrap()])),
        ("maxPointsPerBlock", 50_000.into()),
    ] {
        project.set(registry, "ImportE57_1", path, value).unwrap();
    }
    let folders = common::compute(NAME, &project, &context);
    let output: PathBuf = folders["LidarMerging_1"].join("output.obj");
    let walls = walls(&Mesh::read(&output).unwrap());
    assert!(walls.iter().all(|w| (0.97..1.9).contains(w)), "{walls:?}");
}
