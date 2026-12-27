//! EXIF tags under the names upstream gives them, which are OpenImageIO's.

use std::collections::BTreeMap;

use exif::{Context, Exif, Field, Value};

use super::format::{general, list};

/// The tags of the main and the EXIF directory, by number.
const MAIN: &[(u16, &str)] = &[
    (0x010e, "ImageDescription"),
    (0x010f, "Make"),
    (0x0110, "Model"),
    (0x0112, "Orientation"),
    (0x011a, "XResolution"),
    (0x011b, "YResolution"),
    (0x0128, "ResolutionUnit"),
    (0x0131, "Software"),
    (0x0132, "DateTime"),
    (0x013b, "Artist"),
    (0x0212, "Exif:YCbCrSubsampling"),
    (0x0213, "Exif:YCbCrPositioning"),
    (0x8298, "Copyright"),
    (0x829a, "ExposureTime"),
    (0x829d, "FNumber"),
    (0x8822, "Exif:ExposureProgram"),
    (0x8824, "Exif:SpectralSensitivity"),
    (0x8827, "Exif:PhotographicSensitivity"),
    (0x8830, "Exif:SensitivityType"),
    (0x8831, "Exif:StandardOutputSensitivity"),
    (0x8832, "Exif:RecommendedExposureIndex"),
    (0x8833, "Exif:ISOSpeed"),
    (0x8834, "Exif:ISOSpeedLatitudeyyy"),
    (0x8835, "Exif:ISOSpeedLatitudezzz"),
    (0x9000, "Exif:ExifVersion"),
    (0x9003, "Exif:DateTimeOriginal"),
    (0x9004, "Exif:DateTimeDigitized"),
    (0x9010, "Exif:OffsetTime"),
    (0x9011, "Exif:OffsetTimeOriginal"),
    (0x9012, "Exif:OffsetTimeDigitized"),
    (0x9102, "Exif:CompressedBitsPerPixel"),
    (0x9201, "Exif:ShutterSpeedValue"),
    (0x9202, "Exif:ApertureValue"),
    (0x9203, "Exif:BrightnessValue"),
    (0x9204, "Exif:ExposureBiasValue"),
    (0x9205, "Exif:MaxApertureValue"),
    (0x9206, "Exif:SubjectDistance"),
    (0x9207, "Exif:MeteringMode"),
    (0x9208, "Exif:LightSource"),
    (0x9209, "Exif:Flash"),
    (0x920a, "Exif:FocalLength"),
    (0x9212, "Exif:SecurityClassification"),
    (0x9213, "Exif:ImageHistory"),
    (0x9290, "Exif:SubsecTime"),
    (0x9291, "Exif:SubsecTimeOriginal"),
    (0x9292, "Exif:SubsecTimeDigitized"),
    (0x9400, "Exif:Temperature"),
    (0x9401, "Exif:Humidity"),
    (0x9402, "Exif:Pressure"),
    (0x9403, "Exif:WaterDepth"),
    (0x9404, "Exif:Acceleration"),
    (0x9405, "Exif:CameraElevationAngle"),
    (0xa000, "Exif:FlashPixVersion"),
    (0xa001, "Exif:ColorSpace"),
    (0xa002, "Exif:PixelXDimension"),
    (0xa003, "Exif:PixelYDimension"),
    (0xa004, "Exif:RelatedSoundFile"),
    (0xa20b, "Exif:FlashEnergy"),
    (0xa20e, "Exif:FocalPlaneXResolution"),
    (0xa20f, "Exif:FocalPlaneYResolution"),
    (0xa210, "Exif:FocalPlaneResolutionUnit"),
    (0xa214, "Exif:SubjectLocation"),
    (0xa215, "Exif:ExposureIndex"),
    (0xa217, "Exif:SensingMethod"),
    (0xa401, "Exif:CustomRendered"),
    (0xa402, "Exif:ExposureMode"),
    (0xa403, "Exif:WhiteBalance"),
    (0xa404, "Exif:DigitalZoomRatio"),
    (0xa405, "Exif:FocalLengthIn35mmFilm"),
    (0xa406, "Exif:SceneCaptureType"),
    (0xa407, "Exif:GainControl"),
    (0xa408, "Exif:Contrast"),
    (0xa409, "Exif:Saturation"),
    (0xa40a, "Exif:Sharpness"),
    (0xa40c, "Exif:SubjectDistanceRange"),
    (0xa420, "Exif:ImageUniqueID"),
    (0xa430, "Exif:CameraOwnerName"),
    (0xa431, "Exif:BodySerialNumber"),
    (0xa432, "Exif:LensSpecification"),
    (0xa433, "Exif:LensMake"),
    (0xa434, "Exif:LensModel"),
    (0xa435, "Exif:LensSerialNumber"),
    (0xa436, "Exif:ImageTitle"),
    (0xa437, "Exif:Photographer"),
    (0xa438, "Exif:ImageEdtor"),
    (0xa439, "Exif:CameraFirmware"),
    (0xa43a, "Exif:RAWDevelopingSoftware"),
    (0xa43b, "Exif:ImageEditingSoftware"),
    (0xa43c, "Exif:MetadataEditingSoftware"),
    (0xa460, "Exif:CompositeImage"),
    (0xa461, "Exif:SourceImageNumberOfCompositeImage"),
    (0xa500, "Exif:Gamma"),
];

/// The tags of the GPS directory, whose numbers count from zero.
const GPS: &[&str] = &[
    "VersionID",
    "LatitudeRef",
    "Latitude",
    "LongitudeRef",
    "Longitude",
    "AltitudeRef",
    "Altitude",
    "TimeStamp",
    "Satellites",
    "Status",
    "MeasureMode",
    "DOP",
    "SpeedRef",
    "Speed",
    "TrackRef",
    "Track",
    "ImgDirectionRef",
    "ImgDirection",
    "MapDatum",
    "DestLatitudeRef",
    "DestLatitude",
    "DestLongitudeRef",
    "DestLongitude",
    "DestBearingRef",
    "DestBearing",
    "DestDistanceRef",
    "DestDistance",
    "ProcessingMethod",
    "AreaInformation",
    "DateStamp",
    "Differential",
    "HPositioningError",
];

fn name_of(field: &Field) -> Option<String> {
    let number = field.tag.number();
    match field.tag.context() {
        Context::Tiff | Context::Exif => MAIN
            .iter()
            .find(|(tag, _)| *tag == number)
            .map(|(_, name)| (*name).to_owned()),
        Context::Gps => GPS
            .get(usize::from(number))
            .map(|name| format!("GPS:{name}")),
        _ => None,
    }
}

/// A rational is rounded to single precision before it is written out.
pub(crate) fn ratio(numerator: f64, denominator: f64) -> String {
    general(f64::from((numerator / denominator) as f32))
}

fn value_of(field: &Field) -> Option<String> {
    let whole = |numbers: &mut dyn Iterator<Item = u32>| {
        let text = list(numbers.map(|n| n.to_string()));
        (!text.is_empty()).then_some(text)
    };
    match &field.value {
        Value::Ascii(strings) => {
            let first = strings.first().map(Vec::as_slice).unwrap_or_default();
            Some(String::from_utf8_lossy(first).into_owned())
        }
        Value::Short(numbers) => whole(&mut numbers.iter().map(|&n| u32::from(n))),
        Value::Long(numbers) => whole(&mut numbers.iter().copied()),
        Value::Rational(numbers) => (!numbers.is_empty()).then(|| {
            list(
                numbers
                    .iter()
                    .map(|r| ratio(f64::from(r.num), f64::from(r.denom))),
            )
        }),
        Value::SRational(numbers) => (!numbers.is_empty()).then(|| {
            list(
                numbers
                    .iter()
                    .map(|r| ratio(f64::from(r.num), f64::from(r.denom))),
            )
        }),
        Value::Byte(bytes) => match (field.tag.context(), field.tag.number(), bytes.as_slice()) {
            (Context::Gps, 0, version @ [_, _, _, _]) => {
                Some(list(version.iter().map(u8::to_string)))
            }
            (_, _, [byte]) => Some(byte.to_string()),
            _ => None,
        },
        // Only the two version tags are read from untyped data.
        Value::Undefined(bytes, _) => match (field.tag.number(), bytes.as_slice()) {
            (0x9000 | 0xa000, [_, _, _, _]) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        },
        _ => None,
    }
}

/// Adds the tags of the main image, leaving those of the thumbnail.
pub(crate) fn add(exif: &Exif, metadata: &mut BTreeMap<String, String>) {
    for field in exif.fields().filter(|f| f.ifd_num.0 == 0) {
        if let (Some(name), Some(value)) = (name_of(field), value_of(field)) {
            metadata.entry(name).or_insert(value);
        }
    }
}
