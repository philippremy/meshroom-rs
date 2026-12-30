use super::*;

/// The kernel's arithmetic, done on the CPU: every operation in half precision, rounded once.
fn halved(source: &[f16], width: usize, height: usize) -> Vec<f16> {
    let (new_width, new_height) = (width.div_ceil(2), height.div_ceil(2));
    let mix = |x: f16, y: f16, w: f16| x + (y - x) * w;
    let sample = |u: f32, v: f32, channel: usize| {
        let x = (u * width as f32).clamp(0.0, (width - 1) as f32 - 0.0001);
        let y = (v * height as f32).clamp(0.0, (height - 1) as f32 - 0.0001);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (f16::from_f32(x - x0), f16::from_f32(y - y0));
        let at = |dx, dy| source[((y0 as usize + dy) * width + x0 as usize + dx) * 4 + channel];
        mix(mix(at(0, 0), at(1, 0), fx), mix(at(0, 1), at(1, 1), fx), fy)
    };
    let weights = gauss_square(RADIUS);
    let total = f16::from_f32(weights.iter().sum());
    let mut out = Vec::new();
    for y in 0..new_height as i32 {
        for x in 0..new_width as i32 {
            for channel in 0..4 {
                let mut sum = f16::ZERO;
                for (k, &weight) in weights.iter().enumerate() {
                    let u = (x + k as i32 % 5 - 2) as f32 * (1.0 / new_width as f32);
                    let v = (y + k as i32 / 5 - 2) as f32 * (1.0 / new_height as f32);
                    sum += sample(u, v, channel) * f16::from_f32(weight);
                }
                out.push(sum / total);
            }
        }
    }
    out
}

#[test]
fn levels_match_the_same_filter_on_the_cpu() {
    let client = crate::backend::test_client();
    let (mut width, mut height) = (37usize, 22usize);
    // Values that differ from pixel to pixel, so that rounding has something to do.
    let linear: Vec<f32> = (0..width * height * 4)
        .map(|i| ((i * 7919) % 1009) as f32 / 1009.0)
        .collect();
    let pyramid = Pyramid::build(&client, &linear, width as u32, height as u32, 4);
    let got = pyramid.read(&client);
    let mut level: Vec<f16> = linear
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|p| cielab(p))
        .collect();
    let mut offset = 0;
    for number in 0..4 {
        let got_level = &got[offset..offset + level.len()];
        let worst = got_level
            .iter()
            .zip(&level)
            .map(|(a, b)| (a.to_f32() - b.to_f32()).abs())
            .fold(0.0f32, f32::max);
        // Metal rounds every half-precision operation as upstream's CPU does. Vulkan is
        // not known to, and does not: values move by a few half-precision steps on the
        // 0..255 scale (measured up to 0.5 on KosmicKrisp, cause not found).
        let allowed = if client.name().contains("metal") {
            0.0
        } else {
            1.0
        };
        assert!(
            worst <= allowed,
            "level {number}: values differ by up to {worst}, {allowed} is allowed"
        );
        offset += level.len();
        level = halved(&level, width, height);
        (width, height) = (width.div_ceil(2), height.div_ceil(2));
    }
    assert_eq!(offset, got.len());
}
