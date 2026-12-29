//! Camera RAW files, developed as upstream does by default (`LibRawWhiteBalancing`): balanced
//! for the camera's white, demosaiced, and converted to linear light with sRGB's primaries,
//! without any exposure correction and not turned as their metadata says.
//!
//! Upstream uses LibRaw. This uses rawler, which is under the LGPL-2.1 and so only there with
//! the feature `lgpl`; without it, every file is refused.

use std::path::Path;

use crate::{Error, ImageSpec, RgbImage};

/// Linear colors from 0 to 1, row by row from the top.
pub(crate) struct Developed {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[f32; 3]>,
}

/// The picture the camera stored in a RAW file, if there is one: quick to read, but it can be
/// smaller than the image, or show a little more or less of it. Not turned as the metadata
/// says.
pub fn read_raw_preview(path: &Path) -> Result<Option<RgbImage>, Error> {
    imp::preview(path)
}

pub(crate) fn spec(path: &Path) -> Result<ImageSpec, Error> {
    imp::spec(path)
}

/// How a RAW file is developed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RawOptions {
    /// What the light is multiplied by, from 0.25 to 8. What gets brighter than white is cut.
    pub exposure: f32,
    /// Makes the image so bright that a hundredth of its pixels is white.
    pub auto_bright: bool,
}

impl Default for RawOptions {
    fn default() -> Self {
        Self {
            exposure: 1.0,
            auto_bright: false,
        }
    }
}

pub(crate) fn develop(path: &Path, options: RawOptions) -> Result<Developed, Error> {
    let options = RawOptions {
        exposure: options.exposure.clamp(0.25, 8.0),
        ..options
    };
    let mut image = imp::develop(path, options)?;
    if options.auto_bright {
        brighten(&mut image.pixels);
    }
    Ok(image)
}

/// LibRaw's automatic brightness: the brightest of the three levels that a hundredth of the
/// pixels exceed, each in one color, becomes white.
fn brighten(pixels: &mut [[f32; 3]]) {
    use rayon::prelude::*;

    const LEVELS: usize = 0x2000;
    let level = |v: f32| ((v * 65535.0) as usize >> 3).min(LEVELS - 1);
    let most = (pixels.len() as f64 * 0.01) as u64;
    let white = (0..3)
        .map(|c| {
            let mut histogram = vec![0u64; LEVELS];
            pixels.iter().for_each(|p| histogram[level(p[c])] += 1);
            let mut total = 0;
            (33..LEVELS)
                .rev()
                .find(|&k| {
                    total += histogram[k];
                    total > most
                })
                .unwrap_or(32)
        })
        .max()
        .unwrap_or(LEVELS);
    let scale = 65535.0 / (white * 8) as f32;
    (pixels.par_iter_mut().flatten()).for_each(|v| *v = (*v * scale).min(1.0));
}

#[cfg(not(feature = "lgpl"))]
mod imp {
    use super::*;

    fn refuse<T>(path: &Path) -> Result<T, Error> {
        Err(Error::Raw {
            path: path.to_owned(),
            message: "this build leaves out the RAW decoder (the feature `lgpl`)".to_owned(),
        })
    }

    pub fn preview(path: &Path) -> Result<Option<RgbImage>, Error> {
        refuse(path)
    }

    pub fn spec(path: &Path) -> Result<ImageSpec, Error> {
        refuse(path)
    }

    pub fn develop(path: &Path, _: RawOptions) -> Result<Developed, Error> {
        refuse(path)
    }
}

#[cfg(feature = "lgpl")]
mod imp {
    use std::collections::BTreeMap;

    use rawler::RawImage;
    use rawler::cfa::PlaneColor;
    use rawler::decoders::{Decoder, RawDecodeParams};
    use rawler::exif::Exif;
    use rawler::formats::tiff::{Rational, SRational};
    use rawler::imgop::chromatic_adaption::adapt_bradford;
    use rawler::imgop::matrix::{multiply, normalize, pseudo_inverse, transform_1d};
    use rawler::imgop::sensor::bayer::{bilinear::Bilinear4Channel, ppg::PPGDemosaic};
    use rawler::imgop::sensor::xtrans::markesteijn::XTransMarkesteijnDemosaic;
    use rawler::imgop::sensor::{Demosaic, SensorType};
    use rawler::imgop::xyz::{Illuminant, SRGB_TO_XYZ_D65};
    use rawler::imgop::{Dim2, Point, Rect};
    use rawler::pixarray::PixF32;
    use rawler::rawimage::{RawImageData, RawPhotometricInterpretation as Kind};
    use rawler::rawsource::RawSource;
    use rayon::prelude::*;

    use super::*;
    use crate::metadata::exif_tags::ratio;
    use crate::metadata::format::list;

    fn failed(path: &Path, message: impl ToString) -> Error {
        Error::Raw {
            path: path.to_owned(),
            message: message.to_string(),
        }
    }

    fn open(path: &Path) -> Result<(RawSource, Box<dyn Decoder>), Error> {
        let file = RawSource::new(path).map_err(|source| Error::io(path, source))?;
        let decoder = rawler::get_decoder(&file).map_err(|e| failed(path, e))?;
        Ok((file, decoder))
    }

    /// The part of the sensor that is the image: what the camera's own pictures show.
    fn area(raw: &RawImage) -> Result<Rect, &'static str> {
        if raw.fuji_rotation_width.is_some() {
            return Err("sensors with diagonal rows are not supported");
        }
        let whole = Rect::new(Point::new(0, 0), Dim2::new(raw.width, raw.height));
        let area = raw.crop_area.or(raw.active_area).unwrap_or(whole);
        let inside = area.p.x + area.d.w <= raw.width && area.p.y + area.d.h <= raw.height;
        Ok(if inside { area } else { whole })
    }

    pub fn preview(path: &Path) -> Result<Option<RgbImage>, Error> {
        let (file, decoder) = open(path)?;
        let params = RawDecodeParams::default();
        // What a camera leaves out, or rawler cannot read, is not an error.
        let image = (decoder.preview_image(&file, &params).ok().flatten())
            .or_else(|| decoder.full_image(&file, &params).ok().flatten())
            .or_else(|| decoder.thumbnail_image(&file, &params).ok().flatten());
        Ok(image.map(|image| {
            let image = image.into_rgb8();
            RgbImage {
                width: image.width() as usize,
                height: image.height() as usize,
                pixels: image.as_raw().as_chunks::<3>().0.to_vec(),
            }
        }))
    }

    pub fn spec(path: &Path) -> Result<ImageSpec, Error> {
        let (file, decoder) = open(path)?;
        let params = RawDecodeParams::default();
        // Without the pixels.
        let raw = (decoder.raw_image(&file, &params, true)).map_err(|e| failed(path, e))?;
        let area = area(&raw).map_err(|e| failed(path, e))?;
        let described = (decoder.raw_metadata(&file, &params)).map_err(|e| failed(path, e))?;
        let mut metadata = BTreeMap::new();
        for (name, value) in [("Make", &raw.make), ("Model", &raw.model)] {
            metadata.insert(name.to_owned(), value.trim().to_owned());
        }
        add_exif(&described.exif, &mut metadata);
        Ok(ImageSpec {
            width: area.d.w as u64,
            height: area.d.h as u64,
            metadata,
        })
    }

    /// Adds what rawler read under the names other formats have it.
    fn add_exif(exif: &Exif, metadata: &mut BTreeMap<String, String>) {
        let one = |r: &Rational| ratio(f64::from(r.n), f64::from(r.d));
        let signed = |r: &SRational| ratio(f64::from(r.n), f64::from(r.d));
        let many = |r: &[Rational]| list(r.iter().map(one));
        let mut put = |name: &str, value: Option<String>| {
            if let Some(value) = value.filter(|v| !v.is_empty()) {
                metadata.insert(name.to_owned(), value);
            }
        };
        let number = |n: &Option<u16>| n.map(|n| n.to_string());
        let long = |n: &Option<u32>| n.map(|n| n.to_string());

        put("Orientation", number(&exif.orientation));
        put("Copyright", exif.copyright.clone());
        put("Artist", exif.artist.clone());
        put("DateTime", exif.modify_date.clone());
        put("ExposureTime", exif.exposure_time.as_ref().map(one));
        put("FNumber", exif.fnumber.as_ref().map(one));
        for (name, value) in [
            ("ApertureValue", &exif.aperture_value),
            ("MaxApertureValue", &exif.max_aperture_value),
            ("SubjectDistance", &exif.subject_distance),
            ("FocalLength", &exif.focal_length),
            ("FlashEnergy", &exif.flash_energy),
        ] {
            put(&format!("Exif:{name}"), value.as_ref().map(one));
        }
        for (name, value) in [
            ("BrightnessValue", &exif.brightness_value),
            ("ExposureBiasValue", &exif.exposure_bias),
            ("ShutterSpeedValue", &exif.shutter_speed_value),
        ] {
            put(&format!("Exif:{name}"), value.as_ref().map(signed));
        }
        for (name, value) in [
            ("PhotographicSensitivity", &exif.iso_speed_ratings),
            ("SensitivityType", &exif.sensitivity_type),
            ("ExposureProgram", &exif.exposure_program),
            ("MeteringMode", &exif.metering_mode),
            ("LightSource", &exif.light_source),
            ("Flash", &exif.flash),
            ("ColorSpace", &exif.color_space),
            ("ExposureMode", &exif.exposure_mode),
            ("WhiteBalance", &exif.white_balance),
            ("SceneCaptureType", &exif.scene_capture_type),
            ("SubjectDistanceRange", &exif.subject_distance_range),
        ] {
            put(&format!("Exif:{name}"), number(value));
        }
        for (name, value) in [
            ("ISOSpeed", &exif.iso_speed),
            ("RecommendedExposureIndex", &exif.recommended_exposure_index),
        ] {
            put(&format!("Exif:{name}"), long(value));
        }
        for (name, value) in [
            ("DateTimeOriginal", &exif.date_time_original),
            ("DateTimeDigitized", &exif.create_date),
            ("OffsetTime", &exif.offset_time),
            ("OffsetTimeOriginal", &exif.offset_time_original),
            ("OffsetTimeDigitized", &exif.offset_time_digitized),
            ("SubsecTime", &exif.sub_sec_time),
            ("SubsecTimeOriginal", &exif.sub_sec_time_original),
            ("SubsecTimeDigitized", &exif.sub_sec_time_digitized),
            ("CameraOwnerName", &exif.owner_name),
            ("BodySerialNumber", &exif.serial_number),
            ("LensSerialNumber", &exif.lens_serial_number),
            ("LensMake", &exif.lens_make),
            ("LensModel", &exif.lens_model),
        ] {
            put(&format!("Exif:{name}"), value.clone());
        }
        put(
            "Exif:LensSpecification",
            exif.lens_spec.as_ref().map(|r| many(r)),
        );

        let Some(gps) = &exif.gps else { return };
        put(
            "GPS:VersionID",
            gps.gps_version_id.map(|v| list(v.map(|n| n.to_string()))),
        );
        put(
            "GPS:AltitudeRef",
            gps.gps_altitude_ref.map(|n| n.to_string()),
        );
        for (name, value) in [
            ("Latitude", &gps.gps_latitude),
            ("Longitude", &gps.gps_longitude),
            ("TimeStamp", &gps.gps_timestamp),
        ] {
            put(&format!("GPS:{name}"), value.as_ref().map(|r| many(r)));
        }
        for (name, value) in [
            ("Altitude", &gps.gps_altitude),
            ("DOP", &gps.gps_dop),
            ("Speed", &gps.gps_speed),
            ("Track", &gps.gps_track),
            ("ImgDirection", &gps.gps_img_direction),
            ("HPositioningError", &gps.gps_h_positioning_error),
        ] {
            put(&format!("GPS:{name}"), value.as_ref().map(one));
        }
        for (name, value) in [
            ("LatitudeRef", &gps.gps_latitude_ref),
            ("LongitudeRef", &gps.gps_longitude_ref),
            ("Satellites", &gps.gps_satellites),
            ("Status", &gps.gps_status),
            ("MeasureMode", &gps.gps_measure_mode),
            ("SpeedRef", &gps.gps_speed_ref),
            ("TrackRef", &gps.gps_track_ref),
            ("ImgDirectionRef", &gps.gps_img_direction_ref),
            ("MapDatum", &gps.gps_map_datum),
            ("DateStamp", &gps.gps_date_stamp),
        ] {
            put(&format!("GPS:{name}"), value.clone());
        }
    }

    pub fn develop(path: &Path, options: RawOptions) -> Result<Developed, Error> {
        let (file, decoder) = open(path)?;
        let raw = (decoder.raw_image(&file, &RawDecodeParams::default(), false))
            .map_err(|e| failed(path, e))?;
        develop_raw(raw, options.exposure).map_err(|e| failed(path, e))
    }

    /// The matrix from the camera's colors to sRGB's, and the gains that make daylight white.
    fn colors(raw: &RawImage) -> ([[f32; 4]; 3], [f32; 4]) {
        let best = raw.color_matrix_find_first([
            Illuminant::D65,
            Illuminant::A,
            Illuminant::B,
            Illuminant::C,
            Illuminant::D50,
            Illuminant::D55,
            Illuminant::D75,
            Illuminant::Daylight,
            Illuminant::Flash,
        ]);
        let mut from_xyz = [[0.0; 3]; 4];
        match best {
            Some((light, matrix)) => {
                let adapted = transform_1d::<3, 3>(&matrix)
                    .filter(|_| light != Illuminant::D65 && matrix.len() == 9)
                    .map(|m| adapt_bradford(&light, &Illuminant::D65, &m));
                let rows = match &adapted {
                    Some(adapted) => adapted.as_flattened(),
                    None => &matrix[..],
                };
                for (to, row) in from_xyz.iter_mut().zip(rows.as_chunks::<3>().0) {
                    *to = *row;
                }
            }
            // The camera's colors are taken for sRGB's.
            None => {
                tracing::warn!("{} {}: no color matrix is known", raw.make, raw.model);
                let gains = [1.0; 4];
                let same = std::array::from_fn(|i| std::array::from_fn(|j| f32::from(i == j)));
                return (same, gains);
            }
        }
        let from_srgb = multiply(&from_xyz, &SRGB_TO_XYZ_D65);
        let gains = from_srgb.map(|row| {
            let sum: f32 = row.iter().sum();
            if sum > 0.0 { 1.0 / sum } else { 1.0 }
        });
        (pseudo_inverse(normalize(from_srgb)), gains)
    }

    /// The gain of each color, of which the smallest is 1: as LibRaw, so that what is clipped
    /// in one color is clipped in all, and white stays white.
    fn balance(camera: [f32; 4], daylight: [f32; 4]) -> [f32; 4] {
        let known = |v: f32| v.is_finite() && v > 0.0;
        let mut gains = if camera[..3].iter().all(|&v| known(v)) {
            camera
        } else {
            daylight
        };
        if !known(gains[3]) {
            gains[3] = gains[1];
        }
        let least = gains.iter().copied().fold(f32::INFINITY, f32::min);
        gains.map(|v| v / least)
    }

    fn develop_raw(raw: RawImage, exposure: f32) -> Result<Developed, String> {
        let area = area(&raw)?;
        let (width, height, samples) = (raw.width, raw.height, raw.cpp);
        let (to_srgb, daylight) = colors(&raw);
        let gains = balance(raw.wb_coeffs, daylight).map(|gain| gain * exposure);
        let plane = |colors: &PlaneColor, color| colors.colors.iter().position(|c| *c == color);
        // The gain of a sample: its color's.
        let gain = |row: usize, column: usize, sample: usize| match &raw.photometric {
            Kind::Cfa(config) => plane(&config.colors, config.cfa.cfa_color_at(row, column))
                .map_or(exposure, |p| gains[p]),
            Kind::LinearRaw if samples >= 3 => gains[sample],
            _ => exposure,
        };

        let (black, white) = (raw.blacklevel.as_vec(), raw.whitelevel.as_vec());
        let level = &raw.blacklevel;
        let scale = |row: usize, column: usize, sample: usize| {
            let at = (row % level.height * level.width + column % level.width) * level.cpp
                + sample % level.cpp;
            let low = black.get(at).or(black.first()).copied().unwrap_or(0.0);
            let high = match &raw.photometric {
                // A level for each place of the 2x2 pattern.
                Kind::Cfa(_) if white.len() == 4 => white[row % 2 * 2 + column % 2],
                _ => white.get(sample).or(white.first()).copied().unwrap_or(1.0),
            };
            (
                low,
                gain(row, column, sample) / (high - low).max(f32::MIN_POSITIVE),
            )
        };
        // Both repeat over the rows and columns: black levels every one or two (six for
        // X-Trans), filters every two or six.
        const PERIOD: usize = 12;
        let regular = PERIOD.is_multiple_of(level.width) && PERIOD.is_multiple_of(level.height);
        if !regular || samples == 0 {
            return Err("its black levels are not supported".into());
        }
        let table: Vec<(f32, f32)> = (0..PERIOD * PERIOD * samples)
            .map(|i| {
                let (place, sample) = (i / samples, i % samples);
                scale(place / PERIOD, place % PERIOD, sample)
            })
            .collect();

        let mut values = match raw.data {
            RawImageData::Integer(values) => values.into_par_iter().map(f32::from).collect(),
            RawImageData::Float(values) => values,
        };
        if values.len() < width * height * samples {
            return Err("it is cut short".into());
        }
        values.truncate(width * height * samples);
        (values.par_chunks_exact_mut(width * samples).enumerate()).for_each(|(y, row)| {
            let period = PERIOD * samples;
            let table = &table[y % PERIOD * period..][..period];
            for run in row.chunks_mut(period) {
                for (v, (low, scale)) in run.iter_mut().zip(table) {
                    *v = ((*v - low) * scale).clamp(0.0, 1.0);
                }
            }
        });

        let to_srgb = |p: &[f32]| {
            to_srgb.map(|row| {
                let sum: f32 = row.iter().zip(p).map(|(m, v)| m * v).sum();
                sum.clamp(0.0, 1.0)
            })
        };
        // Demosaiced is only what light falls on, so that no masked pixel gets in.
        let lit = raw.active_area.filter(|a| {
            a.p.x <= area.p.x
                && a.p.y <= area.p.y
                && a.p.x + a.d.w >= area.p.x + area.d.w
                && a.p.y + a.d.h >= area.p.y + area.d.h
                && a.p.x + a.d.w <= width
                && a.p.y + a.d.h <= height
        });
        fn cut<const N: usize>(
            pixels: &[[f32; N]],
            stride: usize,
            origin: Point,
            area: Rect,
            color: impl Fn(&[f32]) -> [f32; 3] + Sync,
        ) -> Vec<[f32; 3]> {
            (pixels.par_chunks_exact(stride))
                .skip(area.p.y - origin.y)
                .take(area.d.h)
                .flat_map_iter(|row| {
                    let from = area.p.x - origin.x;
                    row[from..from + area.d.w].iter().map(|p| color(p))
                })
                .collect()
        }
        let origin = Point::new(0, 0);
        let pixels = match (&raw.photometric, samples) {
            (Kind::Cfa(config), 1) => {
                let lit = lit.unwrap_or(Rect::new(origin, Dim2::new(width, height)));
                let mosaic = PixF32::new_with(values, width, height);
                let (cfa, planes) = (&config.cfa, &config.colors);
                match config.sensor {
                    SensorType::Bayer if cfa.is_rgb() => {
                        let image = PPGDemosaic::new().demosaic(&mosaic, cfa, planes, lit);
                        cut(&image.data, image.width, lit.p, area, to_srgb)
                    }
                    SensorType::Bayer if cfa.unique_colors() == 4 => {
                        let image = Bilinear4Channel::new().demosaic(&mosaic, cfa, planes, lit);
                        cut(&image.data, image.width, lit.p, area, to_srgb)
                    }
                    SensorType::Xtrans if cfa.is_rgb() => {
                        let image = XTransMarkesteijnDemosaic::new_pass_1()
                            .demosaic(&mosaic, cfa, planes, lit);
                        cut(&image.data, image.width, lit.p, area, to_srgb)
                    }
                    _ => return Err(format!("the color filters {cfa} are not supported")),
                }
            }
            (Kind::LinearRaw, 3) => cut(values.as_chunks::<3>().0, width, origin, area, to_srgb),
            (Kind::LinearRaw, 4) => cut(values.as_chunks::<4>().0, width, origin, area, to_srgb),
            (Kind::BlackIsZero | Kind::LinearRaw, 1) => {
                cut(values.as_chunks::<1>().0, width, origin, area, |p| {
                    [p[0]; 3]
                })
            }
            (_, n) => return Err(format!("{n} samples per pixel are not supported")),
        };
        Ok(Developed {
            width: area.d.w,
            height: area.d.h,
            pixels,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// A TIFF field's type, its number of values and their bytes.
        type Field = (u16, usize, Vec<u8>);

        /// A DNG of 32x24 pixels with a black level of 100 and a white level of 1100, cropped to
        /// 24x16 from (4, 4). `value` gives what the scene is at a row and column, for a
        /// camera whose colors are sRGB's but for its white, (0.5, 1, 0.8), and whose filters are a
        /// square of these colors.
        fn dng(filters: &[u8], value: impl Fn(usize, usize) -> f32) -> Vec<u8> {
            let side = filters.len().isqrt();
            const NEUTRAL: [f32; 3] = [0.5, 1.0, 0.8];
            let short = |v: &[u16]| (3, v.len(), v.iter().flat_map(|n| n.to_le_bytes()).collect());
            let long = |v: u32| (4, 1, v.to_le_bytes().to_vec());
            let text = |s: &str| (2, s.len() + 1, [s.as_bytes(), &[0]].concat());
            let byte = |v: &[u8]| (1, v.len(), v.to_vec());
            let fraction = |kind: u16, v: &[f64]| {
                let parts = v.iter().flat_map(|n| [(n * 1e6) as i32, 1_000_000]);
                (kind, v.len(), parts.flat_map(i32::to_le_bytes).collect())
            };
            // sRGB's inverse matrix: XYZ to the camera.
            let matrix = [
                3.240_454, -1.537_138, -0.498_531, -0.969_266, 1.876_010, 0.041_556, 0.055_643,
                -0.204_025, 1.057_225,
            ];
            let mut tags: Vec<(u16, Field)> = vec![
                (254, long(0)),
                (256, long(32)),
                (257, long(24)),
                (258, short(&[16])),
                (259, short(&[1])),
                (262, short(&[32803])),
                (271, text("Test")),
                (272, text("Camera")),
                (273, long(0)),
                (274, short(&[6])),
                (277, short(&[1])),
                (278, long(24)),
                (279, long(32 * 24 * 2)),
                (33421, short(&[side as u16; 2])),
                (33422, byte(filters)),
                (50706, byte(&[1, 4, 0, 0])),
                (50714, short(&[100])),
                (50717, short(&[1100])),
                (50719, short(&[4, 4])),
                (50720, short(&[24, 16])),
                (50721, fraction(10, &matrix)),
                (50728, fraction(5, &NEUTRAL.map(f64::from))),
                (50778, short(&[21])),
            ];
            let start = 8 + 2 + tags.len() * 12 + 4;
            let extra: usize = (tags.iter())
                .map(|(_, (_, _, data))| {
                    if data.len() > 4 {
                        data.len().next_multiple_of(2)
                    } else {
                        0
                    }
                })
                .sum();
            tags[8].1 = long((start + extra) as u32);
            let mut file = b"II*\0\x08\0\0\0".to_vec();
            file.extend((tags.len() as u16).to_le_bytes());
            let mut rest = Vec::new();
            for (tag, (kind, count, mut data)) in tags {
                file.extend(tag.to_le_bytes());
                file.extend(kind.to_le_bytes());
                file.extend((count as u32).to_le_bytes());
                if data.len() > 4 {
                    file.extend(((start + rest.len()) as u32).to_le_bytes());
                    data.resize(data.len().next_multiple_of(2), 0);
                    rest.extend(data);
                } else {
                    data.resize(4, 0);
                    file.extend(data);
                }
            }
            file.extend([0; 4]);
            file.extend(rest);
            for row in 0..24 {
                for column in 0..32 {
                    let color = usize::from(filters[row % side * side + column % side]);
                    let light = (value(row, column) * NEUTRAL[color]).min(1.0);
                    file.extend(((100.0 + 1000.0 * light).round() as u16).to_le_bytes());
                }
            }
            file
        }

        const BAYER: &[u8] = &[0, 1, 1, 2];
        #[rustfmt::skip]
        const X_TRANS: &[u8] = &[
            1, 1, 0, 1, 1, 2,
            1, 1, 2, 1, 1, 0,
            2, 0, 1, 0, 2, 1,
            1, 1, 2, 1, 1, 0,
            1, 1, 0, 1, 1, 2,
            0, 2, 1, 2, 0, 1,
        ];

        #[test]
        fn developed_and_described() {
            let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tmp/test-raw");
            std::fs::create_dir_all(&folder).unwrap();
            let path = folder.join("test.dng");
            for filters in [BAYER, X_TRANS] {
                // Grey above, and below brighter than the sensor can take.
                std::fs::write(
                    &path,
                    dng(filters, |row, _| if row < 12 { 0.25 } else { 4.0 }),
                )
                .unwrap();

                let spec = spec(&path).unwrap();
                assert_eq!((spec.width, spec.height), (24, 16));
                assert_eq!(spec.metadata["Make"], "Test");
                assert_eq!(spec.metadata["Model"], "Camera");
                assert_eq!(spec.metadata["Orientation"], "6");

                // Balanced, so that grey is grey and what is clipped is white. Not turned.
                let image = develop(&path, RawOptions::default()).unwrap();
                assert_eq!((image.width, image.height), (24, 16));
                assert_eq!(image.pixels.len(), 24 * 16);
                for (row, expected) in [(0, 0.25), (4, 0.25), (12, 1.0), (15, 1.0)] {
                    for pixel in &image.pixels[row * 24..][..24] {
                        assert!(
                            pixel.iter().all(|v| (v - expected).abs() < 2e-3),
                            "{pixel:?} in row {row}"
                        );
                    }
                }
            }
            std::fs::write(&path, b"not an image, whatever its name says").unwrap();
            assert!(matches!(
                develop(&path, RawOptions::default()),
                Err(Error::Raw { .. })
            ));
            std::fs::remove_dir_all(&folder).unwrap();
        }

        #[test]
        fn smallest_gain_is_one() {
            let daylight = [2.0, 1.0, 1.5, f32::NAN];
            assert_eq!(
                balance([4.0, 2.0, 3.0, f32::NAN], daylight),
                [2.0, 1.0, 1.5, 1.0]
            );
            assert_eq!(balance([f32::NAN; 4], daylight), [2.0, 1.0, 1.5, 1.0]);
            assert_eq!(
                balance([0.5, 1.0, 2.0, 1.0], daylight),
                [1.0, 2.0, 4.0, 2.0]
            );
        }
    }
}
