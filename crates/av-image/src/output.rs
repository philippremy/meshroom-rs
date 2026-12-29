//! Writing the image a program made in any format, as upstream's `writeImage` does.

use std::collections::BTreeMap;
use std::path::Path;

use rayon::prelude::*;

use crate::color::NO_CONVERSION;
use crate::pixels::weigh;
use crate::write::{Look, write_exr_pixels, write_plain};
use crate::{Attribute, ColorConfig, Error, Packing, RgbaImage, Storage};

/// Which channels a file gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channels {
    Rgba,
    Rgb,
    Gray,
}

/// How to write an image.
#[derive(Clone, Debug)]
pub struct Output<'a> {
    pub channels: Channels,
    /// The color space of the pixels, and the one to write them in: names `color_space` gives.
    pub from: &'a str,
    /// `None` for the usual one of the format: sRGB in JPEG and PNG, else linear.
    pub to: Option<&'a str>,
    /// Only for EXR: how rows are compressed, and what else is in the header. The color space
    /// is added.
    pub packing: Packing,
    pub attributes: BTreeMap<String, Attribute>,
    pub pixel_aspect_ratio: f32,
    /// From 1 to 100.
    pub jpeg_quality: u8,
}

/// Writes an image in the format its extension names: EXR, JPEG, PNG or TIFF. `storage` makes
/// the values fit an EXR file and says how it holds them. Only EXR files have attributes, so
/// only they say what color space they are in.
pub fn write_image(
    path: &Path,
    image: RgbaImage,
    output: Output,
    storage: impl FnOnce(&mut [f32]) -> Storage,
    colors: &ColorConfig,
) -> Result<(), Error> {
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    let is = |names: &[&str]| names.iter().any(|&name| extension == name);
    let (exr, usual) = if is(&["exr"]) {
        (true, "linear")
    } else if is(&["jpg", "jpeg", "png"]) {
        (false, "srgb")
    } else if is(&["tif", "tiff"]) {
        (false, "linear")
    } else {
        return Err(Error::UnsupportedOutput(path.to_owned()));
    };
    let kept = |name: &str| name.eq_ignore_ascii_case(NO_CONVERSION);
    let to = output.to.unwrap_or(usual);
    let to = if kept(to) { output.from } else { to };

    let RgbaImage {
        width,
        height,
        mut pixels,
    } = image;
    let size = (width, height);
    let count = match output.channels {
        Channels::Rgba => 4,
        Channels::Rgb => 3,
        Channels::Gray => {
            (pixels.par_iter_mut()).for_each(|p| *p = [weigh([p[0], p[1], p[2]]); 4]);
            1
        }
    };
    if !kept(output.from) && !to.eq_ignore_ascii_case(output.from) {
        colors.convert_visible(path, output.from, to, size, count == 4, &mut pixels)?;
    }
    if !exr {
        return write_plain(path, size, &pixels, count, output.jpeg_quality);
    }
    let mut attributes = output.attributes;
    let space = Attribute::Text(to.to_owned());
    attributes.insert("AliceVision:ColorSpace".to_owned(), space);
    let storage = storage(pixels.as_flattened_mut());
    let look = Look {
        windows: None,
        packing: output.packing,
        pixel_aspect_ratio: output.pixel_aspect_ratio,
    };
    write_exr_pixels(path, size, &pixels, count, storage, &attributes, look)
}

#[cfg(test)]
mod tests {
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
}
