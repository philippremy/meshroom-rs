use super::*;
use crate::{read_rgba_in, read_spec};

fn output(channels: Channels, packing: Packing) -> Output<'static> {
    Output {
        channels,
        from: "linear",
        to: Some("linear"),
        packing,
        attributes: BTreeMap::new(),
        pixel_aspect_ratio: 1.5,
        jpeg_quality: 100,
    }
}

#[test]
fn images_read_back_as_written() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-output");
    std::fs::create_dir_all(&folder).unwrap();
    // More rows than any compression takes together.
    let (width, height) = (40, 300);
    let image = RgbaImage {
        width,
        height,
        pixels: (0..width * height)
            .map(|k| {
                let (x, y) = ((k % width) as f32, (k / width) as f32);
                [x / 40.0, y / 300.0, 0.5, 1.0]
            })
            .collect(),
    };
    let colors = ColorConfig::empty();
    let check = |name: &str, output: Output, storage: Storage, tolerance: f32| {
        let path = folder.join(name);
        let gray = output.channels == Channels::Gray;
        write_image(&path, image.clone(), output, |_| storage, &colors).unwrap();
        let found = read_rgba_in(&path, NO_CONVERSION, &colors).unwrap();
        assert_eq!((found.width, found.height), (width, height));
        for (a, b) in image.pixels.iter().zip(&found.pixels) {
            let [r, g, blue, alpha] = *a;
            let a = if gray {
                let v = weigh([r, g, blue]);
                [v, v, v, 1.0]
            } else {
                [r, g, blue, alpha]
            };
            for (a, b) in a.iter().zip(b) {
                assert!((a - b).abs() <= tolerance, "{name}: {a} {b}");
            }
        }
    };
    for (k, packing) in [
        Packing::None,
        Packing::Rle,
        Packing::Zip,
        Packing::Zips,
        Packing::Piz,
    ]
    .into_iter()
    .enumerate()
    {
        for channels in [Channels::Rgba, Channels::Rgb, Channels::Gray] {
            let name = format!("{k}-{channels:?}.exr");
            check(&name, output(channels, packing), Storage::Float, 0.0);
        }
    }
    for (k, packing) in [
        Packing::Pxr24,
        Packing::B44,
        Packing::B44a,
        Packing::Dwaa(0),
        Packing::Dwab(90),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("lossy-{k}.exr");
        check(&name, output(Channels::Rgba, packing), Storage::Half, 0.02);
    }
    for channels in [Channels::Rgba, Channels::Rgb, Channels::Gray] {
        let set = || output(channels, Packing::Zip);
        check(&format!("{channels:?}.png"), set(), Storage::Float, 1e-5);
        check(&format!("{channels:?}.jpg"), set(), Storage::Float, 0.02);
        check(&format!("{channels:?}.tif"), set(), Storage::Float, 0.0);
    }

    let spec = read_spec(&folder.join("2-Rgba.exr")).unwrap();
    assert_eq!(spec.metadata["AliceVision:ColorSpace"], "linear");
    assert_eq!(spec.metadata["PixelAspectRatio"], "1.5");
    let refused = write_image(
        &folder.join("a.webp"),
        image.clone(),
        output(Channels::Rgb, Packing::Zip),
        |_| Storage::Float,
        &colors,
    );
    assert!(matches!(refused, Err(Error::UnsupportedOutput(_))));
}
