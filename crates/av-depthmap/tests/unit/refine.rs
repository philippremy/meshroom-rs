use super::*;

#[test]
fn thickness_is_the_average_distance_to_valid_neighbours() {
    // A plane that is one deeper per column: its neighbours are 1, 2 and 3 away ...
    let depth: Vec<f32> = (0..5 * 5).map(|i| (i % 5) as f32 + 1.0).collect();
    let mut thickness = vec![0.5; 25];
    smooth_thickness(&depth, &mut thickness, (5, 5), 1.0, 10.0);
    // ... in the middle, the eight neighbours are 1 (x4), 1 (x2 above and below) and
    // 1 away again in the rows, so the distance is 1 on two sides and 0 above and below:
    // clamped to at least the thickness, 0.5.
    let middle = thickness[2 * 5 + 2];
    assert!((middle - (6.0 * 1.0 + 2.0 * 0.5) / 8.0).abs() < 1e-6);
}

#[test]
fn a_pixel_with_too_few_neighbours_keeps_its_thickness() {
    let mut depth = vec![-1.0; 9];
    depth[4] = 2.0;
    depth[0] = 2.0;
    depth[1] = 2.0;
    let mut thickness = vec![0.3; 9];
    smooth_thickness(&depth, &mut thickness, (3, 3), 1.0, 2.0);
    assert_eq!(thickness[4], 0.3);
    // And a pixel without a depth is not touched either.
    assert_eq!(thickness[8], 0.3);
}

#[test]
fn thickness_is_clamped_between_the_inflates() {
    let mut depth = vec![1.0; 9];
    depth[3] = 100.0;
    let mut thickness = vec![1.0; 9];
    smooth_thickness(&depth, &mut thickness, (3, 3), 2.0, 3.0);
    // The centre is 1: eight neighbours, seven at no distance (raised to 2), one far
    // (limited to 3).
    assert!((thickness[4] - (7.0 * 2.0 + 3.0) / 8.0).abs() < 1e-6);
}

#[test]
fn the_window_finds_the_depth_the_volume_favours() {
    let client = crate::backend::test_client();
    // Two pixels, five depths: the first agrees at the fourth, the second nowhere.
    let (half_depths, subsamples, planes) = (2u32, 3u32, 5usize);
    let mut volume = vec![f16::ZERO; 2 * planes];
    volume[3 * 2] = f16::from_f32(1.0);
    let volume = client.create_from_slice(f16::as_bytes(&volume));
    let upscaled = upload(&client, &[2.0, 0.3, 2.0, 0.3]);
    let table_len = 2 * subsamples * half_depths * 2 + 1;
    let weights = client.empty(table_len as usize * size_of::<f32>());
    let out = client.empty(4 * size_of::<f32>());
    weights_kernel::launch(
        &client,
        CubeCount::new_1d(table_len.div_ceil(64)),
        CubeDim::new_1d(64),
        arg(&weights, table_len as usize),
        table_len,
        1.0 / (2.0 * 4.0f32 * 4.0),
    );
    best_depth_kernel::launch(
        &client,
        CubeCount::new_2d(1, 1),
        CubeDim::new_2d(8, 8),
        arg(&volume, 2 * planes),
        arg(&upscaled, 4),
        arg(&weights, table_len as usize),
        arg(&out, 4),
        BestLaunch::new(2, 1, half_depths, subsamples),
        planes as u32,
    );
    let out = download(&client, &out);
    // One depth further than the middle: a step of 0.3.
    assert!((out[0] - 2.3).abs() < 1e-5, "{out:?}");
    assert!(out[1] < -0.9, "{out:?}");
    // Without any, the depth stays and the similarity is the worst.
    assert_eq!(out[2], 2.0);
    assert_eq!(out[3], 0.0);
}
