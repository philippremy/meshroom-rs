use super::contours::{area, find_contours, is_convex, simplify};
use super::*;
use av_image::to_linear_f64;
use nalgebra::RowVector3;

type Point = Vector2<f64>;

fn point([x, y]: [f64; 2]) -> Point {
    Vector2::new(x, y)
}

/// A picture of a chart on a black board, on a gray wall, with its colors changed.
fn picture(
    kind: ChartKind,
    (width, height): (usize, usize),
    corners: [[f64; 2]; 4],
    change: impl Fn([f64; 3]) -> [f64; 3],
) -> Vec<[f32; 4]> {
    let to_chart = geometry::between(&corners.map(point), &kind.corners()).unwrap();
    let cells = kind.cells();
    (0..width * height)
        .map(|k| {
            let at = Vector2::new((k % width) as f64, (k / width) as f64);
            let at = geometry::apply(&to_chart, at);
            let within = |c: Point, size: Point| {
                (at.x - c.x).abs() < size.x / 2.0 && (at.y - c.y).abs() < size.y / 2.0
            };
            let patch = cells.iter().position(|c| within(c.center, c.size));
            let board = within(kind.size() / 2.0, kind.size().add_scalar(1.5));
            let color = match patch {
                Some(patch) => kind.patches()[patch].rgb.map(|v| v / 255.0),
                None if board => [0.08; 3],
                None => [0.6, 0.58, 0.55],
            };
            // Some noise.
            let noise = ((k * 7919) % 13) as f64 / 13.0 * 0.01;
            let [r, g, b] = change(color).map(|v| (v + noise).clamp(0.0, 1.0) as f32);
            [r, g, b, 1.0]
        })
        .collect()
}

fn close(found: [[f64; 2]; 4], expected: [[f64; 2]; 4], by: f64) {
    for (f, e) in found.iter().zip(expected) {
        assert!((point(*f) - point(e)).norm() < by, "{found:?} {expected:?}");
    }
}

#[test]
fn charts_are_found_any_way_up() {
    let size = (640, 480);
    let corners = [
        [130.0, 90.0],
        [500.0, 120.0],
        [480.0, 370.0],
        [150.0, 350.0],
    ];
    for turn in 0..4 {
        let corners = std::array::from_fn(|k| corners[(k + turn) % 4]);
        let image = picture(ChartKind::Classic, size, corners, |c| c);
        let found = detect(&image, size, ChartKind::Classic, 1);
        let [found] = &found[..] else {
            panic!("{turn}: {found:?}");
        };
        // The outlines are only as exact as that.
        close(found.corners, corners, 8.0);
        assert_eq!(found.colors.len(), 24);
        for (found, patch) in found.colors.iter().zip(ChartKind::Classic.patches()) {
            for (f, e) in found.iter().zip(patch.rgb) {
                assert!((f - e / 255.0).abs() < 0.015, "{found:?} {patch:?}");
            }
        }
    }
    let wall = vec![[0.5, 0.5, 0.5, 1.0]; size.0 * size.1];
    assert!(detect(&wall, size, ChartKind::Classic, 1).is_empty());
}

#[test]
fn other_charts_are_found_and_measured() {
    let size = (1300, 1000);
    let corners = [
        [80.0, 90.0],
        [1210.0, 120.0],
        [1180.0, 900.0],
        [100.0, 880.0],
    ];
    for kind in [ChartKind::DigitalSg, ChartKind::Vinyl] {
        let image = picture(kind, size, corners, |c| c);
        let found = detect(&image, size, kind, 1);
        let [found] = &found[..] else {
            panic!("{kind:?}: {found:?}");
        };
        close(found.corners, corners, 15.0);
        assert_eq!(found.colors.len(), kind.patches().len());
        for (found, patch) in found.colors.iter().zip(kind.patches()) {
            for (f, e) in found.iter().zip(patch.rgb) {
                assert!(
                    (f - (e / 255.0).min(1.0)).abs() < 0.015,
                    "{kind:?} {found:?} {patch:?}"
                );
            }
        }
    }
}

fn to_srgb(v: f64) -> f64 {
    if v <= 0.0031308 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// A chart as a camera with other colors sees it.
fn seen(kind: ChartKind, matrix: Matrix3<f64>) -> Checker {
    let see = |rgb: [f64; 3]| {
        let color = RowVector3::from(rgb.map(|v| to_linear_f64(v / 255.0))) * matrix;
        [color.x, color.y, color.z].map(to_srgb)
    };
    Checker {
        corners: [[0.0, 0.0], [600.0, 0.0], [600.0, 400.0], [0.0, 400.0]],
        colors: kind.patches().iter().map(|p| see(p.rgb)).collect(),
        ..Checker::default()
    }
}

#[test]
fn corrected_colors_are_those_of_the_chart() {
    let camera = Matrix3::new(0.5, 0.05, 0.02, 0.1, 0.6, 0.06, 0.01, 0.08, 0.4);
    for kind in [ChartKind::Classic, ChartKind::DigitalSg] {
        let checker = seen(kind, camera);
        let correction = correction(&[(&checker, 1.0)], Method::Full).unwrap();
        let mut off = 0.0;
        for (color, patch) in checker.colors.iter().zip(kind.patches()) {
            let [r, g, b] = color.map(|v| to_linear_f64(v) as f32);
            let out = correction.apply([r, g, b, 0.3]);
            assert_eq!(out[3], 0.3);
            for (v, expected) in out.iter().zip(patch.rgb) {
                off += (to_srgb(f64::from(*v)) - expected / 255.0).abs();
            }
        }
        // The chart's colors in CIE L*a*b* are not quite those in sRGB.
        let off = off / (3 * checker.colors.len()) as f64;
        assert!(off < 0.02, "{kind:?} {off}");
    }
}

#[test]
fn the_gray_patch_gets_its_value() {
    let camera = Matrix3::from_diagonal(&nalgebra::Vector3::new(0.5, 0.8, 0.3));
    let checker = seen(ChartKind::Classic, camera);
    let gray = checker.colors[21].map(|v| to_linear_f64(v) as f32);
    let gray = [gray[0], gray[1], gray[2], 1.0];
    let target = 0.1946;
    let of = |method| correction(&[(&checker, 1.0)], method).unwrap().apply(gray);
    let [r, g, b, _] = of(Method::WhiteBalance);
    assert!([r, g, b].iter().all(|v| (v - target).abs() < 1e-3));
    let [r, g, b, _] = of(Method::Luminance);
    assert!((0.2126 * r + 0.7152 * g + 0.0722 * b - target).abs() < 1e-3);
    assert!((r / g - gray[0] / gray[1]).abs() < 1e-5);
}

#[test]
fn what_cannot_be_used_is_refused() {
    let classic = seen(ChartKind::Classic, Matrix3::identity());
    let vinyl = seen(ChartKind::Vinyl, Matrix3::identity());
    assert!(correction(&[], Method::Full).is_err());
    assert!(correction(&[(&classic, 1.0), (&vinyl, 1.0)], Method::Full).is_err());
    let black = Checker {
        colors: vec![[0.0; 3]; 24],
        ..classic.clone()
    };
    assert!(correction(&[(&black, 1.0)], Method::WhiteBalance).is_err());
    let white = Checker {
        colors: vec![[1.0; 3]; 24],
        ..classic.clone()
    };
    assert!(correction(&[(&white, 1.0)], Method::Full).is_err());
    // The frontal view of half the image.
    assert!((classic.weight((600, 800)) - 0.5).abs() < 1e-12);
}

#[test]
fn files_keep_the_charts() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp/test-output/color-checkers");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("ccheckers.json");
    let checker = Checker {
        image: "a \"b\".jpg".into(),
        view: "12".into(),
        body_serial_number: "x".into(),
        transform: [[1.5, 0.1, 3.0], [0.0, 1.0 / 3.0, 2.0], [1e-7, 0.0, 1.0]],
        ..seen(ChartKind::Vinyl, Matrix3::identity())
    };
    write(&path, &[checker.clone(), checker.clone()]).unwrap();
    assert_eq!(read(&path).unwrap(), [checker.clone(), checker]);
    std::fs::write(&path, r#"{"checkers": ""}"#).unwrap();
    assert!(read(&path).unwrap().is_empty());
    std::fs::write(&path, r#"{"checkers": [{"positions": []}]}"#).unwrap();
    assert!(read(&path).is_err());
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn outlines_go_around_areas_and_holes() {
    let rows = [
        "........", //
        ".#####..", //
        ".#...#..", //
        ".#####.#", //
        "........",
    ];
    let mask: Vec<bool> = rows
        .iter()
        .flat_map(|r| r.chars().map(|c| c == '#'))
        .collect();
    let found = find_contours(&mask, (8, 5), |points| Some(points.to_vec()));
    // The single pixel comes last in the image, the hole after what is around it.
    assert_eq!(found[0], [[7, 3]]);
    assert_eq!(found[1].len(), 8);
    assert_eq!(found[2].len(), 12);
    assert_eq!(found[2][..3], [[1, 1], [1, 2], [1, 3]]);

    let points: Vec<Point> = (found[2].iter())
        .map(|&[x, y]| Vector2::new(f64::from(x), f64::from(y)))
        .collect();
    assert_eq!(area(&points), 8.0);
    let corners = simplify(&points, 0.5);
    assert_eq!(corners.len(), 4);
    assert!(is_convex(&corners));
}

#[test]
fn regions_have_the_pixels_of_polygons() {
    let square = Region::convex(&[[2, 1], [4, 1], [4, 3], [2, 3]], (10, 10)).unwrap();
    assert_eq!(square.pixels().count(), 9);
    let cut = Region::convex(&[[-3, -3], [1, -3], [1, 1], [-3, 1]], (10, 10)).unwrap();
    let pixels: Vec<_> = cut.pixels().collect();
    assert_eq!(pixels, [(0, 0), (1, 0), (0, 1), (1, 1)]);
    assert!(Region::convex(&[[-9, -9], [-5, -9], [-5, -5]], (10, 10)).is_none());
}
