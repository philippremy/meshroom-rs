use super::*;

const SETTINGS: FilterSettings = FilterSettings {
    tolerance: 2.0,
    ball: 0,
    ball_weak: 0,
    min_consistent: 3,
    min_consistent_weak: 4,
};

/// A camera at `x` looking along z, 64 pixels square.
fn camera_at(view: u32, x: f64) -> Camera {
    let projection = nalgebra::Matrix3x4::new(
        100.0,
        0.0,
        32.0,
        -100.0 * x,
        0.0,
        100.0,
        32.0,
        0.0,
        0.0,
        0.0,
        1.0,
        0.0,
    );
    Camera::new(view, "".into(), 1, (64, 64), projection).unwrap()
}

/// The distance from the camera to the plane z = 5 at each pixel; `scale` spoils it.
fn plane(camera: &Camera, scale: f32) -> Vec<f32> {
    (0..64 * 64)
        .map(|i| {
            let pixel = Vector2::new((i % 64) as f64, (i / 64) as f64);
            (camera.ray(pixel).norm() * 5.0) as f32 * scale
        })
        .collect()
}

#[test]
fn each_view_counts_for_itself() {
    let cameras = [
        camera_at(0, 0.0),
        camera_at(1, 0.8),
        camera_at(2, -0.8),
        camera_at(3, 0.4),
    ];
    let depths = [
        plane(&cameras[0], 1.0),
        plane(&cameras[1], 1.0),
        plane(&cameras[2], 1.0),
        // This one sees the plane twice as far.
        plane(&cameras[3], 2.0),
    ];
    let similarity = vec![-0.5; 64 * 64];
    let view = |i: usize| ViewMaps {
        camera: &cameras[i],
        width: 64,
        height: 64,
        depth: &depths[i],
        similarity: &similarity,
    };
    let settings = FilterSettings {
        ball: 1,
        ..SETTINGS
    };
    let counts = consistent_views(&view(0), &[view(1), view(3), view(2)], &settings);
    // Where the other views see the plane, two of the three agree, whatever their order.
    let middle = counts[32 * 64 + 32];
    assert_eq!(middle, 2);
    let counts = consistent_views(&view(0), &[view(1), view(3)], &settings);
    assert_eq!(counts[32 * 64 + 32], 1);
}

fn run(count: u8, depth: f32, similarity: f32) -> (f32, f32) {
    let (mut d, mut s) = ([depth], [similarity]);
    filter(&mut d, &mut s, &[count], &SETTINGS);
    (d[0], s[0])
}

#[test]
fn a_strong_depth_needs_the_views_asked_for() {
    // Three views in all: this one and two that agree.
    assert_eq!(run(2, 5.0, -0.5), (5.0, -0.5));
    assert_eq!(run(1, 5.0, -0.5), (-1.0, 1.0));
}

#[test]
fn a_weak_depth_with_enough_views_becomes_strong() {
    assert_eq!(run(3, 5.0, 1.0), (5.0, -1.0));
    assert_eq!(run(4, 5.0, 1.5), (5.0, -0.5));
    // With fewer, it stays weak, unless one view only agrees.
    assert_eq!(run(2, 5.0, 1.0), (5.0, 1.0));
    assert_eq!(run(1, 5.0, 1.0), (-1.0, 1.0));
    assert_eq!(run(0, 5.0, 1.0), (-1.0, 1.0));
}

#[test]
fn a_masked_depth_stays() {
    assert_eq!(run(0, -2.0, 1.0), (-2.0, 1.0));
}
