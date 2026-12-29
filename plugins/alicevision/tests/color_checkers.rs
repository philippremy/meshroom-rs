//! Computes Meshroom's template that corrects colors by a color checker, through its engine.
//!
//! Only run when asked for, as it needs the port built with the same profile, with its links:
//! `cargo test --release -p alicevision --test color_checkers -- --ignored --nocapture`.

mod common;

use av_image::{ColorConfig, read_linear_rgba};
use common::{ONE, add_images, compute, open, prepare, save_photo};

const NAME: &str = "test-color-checkers";
const SIZE: (usize, usize) = (900, 600);

/// The classic chart's patches in sRGB, row by row.
const PATCHES: [[u8; 3]; 24] = [
    [115, 82, 68],
    [194, 150, 130],
    [98, 122, 157],
    [87, 108, 67],
    [133, 128, 177],
    [103, 189, 170],
    [214, 126, 44],
    [80, 91, 166],
    [193, 90, 99],
    [94, 60, 108],
    [157, 188, 64],
    [224, 163, 46],
    [56, 61, 150],
    [70, 148, 73],
    [175, 54, 60],
    [231, 199, 31],
    [187, 86, 149],
    [8, 133, 161],
    [243, 243, 242],
    [200, 200, 200],
    [160, 160, 160],
    [122, 122, 121],
    [85, 85, 85],
    [52, 52, 52],
];

fn to_linear(v: f64) -> f64 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// Under a light that is dark and too warm.
fn lit(color: [u8; 3]) -> [u8; 3] {
    let light = [0.8, 0.6, 0.4];
    std::array::from_fn(|c| {
        let v = to_linear(f64::from(color[c]) / 255.0) * light[c];
        let v = if v <= 0.003_130_8 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    })
}

/// The chart, lying a little askew on a gray table.
fn chart(x: usize, y: usize) -> [u8; 3] {
    let (x, y) = (x as f64 - 450.0, y as f64 - 300.0);
    let (sin, cos) = 0.1f64.sin_cos();
    // In patches, from the board's corner.
    let across = (x * cos + y * sin) / 100.0 + 3.0;
    let down = (y * cos - x * sin) / 100.0 + 2.0;
    if (0.0..6.0).contains(&across) && (0.0..4.0).contains(&down) {
        let within = |v: f64| (0.05..0.95).contains(&v.fract());
        if within(across) && within(down) {
            return PATCHES[down as usize * 6 + across as usize];
        }
        return [20; 3];
    }
    let board = (-0.2..6.2).contains(&across) && (-0.2..4.2).contains(&down);
    if board { [20; 3] } else { [150; 3] }
}

#[test]
#[ignore = "needs the port's programs built"]
fn colors_are_corrected_by_a_chart() {
    let _one = ONE.lock();
    let work = prepare(NAME);
    let save = |name: &str, color: &dyn Fn(usize, usize) -> [u8; 3]| {
        let pixels: Vec<u8> = (0..SIZE.0 * SIZE.1)
            .flat_map(|k| lit(color(k % SIZE.0, k / SIZE.0)))
            .collect();
        let path = work.join("images").join(name);
        save_photo(&path, &pixels, SIZE, 50.0, (1, 100));
        path
    };
    let images = [
        save("chart.jpg", &chart),
        // Something else under the same light: four large areas of patches' colors.
        save("other.jpg", &|x, _| PATCHES[[0, 7, 13, 21][x * 4 / SIZE.0]]),
    ];
    let (mut project, context) = open(NAME, "colorCalibration.mgt");
    add_images(&mut project, &context, NAME, "CameraInit_1", &images);
    let folders = compute(NAME, &project, &context);

    let folder = &folders["ColorCheckerCorrection_1"];
    let scene = std::fs::read_dir(folder).unwrap().flatten();
    let scene = (scene.map(|e| e.path()))
        .find(|p| p.extension().is_some_and(|e| e == "sfm"))
        .unwrap();
    let scene = av_sfmdata::load(&scene).unwrap();
    assert_eq!(scene.views.len(), 2);
    let colors = ColorConfig::from_environment().unwrap();
    for (id, view) in &scene.views {
        let path = std::path::Path::new(&view.image.path);
        assert_eq!(path.parent(), Some(folder.as_path()));
        // Named by their view.
        assert_eq!(path.file_stem().unwrap(), id.to_string().as_str());
        let image = read_linear_rgba(path, &colors).unwrap();
        assert_eq!((image.width, image.height), SIZE);
        let is_chart = image.pixels[10 * SIZE.0 + 100] == image.pixels[10 * SIZE.0 + 800];
        let places = [(112, 0), (337, 7), (562, 13), (787, 21)];
        for (x, patch) in places {
            if is_chart {
                break;
            }
            let found = image.pixels[300 * SIZE.0 + x];
            for (f, e) in found.iter().zip(PATCHES[patch]) {
                let e = to_linear(f64::from(e) / 255.0);
                println!("patch {patch}: {f:.3}, should be {e:.3}");
                assert!((f64::from(*f) - e).abs() < 0.03, "{patch}: {f} {e}");
            }
        }
    }
}
