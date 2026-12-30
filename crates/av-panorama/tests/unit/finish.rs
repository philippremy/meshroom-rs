use super::*;
use av_image::{Packing, Storage, StripWriter};
use std::path::{Path, PathBuf};

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp")
        .join(name);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn write(path: &Path, image: &Raster<Pixel>) -> StripReader {
    let size = (image.width, image.height);
    let none = Default::default();
    let mut writer = StripWriter::create(path, size, Storage::Float, Packing::Zip, &none);
    writer.write(image.values.clone()).unwrap();
    writer.finish().unwrap();
    StripReader::open(path).unwrap()
}

fn light(x: i64) -> f32 {
    1.0 + (x as f32 / 700.0 * std::f32::consts::TAU).sin()
}

#[test]
fn parts_make_the_whole() {
    let folder = folder("test-assemble");
    let (width, height) = (700, 300);
    let parts: Vec<Part> = [(0i64, 0i64, 400, 300), (-350, 0, 380, 280)]
        .into_iter()
        .enumerate()
        .map(|(k, (left, top, w, h))| Part {
            region: Region {
                left,
                top,
                width: w,
                height: h,
            },
            image: write(
                &folder.join(format!("{k}.exr")),
                &Raster::from_fn(w as usize, h as usize, |x, y| {
                    [light(x as i64 + left), y as f32, 0.0, 1.0]
                }),
            ),
        })
        .collect();
    let mut rows = Vec::new();
    assemble(&parts, (width, height), |strip| {
        rows.extend(strip);
        Ok(())
    })
    .unwrap();
    let whole = Raster::new(width, height, rows);
    for y in 0..height {
        for x in 0..width {
            let [r, g, _, a] = whole.at(x, y);
            let shown = x < 400 || y < 280;
            assert_eq!(a, f32::from(shown), "{x} {y}");
            if shown {
                assert!((r - light(x as i64)).abs() < 1e-5 && g == y as f32);
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn holes_are_filled_and_smaller_versions_made() {
    let folder = folder("test-finish");
    let (width, height) = (700, 600);
    let image = Raster::from_fn(width, height, |x, y| {
        // A hole across the border, and nothing at the bottom.
        let hole = !(30..=670).contains(&x) && (200..260).contains(&y) || y > 500;
        if hole {
            [0.0; 4]
        } else {
            [light(x as i64), 1.0, 0.5, 1.0]
        }
    });
    let reader = write(&folder.join("image.exr"), &image);
    for fill in [false, true] {
        let mut versions = vec![Vec::new(); 3];
        finish(&reader, fill, 2, |k, rows| {
            versions[k].extend(rows);
            Ok(())
        })
        .unwrap();
        for (k, pixels) in versions.into_iter().enumerate() {
            let (w, h) = (width >> k, height >> k);
            let version = Raster::new(w, pixels.len() / w, pixels);
            assert!(version.height >= h);
            for y in 0..h {
                for x in 0..w {
                    let [r, g, b, a] = version.at(x, y);
                    if fill || k == 0 {
                        let shown = image.at(x << k, y << k)[3] > 0.0;
                        assert!(!fill || a == 1.0, "{k} {x} {y}");
                        assert!(fill || (a == 1.0) == shown);
                        // Far from any image, the mean of much of it.
                        let near = if shown { 0.02 } else { 0.8 };
                        if a > 0.0 {
                            assert!((r - light((x << k) as i64)).abs() < near, "{x} {y} {r}");
                            assert!((g - 1.0).abs() < 1e-4 && (b - 0.5).abs() < 1e-4);
                        }
                    }
                }
            }
        }
    }
    std::fs::remove_dir_all(&folder).unwrap();
}
