use super::*;

const SIZE: (usize, usize) = (168, 126);

/// Looks at a wall at z = 4 from the side, turned towards it. Its lower quarter is
/// measured; the network's depths are off by a factor and bent.
fn wall(x: f64, angle: f64, factor: f64, bend: f64, measured: bool) -> (Image, Vec<f32>) {
    let (width, height) = SIZE;
    let turn = nalgebra::Rotation3::from_axis_angle(&Vector3::y_axis(), angle).into_inner();
    let calibration = Matrix3::new(150.0, 0.0, 84.0, 0.0, 150.0, 63.0, 0.0, 0.0, 1.0);
    let pixel_to_ray = turn * calibration.try_inverse().unwrap();
    let mut truth = Vec::new();
    for i in 0..width * height {
        let ray = pixel_to_ray * Vector3::new((i % width) as f64, (i / width) as f64, 1.0);
        truth.push((4.0 / ray.z) as f32);
    }
    let estimated = (truth.iter().enumerate())
        .map(|(i, &d)| {
            let (x, y) = ((i % width) as f64 / 168.0, (i / width) as f64 / 126.0);
            (f64::from(d) * factor * (bend * (y * y + 0.5 * x * y)).exp()) as f32
        })
        .collect();
    let keep = |i: usize| measured && i / width > height * 3 / 4;
    let image = Image {
        width,
        height,
        estimated,
        measured: (truth.iter().enumerate())
            .map(|(i, &d)| if keep(i) { d } else { 0.0 })
            .collect(),
        pixel_to_ray,
        to_pixel: calibration * turn.transpose(),
        center: Vector3::new(x, 0.0, 0.0),
    };
    (image, truth)
}

#[test]
fn bent_depths_are_fitted() {
    // The last has nothing measured and is sized by the others.
    let (images, truths): (Vec<_>, Vec<_>) = [
        wall(-1.2, 0.3, 0.50, 0.05, true),
        wall(-0.4, 0.1, 0.52, -0.04, true),
        wall(0.4, -0.1, 0.49, 0.03, true),
        wall(1.2, -0.3, 0.51, -0.05, true),
        wall(0.0, 0.0, 0.50, 0.04, false),
    ]
    .into_iter()
    .unzip();
    let fitted = fit(&images, 2, 0.01, |_| {}).unwrap();
    for (i, (fitted, truth)) in fitted.iter().zip(&truths).enumerate() {
        let trusted = fitted.trusted.iter().filter(|&&t| t).count();
        assert!(trusted * 10 > truth.len() * 7, "{i}: {trusted}");
        let mut errors: Vec<f32> = (0..truth.len())
            .filter(|&p| fitted.trusted[p])
            .map(|p| (fitted.depth[p] / truth[p] - 1.0).abs())
            .collect();
        errors.sort_by(f32::total_cmp);
        let (half, most) = (errors[errors.len() / 2], errors[errors.len() * 95 / 100]);
        assert!(half < 0.004 && most < 0.015, "{i}: {half} {most}");
    }
}

#[test]
fn blurring_keeps_the_sum() {
    let mut map = vec![0.0; 40 * 30];
    map[15 * 40 + 20] = 1.0;
    blur(&mut map, 40, 3);
    assert!((map.iter().sum::<f32>() - 1.0).abs() < 1e-5);
    assert!((map[15 * 40 + 18] - map[15 * 40 + 22]).abs() < 1e-7);
    assert!((map[13 * 40 + 20] - map[17 * 40 + 20]).abs() < 1e-7);
}

#[test]
fn what_others_measured_is_covered() {
    let images = [-0.4, 0.0, 0.4].map(|x| wall(x, -x / 4.0, 0.5, 0.0, x != 0.0).0);
    let fitted = fit(&images, 1, 0.01, |_| {}).unwrap();
    let at = |x: usize, y: usize| fitted[1].covered[y * SIZE.0 + x];
    assert!(at(84, 110) && !at(84, 60));
}

#[test]
fn nothing_measured_is_not_fitted() {
    let images = [
        wall(-0.4, 0.1, 0.5, 0.0, false).0,
        wall(0.4, -0.1, 0.5, 0.0, false).0,
    ];
    assert!(fit(&images, 1, 0.01, |_| {}).is_none());
}

#[test]
fn edges_and_the_sky_are_not_trusted() {
    let mut images: Vec<_> = [-0.4, 0.0, 0.4]
        .map(|x| wall(x, -x / 4.0, 0.5, 0.0, true).0)
        .into();
    let sky = 40 * SIZE.0 + 80;
    images[1].estimated[sky] = f32::INFINITY;
    let fitted = fit(&images, 1, 0.01, |_| {}).unwrap();
    assert!(!fitted[1].trusted[sky] && !fitted[1].trusted[sky + 1]);
    assert!(fitted[1].trusted[sky + 5]);
}
