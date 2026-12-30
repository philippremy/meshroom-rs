use super::*;

const OPTIONS: Options = Options {
    block_size: 64,
    radius: 5,
    max_count: 7,
    quantization: 1024,
    seed: Mt19937::DEFAULT_SEED,
    grid: false,
};

/// Flat squares of 16 pixels at three exposures.
fn images(width: usize, height: usize) -> Vec<Vec<[f32; 3]>> {
    [0.25, 0.5, 1.0]
        .iter()
        .map(|exposure| {
            (0..width * height)
                .map(|i| {
                    let square = (i / width / 16) * 7 + (i % width) / 16;
                    let light = (square % 40) as f32 / 30.0;
                    [light, light * 0.9, light * 0.8].map(|v| (v * exposure).min(1.0))
                })
                .collect()
        })
        .collect()
}

fn brackets(images: &[Vec<[f32; 3]>]) -> Vec<Bracket<'_>> {
    images
        .iter()
        .enumerate()
        .map(|(k, pixels)| Bracket {
            view: k as IndexT + 10,
            exposure: [0.25, 0.5, 1.0][k],
            pixels,
        })
        .collect()
}

#[test]
fn samples_are_limited_and_usable() {
    let size = (200, 150);
    let images = images(size.0, size.1);
    let samples = extract(&brackets(&images), size, &OPTIONS).unwrap();
    assert!(!samples.is_empty());
    let mut places = BTreeSet::new();
    for sample in &samples {
        assert!(places.insert((sample.x, sample.y)));
        assert!(sample.descriptions.len() >= 2);
        assert!(sample.x >= 6 && sample.x < 195 && sample.y >= 6 && sample.y < 145);
        for pair in sample.descriptions.windows(2) {
            assert!(pair[0].exposure < pair[1].exposure);
            assert!(pair[0].color[0] < pair[1].color[0] && pair[1].color[0] <= 0.99);
        }
    }
    let again = extract(&brackets(&images), size, &OPTIONS).unwrap();
    assert_eq!(samples, again);
    // The size of the blocks only matters for the rounding.
    let other = Options {
        block_size: 41,
        ..OPTIONS
    };
    let other = extract(&brackets(&images), size, &other).unwrap();
    let places = |s: &[Sample]| -> Vec<(u64, u64)> { s.iter().map(|s| (s.x, s.y)).collect() };
    assert_eq!(places(&samples), places(&other));
}

#[test]
fn small_images_and_blocks() {
    for size in [(1, 1), (11, 30), (13, 13), (75, 12)] {
        let images = images(size.0, size.1);
        extract(&brackets(&images), size, &OPTIONS).unwrap();
    }
    let options = Options {
        block_size: 11,
        ..OPTIONS
    };
    assert!(matches!(
        extract(&[], (30, 30), &options),
        Err(Error::BlockSize(11))
    ));
}

#[test]
fn the_grid_stays_inside() {
    for (width, height) in [(33, 33), (65, 65), (640, 480), (480, 640), (1, 9), (17, 16)] {
        for_grid(width, height, |x, y| assert!(x < width && y < height));
    }
    let mut count = 0;
    for_grid(640, 480, |_, _| count += 1);
    assert!(count > 400);
}

#[test]
fn files() {
    let size = (100, 60);
    let images = images(size.0, size.1);
    let options = Options {
        grid: true,
        ..OPTIONS
    };
    let samples = extract(&brackets(&images), size, &options).unwrap();
    assert!(samples.iter().all(|s| s.descriptions.len() == 3));
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/tests");
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("hdr_samples.dat");
    write(&path, &samples).unwrap();
    assert_eq!(read(&path).unwrap(), samples);
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), 8 + samples.len() * (24 + 3 * 32));
    assert!(parse(&bytes[..bytes.len() - 1]).is_none());
}

#[test]
fn selections_are_reduced() {
    let size = (200, 150);
    let images = images(size.0, size.1);
    let samples = extract(&brackets(&images), size, &OPTIONS).unwrap();
    let mut selection = Selection::new(1024, 1);
    selection.add(0, &samples);
    selection.add(1, &samples[..3]);
    assert_eq!(selection.used(0, &samples), samples);
    assert_eq!(selection.used(1, &samples).len(), 3);
    selection.reduce(0);
    assert!(selection.used(0, &samples).is_empty());
}
