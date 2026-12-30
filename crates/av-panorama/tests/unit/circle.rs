use super::*;

/// A patterned disc on black.
fn fisheye(width: usize, height: usize, circle: Circle, pattern: f64) -> GrayImage {
    let pixels = (0..width * height)
        .map(|k| {
            let p = Vector2::new((k % width) as f64, (k / width) as f64);
            let light = 0.6 + 0.3 * (p.x / pattern).sin() * (p.y / pattern).cos();
            let inside = (0.5 - circle.distance(&p) / 2.0).clamp(0.0, 1.0);
            (light * inside + 0.01) as f32
        })
        .collect();
    GrayImage {
        width,
        height,
        pixels,
    }
}

#[test]
fn the_circle_of_a_fisheye_is_found() {
    for (width, height, radius) in [(2400, 1600, 900.0), (900, 700, 320.0)] {
        let meant = Circle {
            center: Vector2::new(width as f64 / 2.0 + 23.0, height as f64 / 2.0 - 17.0),
            radius,
        };
        let mut detector = Detector::new(width, height);
        for pattern in [70.0, 45.0] {
            detector
                .add(fisheye(width, height, meant, pattern))
                .unwrap();
        }
        let found = detector.find(1, None).unwrap();
        assert!(
            (found.center - meant.center).norm() < 4.0 && (found.radius - radius).abs() < 4.0,
            "{found:?}, not {meant:?}"
        );
    }
    let flat = GrayImage {
        width: 600,
        height: 600,
        pixels: vec![0.5; 360_000],
    };
    let mut detector = Detector::new(600, 600);
    detector.add(flat.clone()).unwrap();
    assert!(matches!(detector.find(1, None), Err(Error::NotFound)));
    assert!(matches!(
        Detector::new(601, 600).add(flat),
        Err(Error::Sizes)
    ));
}
