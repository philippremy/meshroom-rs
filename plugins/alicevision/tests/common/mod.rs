//! What the end-to-end tests share: textures, photos and Meshroom's engine.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use image::{ExtendedColorType, ImageEncoder};
use meshroom_core::compute::{Computation, Event, Options, Outcome, Telemetry, plan};
use meshroom_core::{Context, Project, evaluate, import::build_intrinsics, registry};
use nalgebra::Vector3;

/// Between 0 and 1, for a point of a grid.
fn random(x: i64, y: i64, z: i64, seed: u64) -> f64 {
    let mut h = seed;
    for v in [x, y, z] {
        h = (h ^ v as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        h ^= h >> 29;
    }
    (h.wrapping_mul(0xbf58_476d_1ce4_e5b9) >> 40) as f64 / (1u64 << 24) as f64
}

/// Between 0 and 1, smoothly.
#[allow(dead_code, reason = "not every test makes up a texture")]
pub fn noise(p: Vector3<f64>, seed: u64) -> f64 {
    let floor = p.map(f64::floor);
    let part = (p - floor).map(|v| v * v * (3.0 - 2.0 * v));
    let at = floor.map(|v| v as i64);
    let mut sum = 0.0;
    for corner in 0..8 {
        let bit = |k: usize| i64::from(corner >> k & 1);
        let weight: f64 = (0..3)
            .map(|k| if bit(k) == 1 { part[k] } else { 1.0 - part[k] })
            .product();
        sum += weight * random(at.x + bit(0), at.y + bit(1), at.z + bit(2), seed);
    }
    sum
}

/// What a camera with a full frame writes into its photos.
fn exif(focal_mm: f64, seconds: (u32, u32)) -> Vec<u8> {
    fn entry(tag: u16, kind: u16, count: usize, value: u32) -> Vec<u8> {
        let mut bytes = Vec::new();
        bytes.extend(tag.to_le_bytes());
        bytes.extend(kind.to_le_bytes());
        bytes.extend((count as u32).to_le_bytes());
        bytes.extend(value.to_le_bytes());
        bytes
    }
    let (make, model) = (b"Canon\0", b"Canon EOS 5D Mark III\0");
    // The directories are at 8 and 50, and what they point to is at 104.
    let mut exif = b"II\x2a\0\x08\0\0\0\x03\0".to_vec();
    exif.extend(entry(0x010f, 2, make.len(), 128));
    exif.extend(entry(0x0110, 2, model.len(), 134));
    exif.extend(entry(0x8769, 4, 1, 50));
    exif.extend([0; 4]);
    exif.extend(4u16.to_le_bytes());
    exif.extend(entry(0x829a, 5, 1, 104));
    exif.extend(entry(0x829d, 5, 1, 112));
    exif.extend(entry(0x8827, 3, 1, 100));
    exif.extend(entry(0x920a, 5, 1, 120));
    exif.extend([0; 4]);
    assert_eq!(exif.len(), 104);
    let focal = ((focal_mm * 10.0).round() as u32, 10);
    for (a, b) in [seconds, (8, 1), focal] {
        exif.extend(a.to_le_bytes());
        exif.extend(b.to_le_bytes());
    }
    exif.extend(make);
    exif.extend(model);
    exif
}

/// Writes a photo that says which camera took it.
pub fn save_photo(
    path: &Path,
    pixels: &[u8],
    size: (usize, usize),
    focal_mm: f64,
    seconds: (u32, u32),
) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = JpegEncoder::new_with_quality(file, 95);
    encoder.set_exif_metadata(exif(focal_mm, seconds)).unwrap();
    let color = ExtendedColorType::Rgb8;
    encoder
        .write_image(pixels, size.0 as u32, size.1 as u32, color)
        .unwrap();
}

pub fn tmp() -> PathBuf {
    let tmp = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp");
    tmp.canonicalize().unwrap()
}

/// A template, without its last node, which only copies to where the user says.
pub fn open(name: &str, template: &str) -> (Project, Context) {
    let work = tmp().join(name);
    let root = tmp().join("..");
    let path = root.join("tools/bundler/data/templates").join(template);
    let mut project = Project::load(path).unwrap();
    let sensors = work.join("cameraSensors.db");
    std::fs::write(&sensors, "Canon;Canon EOS 5D Mark III;36;test\n").unwrap();
    let sensors = sensors.to_str().unwrap().to_owned();
    let context = Context {
        cache_dir: work.join("MeshroomCache").to_str().unwrap().into(),
        environment: HashMap::from([("ALICEVISION_SENSOR_DB".into(), sensors)]),
        ..Context::default()
    };
    project.remove_node(registry(), "CopyFiles_1").unwrap();
    (project, context)
}

/// Gives a `CameraInit` its images.
pub fn add_images(
    project: &mut Project,
    context: &Context,
    name: &str,
    camera_init: &str,
    images: &[PathBuf],
) {
    let built = build_intrinsics(
        project,
        registry(),
        context,
        Some(camera_init),
        images,
        false,
        &tmp().join(name).join("scratch"),
    )
    .unwrap();
    for (path, value) in [
        ("viewpoints", built.views),
        ("intrinsics", built.intrinsics),
    ] {
        project.set(registry(), camera_init, path, value).unwrap();
    }
}

/// Computes a project and returns the folder of each node.
pub fn compute(name: &str, project: &Project, context: &Context) -> HashMap<String, PathBuf> {
    project
        .clone()
        .save(tmp().join(name).join("project.mg"))
        .unwrap();
    let nodes = plan(project, registry(), context, &[], Options::default()).unwrap();
    println!("{nodes:?}");
    let (sender, events) = mpsc::channel();
    let computation = Computation::start(
        project.clone(),
        registry(),
        context.clone(),
        nodes.clone(),
        Options::default(),
        av_telemetry::Interval::Auto,
        sender,
    );
    let outcome = loop {
        if let Event::Done(outcome) = events.recv_timeout(Duration::from_secs(900)).unwrap() {
            break outcome;
        }
    };
    let folders: HashMap<String, PathBuf> = evaluate(project, registry(), context)
        .into_iter()
        // Backdrops are not nodes that can be evaluated.
        .filter_map(|(name, node)| Some((name, PathBuf::from(node.ok()?.internal_folder))))
        .collect();
    if let Outcome::Failed { node, message } = &outcome {
        for entry in std::fs::read_dir(&folders[node]).unwrap().flatten() {
            if entry.path().extension().is_some_and(|e| e == "log") {
                println!("{}", std::fs::read_to_string(entry.path()).unwrap());
            }
        }
        panic!("{node}: {message}");
    }
    assert_eq!(outcome, Outcome::Finished);
    let telemetry = computation.telemetry.as_ref().expect("a listener");
    // Of nodes that do the same, in one folder, only the first is computed.
    let mut seen = HashSet::new();
    for node in nodes.iter().filter(|&node| seen.insert(&folders[node])) {
        // Meshroom does this one itself, without a program that could report.
        if node.starts_with("SfMFilter_") {
            continue;
        }
        reported_all(telemetry, node);
    }
    folders
}

/// Checks that the program of every chunk of a node reported its steps, up to the end.
fn reported_all(telemetry: &Telemetry, node: &str) {
    let mut chunks = 0;
    // What a program sent last may still be on its way.
    let end = Instant::now() + Duration::from_secs(5);
    while let Some(closed) = telemetry.with(node, chunks, |live| live.closed) {
        if !closed && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        telemetry.with(node, chunks, |live| {
            let progress = live.progress.as_ref();
            let progress = progress.unwrap_or_else(|| panic!("{node} reported no progress"));
            assert!(progress.steps.len() > 1, "{node}: {progress:?}");
            assert!(progress.steps.iter().all(|step| !step.name.is_empty()));
            assert_eq!(progress.fraction, 1.0, "{node}: {progress:?}");
        });
        chunks += 1;
    }
    assert!(chunks > 0, "{node} reported nothing");
}

/// Makes an empty folder in `tmp` and has the port's programs found.
pub fn prepare(name: &str) -> PathBuf {
    let work = tmp().join(name);
    let _ = std::fs::remove_dir_all(&work);
    std::fs::create_dir_all(work.join("images")).unwrap();
    let exe = std::env::current_exe().unwrap();
    let link = format!("aliceVision_cameraInit{}", std::env::consts::EXE_SUFFIX);
    let programs = exe.ancestors().find(|folder| folder.join(&link).exists());
    let mut paths = vec![programs.expect("the port's links").to_owned()];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    // SAFETY: the tests of this file run one after the other, see `ONE`.
    unsafe {
        std::env::set_var("PATH", std::env::join_paths(paths).unwrap());
        let config = tmp().join("../plugins/alicevision/data/config.ocio");
        std::env::set_var("ALICEVISION_OCIO", config);
    }
    work
}

/// Held by the test that runs.
pub static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
