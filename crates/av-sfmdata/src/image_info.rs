//! What can be learnt from an image's metadata, and the identifier of a view.
//!
//! Cameras and software name the same things differently; the lists of names, and the order
//! they are tried in, are upstream's.

use std::fs;
use std::path::Path;
use std::time::UNIX_EPOCH;

use av_core::IdHasher;

use crate::ImageInfo;

/// The integer a text begins with, as C++'s `std::stoi` reads it.
fn leading_integer(text: &str) -> Option<i32> {
    let text = text.trim_start();
    let sign = usize::from(text.starts_with(['+', '-']));
    let digits = text[sign..].bytes().take_while(u8::is_ascii_digit).count();
    text[..sign + digits].parse().ok()
}

/// The number a text begins with, as C++'s `std::stod` reads it.
fn leading_number(text: &str) -> Option<f64> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !(c.is_ascii_digit() || "+-.eEinfaINFA".contains(c)))
        .unwrap_or(text.len());
    (1..=end).rev().find_map(|n| text[..n].parse().ok())
}

/// The first `digits/digits` in a text.
fn first_fraction(text: &str) -> Option<(&str, &str)> {
    text.match_indices('/').find_map(|(slash, _)| {
        let before = &text[..slash];
        let after = &text[slash + 1..];
        let start = before
            .rfind(|c: char| !c.is_ascii_digit())
            .map_or(0, |i| i + 1);
        let end = after
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(after.len());
        (start < slash && end > 0).then(|| (&before[start..], &after[..end]))
    })
}

/// A number, possibly written as a fraction. -1 if the text is neither.
fn real_number(text: &str) -> f64 {
    match first_fraction(text) {
        None => leading_number(text).unwrap_or(-1.0),
        Some((numerator, denominator)) => {
            match (numerator.parse::<i32>(), denominator.parse::<i32>()) {
                (Ok(_), Ok(0)) => 0.0,
                (Ok(n), Ok(d)) => f64::from(n) / f64::from(d),
                _ => -1.0,
            }
        }
    }
}

/// The shooting parameters that decide how much light an image received.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExposureSetting {
    /// Seconds; not positive if unknown.
    pub shutter: f64,
    pub f_number: f64,
    pub iso: f64,
}

impl Default for ExposureSetting {
    fn default() -> Self {
        Self {
            shutter: -1.0,
            f_number: -1.0,
            iso: -1.0,
        }
    }
}

fn usable(value: f64) -> bool {
    value > 0.0 && value.is_normal()
}

impl ExposureSetting {
    pub fn has_shutter(&self) -> bool {
        usable(self.shutter)
    }

    pub fn has_f_number(&self) -> bool {
        usable(self.f_number)
    }

    pub fn is_partially_defined(&self) -> bool {
        self.has_shutter() || self.has_f_number()
    }

    /// The shutter time that a camera at `reference_iso` and `reference_f_number` would need
    /// for the same exposure; -1 if the shutter time and the f-number are both unknown.
    pub fn exposure(&self, reference_iso: f64, reference_f_number: f64) -> f64 {
        if !self.has_shutter() && !self.has_f_number() {
            return -1.0;
        }
        let valid_reference = usable(reference_f_number);
        let shutter = if self.has_shutter() {
            self.shutter
        } else {
            1.0 / 200.0
        };
        // A lens that is not connected gives no f-number: the exposure then rests on the shutter.
        let f_number = match (self.has_f_number(), valid_reference) {
            (true, _) => self.f_number,
            (false, true) => reference_f_number,
            (false, false) => 2.0,
        };
        let reference = if valid_reference {
            reference_f_number
        } else {
            f_number
        };
        // Twice the ISO is the aperture's area halved.
        let by_iso = if self.iso > 1e-6 && reference_iso > 1e-6 {
            (self.iso / reference_iso).sqrt()
        } else {
            1.0
        };
        let relative = reference / (f_number * by_iso);
        shutter * (relative * relative)
    }

    /// The exposure at ISO 100 and f/1, upstream's default.
    pub fn standard_exposure(&self) -> f64 {
        self.exposure(100.0, 1.0)
    }
}

/// A GPS tag that cannot be understood.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("unexpected value in the GPS metadata: '{0}'")]
pub struct BadGps(pub String);

impl ImageInfo {
    /// The value stored under a name, disregarding case, and also any group the stored name
    /// has: `lensType` finds `Canon:LensType`.
    fn find(&self, name: &str) -> Option<&str> {
        if let Some(value) = self.metadata.get(name) {
            return Some(value);
        }
        let wanted = name.to_ascii_lowercase();
        self.metadata.iter().find_map(|(key, value)| {
            let mut key = key.to_ascii_lowercase();
            if key.len() > name.len()
                && let Some(delimiter) = key.rfind(['/', ':'])
            {
                key = key.split_off(delimiter + 1);
            }
            (key == wanted).then_some(value.as_str())
        })
    }

    /// The value under the first of these names that there is.
    pub fn metadata_value(&self, names: &[&str]) -> Option<&str> {
        names.iter().find_map(|name| self.find(name))
    }

    fn text(&self, names: &[&str]) -> &str {
        self.metadata_value(names).unwrap_or_default()
    }

    /// -1 if there is nothing under these names, or nothing usable.
    fn real(&self, names: &[&str]) -> f64 {
        match self.text(names) {
            "" => -1.0,
            value => real_number(value),
        }
    }

    fn integer(&self, names: &[&str]) -> Option<i32> {
        leading_integer(self.text(names))
    }

    /// Whether the first of these names that is a number is a positive one.
    fn has_positive_number(&self, names: &[&str]) -> bool {
        names
            .iter()
            .filter_map(|name| self.find(name).filter(|value| !value.is_empty()))
            .find_map(leading_number)
            .is_some_and(|value| value > 0.0)
    }

    /// How the camera was set when the image was taken.
    pub fn exposure_setting(&self) -> ExposureSetting {
        let shutter = self.real(&["ExposureTime", "Shutter Speed Value"]);
        let f_number = if self.has_positive_number(&["FNumber"]) {
            self.real(&["FNumber"])
        } else if self.has_positive_number(&["ApertureValue", "Aperture Value"]) {
            // The f-number is 2 to the power of half the aperture value.
            2f64.powf(self.real(&["ApertureValue", "Aperture Value"]) / 2.0)
        } else {
            -1.0
        };
        let iso = self.real(&[
            "Exif:PhotographicSensitivity",
            "PhotographicSensitivity",
            "Photographic Sensitivity",
            "ISO",
        ]);
        ExposureSetting {
            shutter,
            f_number,
            iso,
        }
    }

    /// The EXIF orientation, from 1 to 8.
    pub fn orientation(&self) -> Option<i32> {
        self.integer(&["Exif:Orientation", "Orientation"])
    }

    /// Where the camera's GPS put it: latitude and longitude in degrees, south and west
    /// negative, and the altitude in metres. `None` unless all six tags are there.
    pub fn gps_position(&self) -> Result<Option<[f64; 3]>, BadGps> {
        let tags = [
            "GPS:Latitude",
            "GPS:LatitudeRef",
            "GPS:Longitude",
            "GPS:LongitudeRef",
            "GPS:Altitude",
            "GPS:AltitudeRef",
        ]
        .map(|name| self.metadata_value(&[name]));
        let [
            Some(latitude),
            Some(north),
            Some(longitude),
            Some(east),
            Some(altitude),
            Some(above),
        ] = tags
        else {
            return Ok(None);
        };
        let number = |text: &str| {
            text.trim()
                .parse::<f64>()
                .map_err(|_| BadGps(text.to_owned()))
        };
        // Degrees, minutes and seconds. Rounded as upstream rounds: the coordinates made of
        // them are millions of metres.
        let angle = |text: &str, reference: &str| {
            let mut sum = 0.0;
            for (i, part) in (0_u32..).zip(text.split(',')) {
                sum = number(part)?.mul_add(60.0_f64.powf(-f64::from(i)), sum);
            }
            match reference {
                "N" | "E" => Ok(sum),
                "S" | "W" => Ok(-sum),
                _ => Err(BadGps(reference.to_owned())),
            }
        };
        let altitude = match above {
            "0" => number(altitude)?,
            "1" => -number(altitude)?,
            _ => return Err(BadGps(above.to_owned())),
        };
        Ok(Some([
            angle(latitude, north)?,
            angle(longitude, east)?,
            altitude,
        ]))
    }

    pub fn make(&self) -> &str {
        self.text(&["Make", "cameraMake", "camera make"])
    }

    pub fn model(&self) -> &str {
        self.text(&[
            "Model",
            "cameraModel",
            "cameraModelName",
            "CameraModel",
            "camera model",
            "camera_model",
            "camera model name",
        ])
    }

    pub fn body_serial_number(&self) -> &str {
        self.text(&[
            "Exif:BodySerialNumber",
            "cameraSerialNumber",
            "SerialNumber",
            "Serial Number",
        ])
    }

    pub fn lens_model(&self) -> &str {
        self.text(&["Exif:LensModel", "lensModel", "lens model"])
    }

    pub fn lens_id(&self) -> Option<i32> {
        self.integer(&["Exif:LensID", "lensID", "lensType"])
            .filter(|&id| id > 0)
    }

    pub fn lens_serial_number(&self) -> &str {
        self.text(&[
            "Exif:LensSerialNumber",
            "lensSerialNumber",
            "lens serial number",
            "lens_serial_number",
        ])
    }

    /// In millimetres.
    pub fn focal_length(&self) -> Option<f64> {
        let mut focal = self.real(&[
            "Exif:FocalLength",
            "focalLength",
            "focal length",
            "lens_focal_length",
            "focal_length",
            "camera_focal",
        ]);
        if focal == -1.0 {
            // Sony gives this one in metres.
            focal = self.real(&["LensZoomActualFocalLength"]);
            if focal != -1.0 {
                focal *= 1000.0;
            }
        } else if [65535.0, 32767.0, 4294967295.0, 2147483647.0, 4294970.0].contains(&focal) {
            // What some cameras write when they do not know.
            focal = -1.0;
        }
        // DJI drones write a list of a numerator and a denominator.
        if let Some((numerator, denominator)) = self
            .text(&["focal_length"])
            .strip_prefix('[')
            .and_then(|list| list.strip_suffix(']'))
            .and_then(|list| list.split_once(','))
            && let (Some(n), Some(d)) = (leading_number(numerator), leading_number(denominator))
        {
            focal = n / d;
        }
        // ARRI, in millimetres or micrometres.
        let nominal = self.real(&["AxialNominalFocalLength", "axialNominalFocalLength"]);
        if nominal != -1.0 {
            focal = if nominal > 9999.0 {
                nominal / 1000.0
            } else {
                nominal
            };
        }
        (focal > 0.0).then_some(focal)
    }

    /// The focal length that would give the same view on a 36 x 24 mm sensor.
    pub fn focal_length_in_35mm(&self) -> Option<f64> {
        let mut focal = self.real(&["Exif:FocalLengthIn35mmFilm", "FocalLengthIn35mmFilm"]);
        if focal == -1.0 {
            let sony = self.real(&["LensZoom35mmStillCameraEquivalent"]);
            if sony != -1.0 {
                focal = sony * 1000.0;
            }
        }
        (focal > 0.0).then_some(focal)
    }

    /// The part of the sensor in use, in micrometres.
    pub fn effective_sensor_size(&self) -> (Option<f64>, Option<f64>) {
        let width = self.real(&["ImageSensorEffectiveWidth"]);
        let height = self.real(&["ImageSensorEffectiveHeight", "ImageSensorEffectiveHeight "]);
        (
            (width > 0.0).then_some(width),
            (height > 0.0).then_some(height),
        )
    }

    pub fn pixel_aspect_ratio(&self) -> Option<f64> {
        let ratio = self.real(&["PixelAspectRatio"]);
        (ratio > 0.0).then_some(ratio)
    }

    /// The size the camera recorded, which differs from the image's if it was resized since.
    pub fn exif_dimensions(&self) -> Option<(i32, i32)> {
        let width = self.integer(&["Exif:PixelXDimension", "PixelXDimension"])?;
        let height = self.integer(&["Exif:PixelYDimension", "PixelYDimension"])?;
        (width > 0 && height > 0).then_some((width, height))
    }

    fn date_time(&self) -> Option<&str> {
        self.metadata_value(&[
            "Exif:DateTimeOriginal",
            "DateTimeOriginal",
            "DateTime",
            "Date Time",
            "Create Date",
            "ctime",
        ])
    }

    /// A number that grows with the date and time of the picture, for ordering.
    pub fn timestamp(&self) -> Option<i64> {
        let (date, time) = self.date_time()?.split_once(' ')?;
        let numbers = |text: &str| -> Option<[i64; 3]> {
            let mut parts = text.split(':').map(|part| {
                part.bytes()
                    .all(|b| b.is_ascii_digit())
                    .then(|| part.parse::<i64>().ok())
                    .flatten()
            });
            let result = [parts.next()??, parts.next()??, parts.next()??];
            parts.next().is_none().then_some(result)
        };
        let [year, month, day] = numbers(date)?;
        let [hour, minute, second] = numbers(time)?;
        Some(((((year * 12 + month) * 31 + day) * 24 + hour) * 60 + minute) * 60 + second)
    }

    /// What identifies this picture, to derive the identifier of its view from. It takes what
    /// upstream takes: the file type and name, the camera's and the picture's identity and time.
    pub fn view_identity(&self) -> IdHasher {
        let path = Path::new(&self.path);
        let part = |text: Option<&std::ffi::OsStr>| {
            text.map(|t| t.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default()
        };
        let mut hasher = IdHasher::new();
        hasher.text(&part(path.extension()));

        let unique = self.metadata_value(&["Exif:ImageUniqueID", "ImageUniqueID"]);
        match unique {
            Some(unique) => hasher.text(unique),
            None => hasher.text(&part(path.file_stem())),
        }
        let (body, lens) = (self.body_serial_number(), self.lens_serial_number());
        if !body.is_empty() || !lens.is_empty() {
            hasher.text(body);
            hasher.text(lens);
        } else if unique.is_none() {
            // Nothing tells cameras apart, so the folder has to.
            let parent = path.parent().unwrap_or(Path::new(""));
            hasher.text(&parent.to_string_lossy());
        }

        let mut dated = false;
        if let Some(date_time) = self.date_time() {
            hasher.text(date_time);
            hasher.text(self.text(&["Exif:SubsecTimeOriginal", "SubsecTimeOriginal"]));
            dated = true;
        }
        if let Some(counter) = self.metadata_value(&["imageCounter"]) {
            hasher.text(counter);
            dated = true;
        }
        if !dated {
            // With nothing else, when the file was written.
            let written = fs::metadata(path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |since| since.as_secs());
            hasher.integer(written);
        }
        for names in [
            ["Exif:PixelXDimension", "PixelXDimension"],
            ["Exif:PixelYDimension", "PixelYDimension"],
        ] {
            if let Some(size) = self.integer(&names) {
                hasher.integer(size as u64);
            }
        }
        hasher
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exposures() {
        let at = |shutter, f_number, iso| {
            ExposureSetting {
                shutter,
                f_number,
                iso,
            }
            .exposure(100.0, 1.0)
        };
        // ISO 400 is the light of ISO 100 at twice the f-number.
        assert_eq!(at(1.0, 2.0, 400.0), at(1.0, 4.0, 100.0));
        assert_eq!(at(0.01, 4.0, 100.0), 0.01 / 16.0);
        assert_eq!(at(-1.0, -1.0, 100.0), -1.0);
        // No f-number: the reference one.
        assert_eq!(at(0.5, -1.0, 0.0), 0.5);
        // No shutter speed: 1/200 s.
        assert_eq!(at(-1.0, 1.0, 0.0), 1.0 / 200.0);
    }

    fn image(metadata: &[(&str, &str)]) -> ImageInfo {
        ImageInfo {
            path: "/photos/IMG_1.JPG".to_owned(),
            metadata: metadata
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..ImageInfo::default()
        }
    }

    #[test]
    fn names_are_found_loosely() {
        let info = image(&[("canon:lenstype", "4"), ("MAKE", "Canon")]);
        assert_eq!(info.lens_id(), Some(4));
        assert_eq!(info.make(), "Canon");
        assert_eq!(info.model(), "");
    }

    #[test]
    fn numbers_as_upstream_reads_them() {
        assert_eq!(real_number("3.99 mm"), 3.99);
        assert_eq!(real_number("399/100"), 3.99);
        assert_eq!(real_number("5/0"), 0.0);
        assert_eq!(real_number("unknown"), -1.0);
        assert_eq!(leading_integer(" 4032 px"), Some(4032));
        assert_eq!(image(&[("Exif:FocalLength", "65535")]).focal_length(), None);
        assert_eq!(
            image(&[("focal_length", "[880, 100]")]).focal_length(),
            Some(8.8)
        );
    }

    #[test]
    fn timestamps_order_pictures() {
        let at = |time| image(&[("DateTime", time)]).timestamp();
        assert!(at("2017:07:18 15:31:32") < at("2017:07:18 15:31:33"));
        assert!(at("2017:07:18 23:59:59") < at("2017:07:19 00:00:00"));
        assert_eq!(at("yesterday"), None);
    }

    #[test]
    fn view_identity_depends_on_the_picture() {
        let id = |metadata: &[(&str, &str)]| image(metadata).view_identity().finish();
        let first = id(&[("DateTime", "2017:07:18 15:31:32")]);
        assert_eq!(first, id(&[("DateTime", "2017:07:18 15:31:32")]));
        assert_ne!(first, id(&[("DateTime", "2017:07:18 15:31:33")]));
        assert_ne!(
            first,
            id(&[
                ("DateTime", "2017:07:18 15:31:32"),
                ("Exif:BodySerialNumber", "7")
            ])
        );
    }
}
