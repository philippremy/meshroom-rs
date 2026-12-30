use super::*;

fn gradient(width: usize, height: usize) -> Image3 {
    Image3 {
        width,
        height,
        pixels: (0..width * height)
            .map(|i| {
                let (x, y) = ((i % width) as f32, (i / width) as f32);
                [x, y, x + y]
            })
            .collect(),
    }
}

#[test]
fn interpolation_is_exact_at_pixels_and_linear_between_them() {
    let image = gradient(8, 8);
    assert_eq!(interpolate(&image, 3.0, 2.0), [2.0, 3.0, 5.0]);
    let middle = interpolate(&image, 3.5, 2.25);
    assert!((middle[0] - 2.25).abs() < 1e-6 && (middle[1] - 3.5).abs() < 1e-6);
    // At the last column the pixel before it is used, and the position goes past it.
    assert_eq!(interpolate(&image, 0.0, 7.0), [7.0, 0.0, 7.0]);
}

#[test]
fn the_bands_of_a_flat_image_are_nothing_but_the_smallest_flat() {
    let image = Image3 {
        width: 64,
        height: 48,
        pixels: vec![[0.5, 0.25, 0.75]; 64 * 48],
    };
    let pyramid = laplacian_pyramid(&image, 3, 4);
    assert_eq!(
        pyramid
            .iter()
            .map(|i| (i.width, i.height))
            .collect::<Vec<_>>(),
        [(64, 48), (16, 12), (4, 3)]
    );
    for band in &pyramid[..2] {
        assert!(band.pixels.iter().flatten().all(|v| v.abs() < 1e-5));
    }
    assert!(pyramid[2].pixels.iter().all(|p| (p[0] - 0.5).abs() < 1e-5));
    // One band is the image itself.
    assert_eq!(laplacian_pyramid(&image, 1, 4)[0].pixels, image.pixels);
}

#[test]
fn a_pixel_is_in_a_triangle_up_to_half_a_pixel_outside_it() {
    let triangle = [
        Vector2::new(2.0, 2.0),
        Vector2::new(10.0, 2.0),
        Vector2::new(2.0, 10.0),
    ];
    assert!(in_triangle(&triangle, 3, 3).is_some());
    // A pixel centre at (1.5, 5.5) is half a pixel from the side.
    assert!(in_triangle(&triangle, 1, 5).is_some());
    assert!(in_triangle(&triangle, 0, 5).is_none());
    // The weights of its third and second corner at a pixel inside.
    let (l3, l2) = in_triangle(&triangle, 5, 2).expect("inside");
    assert!((l3 - 0.5 / 8.0).abs() < 1e-12 && (l2 - 3.5 / 8.0).abs() < 1e-12);
}

#[test]
fn padding_spreads_a_colour_as_far_as_asked() {
    let side = 40;
    let mut accumulator = Accumulator::new(side, 1);
    let centre = (20 * side + 20) * 4;
    accumulator.data[centre..centre + 4].copy_from_slice(&[0.2, 0.4, 0.6, 1.0]);
    pad(&mut accumulator, 5);
    let at = |x: usize, y: usize| {
        let i = (y * side + x) * 4;
        (accumulator.data[i], accumulator.data[i + 3])
    };
    // Beside it, then a few pixels away along a side, but not further than the reach.
    // Padded texels carry the colour and a negative count.
    assert_eq!(at(21, 20).0, 0.2);
    assert!(at(21, 20).1 < 0.0);
    assert_eq!(at(24, 20).0, 0.2);
    assert_eq!(at(19, 20).0, 0.2);
    assert_eq!(at(30, 20).0, 0.0);
    assert_eq!(at(20, 20), (0.2, 1.0));
}

#[test]
fn contributions_are_cut_at_the_edge_of_the_texture_rows() {
    // A small accumulator, drawn into by one triangle that covers a few texels: only the
    // texels of the triangle get weight, and each in the row the texture puts it in.
    let side = 16;
    let mut accumulator = Accumulator::new(side, 1);
    let triangle = [
        Vector2::new(2.0, 3.0),
        Vector2::new(6.0, 3.0),
        Vector2::new(2.0, 7.0),
    ];
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            if in_triangle(&triangle, x, y).is_some() {
                let row = side - 1 - y as usize;
                accumulator.data[(row * side + x as usize) * 4 + 3] += 1.0;
            }
        }
    }
    // The texture is upside down: the triangle is nearer the bottom rows.
    let top: f32 = accumulator.data[..side * 4 * 4].iter().sum();
    assert_eq!(top, 0.0);
    assert!(accumulator.data.iter().sum::<f32>() > 0.0);
}
