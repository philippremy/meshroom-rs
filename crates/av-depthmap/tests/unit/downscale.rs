use super::*;

#[test]
fn equals_the_cpu_filter_in_one_dispatch_or_several() {
    let client = crate::backend::test_client();
    for (width, height, factor) in [(61, 43, 2), (97, 50, 8), (40, 27, 3)] {
        // Values that differ from pixel to pixel, below zero and above one among them.
        let pixels: Vec<f32> = (0..width * height * 4)
            .map(|i| ((i * 7919) % 1009) as f32 / 251.0 - 1.0)
            .collect();
        let (want, new_width, new_height) = av_image::downscale(&pixels, width, height, 4, factor);
        let columns = Taps::new(width, new_width);
        let rows = Taps::new(height, new_height);
        for lines in [new_height, 3] {
            let got = in_bands(&client, &pixels, width, height, &columns, &rows, lines);
            assert!(
                got.iter()
                    .map(|v| v.to_bits())
                    .eq(want.iter().map(|v| v.to_bits())),
                "{width}x{height} by {factor}, {lines} rows at a time"
            );
        }
    }
}
