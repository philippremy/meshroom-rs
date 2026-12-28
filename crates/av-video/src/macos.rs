//! AVFoundation.

use std::cmp::Ordering;
use std::path::Path;

use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::AnyObject;
use objc2_av_foundation::*;
use objc2_core_foundation::{CFRetained, CFString, CFType};
use objc2_core_media::*;
use objc2_core_video::*;
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSMutableDictionary, NSNumber, NSString, NSURL,
};

use crate::quicktime::focal_length;
use crate::turn::Turn;
use crate::{Frame, Info};

/// What is needed to decode the frames.
#[derive(Clone, Debug)]
pub struct Source {
    /// When each frame is shown.
    times: Vec<CMTime>,
    turn: Turn,
    /// Whether the colors are other than those of ordinary images, as HDR's are.
    convert: bool,
}

fn track(path: &Path) -> Result<(Retained<AVURLAsset>, Retained<AVAssetTrack>), String> {
    let path = path.to_str().ok_or("its path is not valid UTF-8")?;
    let url = NSURL::fileURLWithPath(&NSString::from_str(path));
    // SAFETY: No options; the constant is always there.
    let (asset, tracks) = unsafe {
        let asset = AVURLAsset::URLAssetWithURL_options(&url, None);
        let video = AVMediaTypeVideo.ok_or("AVFoundation is missing")?;
        #[expect(deprecated, reason = "the new one needs a run loop")]
        let tracks = asset.tracksWithMediaType(video);
        (asset, tracks)
    };
    let track = (tracks.firstObject())
        .ok_or("macOS finds no video in it: its format may not be supported, or it is damaged")?;
    Ok((asset, track))
}

fn describe(error: Option<Retained<NSError>>) -> String {
    error.map_or_else(
        || "for an unknown reason".to_owned(),
        |error| error.localizedDescription().to_string(),
    )
}

/// Starts reading, from a time on if one is given.
fn start(
    asset: &AVAsset,
    output: &AVAssetReaderOutput,
    from: Option<CMTime>,
) -> Result<Retained<AVAssetReader>, String> {
    // SAFETY: The output is new, and is only added once.
    unsafe {
        let reader = AVAssetReader::assetReaderWithAsset_error(asset)
            .map_err(|error| describe(Some(error)))?;
        output.setAlwaysCopiesSampleData(false);
        if !reader.canAddOutput(output) {
            return Err("macOS cannot decode it".into());
        }
        reader.addOutput(output);
        if let Some(from) = from {
            reader.setTimeRange(CMTimeRange::new(from, kCMTimePositiveInfinity));
        }
        if reader.startReading() {
            Ok(reader)
        } else {
            Err(describe(reader.error()))
        }
    }
}

fn order(a: CMTime, b: CMTime) -> Ordering {
    // SAFETY: Only looks at the numbers.
    unsafe { a.compare(b) }.cmp(&0)
}

/// When each frame is shown, without decoding any.
fn times(asset: &AVAsset, track: &AVAssetTrack) -> Result<Vec<CMTime>, String> {
    // SAFETY: The track is the asset's.
    unsafe {
        let output = AVAssetReaderSampleReferenceOutput::initWithTrack(
            AVAssetReaderSampleReferenceOutput::alloc(),
            track,
        );
        let reader = start(asset, &output, None)?;
        let mut times = Vec::new();
        while let Some(sample) = output.copyNextSampleBuffer() {
            if sample.num_samples() > 0 {
                times.push(sample.presentation_time_stamp());
            }
        }
        if reader.status() == AVAssetReaderStatus::Failed {
            return Err(describe(reader.error()));
        }
        // They come in the order they are decoded.
        times.sort_by(|a, b| order(*a, *b));
        times.dedup_by(|a, b| order(*a, *b).is_eq());
        Ok(times)
    }
}

/// Whether the colors have to be converted to be those of ordinary images.
fn has_other_colors(track: &AVAssetTrack) -> bool {
    // SAFETY: The descriptions of a video track are of this type, as documented.
    unsafe {
        let Some(description) = track.formatDescriptions().firstObject() else {
            return false;
        };
        let description: &CMFormatDescription =
            &*Retained::as_ptr(&description).cast::<CMFormatDescription>();
        let is = |key: &CFString, values: &[&CFString]| {
            let value: Option<CFRetained<CFType>> = description.extension(key);
            value.is_some_and(|value| values.iter().any(|&v| *value == **v))
        };
        is(
            kCMFormatDescriptionExtension_TransferFunction,
            &[
                kCMFormatDescriptionTransferFunction_ITU_R_2100_HLG,
                kCMFormatDescriptionTransferFunction_SMPTE_ST_2084_PQ,
            ],
        ) || is(
            kCMFormatDescriptionExtension_ColorPrimaries,
            &[
                kCMFormatDescriptionColorPrimaries_P3_D65,
                kCMFormatDescriptionColorPrimaries_ITU_R_2020,
            ],
        )
    }
}

fn text(items: &NSArray<AVMetadataItem>, identifiers: &[&str]) -> String {
    // SAFETY: Only reads.
    unsafe {
        (identifiers.iter())
            .find_map(|identifier| {
                let wanted = NSString::from_str(identifier);
                let found = (items.iter())
                    .find(|item| item.identifier().is_some_and(|name| *name == *wanted))?;
                let value = found.stringValue()?;
                Some(value.to_string().trim().to_owned())
            })
            .unwrap_or_default()
    }
}

impl Source {
    pub fn open(path: &Path) -> Result<(Self, Info), String> {
        autoreleasepool(|_| {
            let (asset, track) = track(path)?;
            // SAFETY: Only reads.
            let (transform, rate, protected, of_file, of_track) = unsafe {
                (
                    track.preferredTransform(),
                    track.nominalFrameRate(),
                    asset.hasProtectedContent(),
                    asset.metadata(),
                    track.metadata(),
                )
            };
            if protected {
                return Err("it is protected against copying".into());
            }
            let matrix = [transform.a, transform.b, transform.c, transform.d];
            let turn = Turn::new(matrix).unwrap_or_else(|| {
                tracing::warn!("the video is to be shown at an angle, which is left out");
                Turn::NONE
            });
            let times = times(&asset, &track)?;
            let info = Info {
                frames: times.len(),
                rate: rate.into(),
                make: text(&of_file, &["mdta/com.apple.quicktime.make", "udta/%A9mak"]),
                model: text(&of_file, &["mdta/com.apple.quicktime.model", "udta/%A9mod"]),
                focal_length: focal_length(&text(
                    &of_track,
                    &["mdta/com.apple.quicktime.camera.lens_model"],
                )),
                focal_length_in_35mm: text(
                    &of_track,
                    &["mdta/com.apple.quicktime.camera.focal_length.35mm_equivalent"],
                )
                .parse()
                .ok()
                .filter(|&focal| focal > 0.0),
            };
            let source = Self {
                times,
                turn,
                convert: has_other_colors(&track),
            };
            Ok((source, info))
        })
    }

    pub fn decode(&self, path: &Path, first: usize) -> Result<Decoder, String> {
        autoreleasepool(|_| {
            let from = *self.times.get(first).ok_or("there are fewer frames")?;
            let (asset, track) = track(path)?;
            let settings = settings(self.convert)?;
            // SAFETY: The track is the asset's, and the settings are of the documented types.
            let output = unsafe {
                AVAssetReaderTrackOutput::initWithTrack_outputSettings(
                    AVAssetReaderTrackOutput::alloc(),
                    &track,
                    Some(&settings),
                )
            };
            let output = Retained::into_super(output);
            let reader = start(&asset, &output, Some(from))?;
            Ok(Decoder {
                reader,
                output,
                early: None,
            })
        })
    }
}

/// Asks for 8 bits per channel.
fn settings(convert: bool) -> Result<Retained<NSDictionary<NSString, AnyObject>>, String> {
    let settings = NSMutableDictionary::<NSString, AnyObject>::new();
    let format = NSNumber::new_u32(kCVPixelFormatType_32BGRA);
    // SAFETY: Constants, which are there since macOS 10.7.
    let (pixel_format, color) = unsafe {
        let color = [
            (AVVideoColorPrimariesKey, AVVideoColorPrimaries_ITU_R_709_2),
            (
                AVVideoTransferFunctionKey,
                AVVideoTransferFunction_ITU_R_709_2,
            ),
            (AVVideoYCbCrMatrixKey, AVVideoYCbCrMatrix_ITU_R_709_2),
        ];
        (
            kCVPixelBufferPixelFormatTypeKey,
            (AVVideoColorPropertiesKey, color),
        )
    };
    settings.insert(pixel_format.as_ref() as &NSString, &format);
    if convert {
        let missing = "AVFoundation is missing";
        let mut keys = Vec::new();
        let mut values = Vec::new();
        for (key, value) in color.1 {
            keys.push(key.ok_or(missing)?);
            values.push(value.ok_or(missing)?);
        }
        let colors = NSDictionary::from_slices(&keys, &values);
        settings.insert(color.0.ok_or(missing)?, &colors);
    }
    Ok(Retained::into_super(settings))
}

pub struct Decoder {
    reader: Retained<AVAssetReader>,
    output: Retained<AVAssetReaderOutput>,
    /// A frame that came where an earlier one was expected.
    early: Option<Retained<CMSampleBuffer>>,
}

impl Decoder {
    /// The frame with a number, not smaller than those before; the image only if it is wanted.
    pub fn read(
        &mut self,
        source: &Source,
        frame: usize,
        wanted: bool,
    ) -> Result<Option<Frame>, String> {
        let time = source.times[frame];
        autoreleasepool(|_| {
            loop {
                // SAFETY: The reader was started with this output.
                let next =
                    (self.early.take()).or_else(|| unsafe { self.output.copyNextSampleBuffer() });
                let Some(sample) = next else {
                    // SAFETY: Only reads.
                    let error = unsafe { self.reader.error() };
                    return Err(error.map_or_else(
                        || "the video ends before it".to_owned(),
                        |error| describe(Some(error)),
                    ));
                };
                // SAFETY: Only reads.
                let (image, at) =
                    unsafe { (sample.image_buffer(), sample.presentation_time_stamp()) };
                let Some(image) = image else {
                    continue;
                };
                match order(at, time) {
                    Ordering::Less => {}
                    Ordering::Equal if wanted => return copy(&image, source.turn).map(Some),
                    Ordering::Equal => return Ok(None),
                    Ordering::Greater => {
                        self.early = Some(sample);
                        return Err("macOS left it out".into());
                    }
                }
            }
        })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: Allowed at any time.
        unsafe { self.reader.cancelReading() };
    }
}

fn copy(image: &CVPixelBuffer, turn: Turn) -> Result<Frame, String> {
    let (width, height) = (CVPixelBufferGetWidth(image), CVPixelBufferGetHeight(image));
    let stride = CVPixelBufferGetBytesPerRow(image);
    if CVPixelBufferGetPixelFormatType(image) != kCVPixelFormatType_32BGRA || stride < 4 * width {
        return Err("macOS gives its pixels in another form than asked for".into());
    }
    let lock = CVPixelBufferLockFlags::ReadOnly;
    // SAFETY: Unlocked below, after the last use of the pixels.
    if unsafe { CVPixelBufferLockBaseAddress(image, lock) } != kCVReturnSuccess {
        return Err("its pixels cannot be read".into());
    }
    let base = CVPixelBufferGetBaseAddress(image).cast::<u8>();
    let upright = (!base.is_null()).then(|| {
        // SAFETY: A locked buffer has this many bytes, and nothing writes to it meanwhile.
        let bytes = unsafe { std::slice::from_raw_parts(base, stride * height) };
        turn.apply((width, height), |x, y| {
            let at = y * stride + 4 * x;
            [bytes[at + 2], bytes[at + 1], bytes[at]]
        })
    });
    // SAFETY: Locked above, with the same flags.
    unsafe { CVPixelBufferUnlockBaseAddress(image, lock) };
    let ((width, height), pixels) = upright.ok_or("it has no pixels")?;
    Ok(Frame {
        width,
        height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::yuv::{Colors, Converter, Layout, Matrix, Primaries, Transfer};
    use crate::{Video, quicktime};

    /// The first frame as it is decoded, with its layout.
    fn raw(path: &Path, deep: bool) -> (Vec<u8>, Layout) {
        let (asset, track) = track(path).unwrap();
        let format = if deep {
            kCVPixelFormatType_420YpCbCr10BiPlanarVideoRange
        } else {
            kCVPixelFormatType_420YpCbCr8BiPlanarVideoRange
        };
        let settings = NSMutableDictionary::<NSString, AnyObject>::new();
        settings.insert(
            unsafe { kCVPixelBufferPixelFormatTypeKey }.as_ref() as &NSString,
            &NSNumber::new_u32(format),
        );
        let output = unsafe {
            AVAssetReaderTrackOutput::initWithTrack_outputSettings(
                AVAssetReaderTrackOutput::alloc(),
                &track,
                Some(&settings),
            )
        };
        let _reader = start(&asset, &output, None).unwrap();
        let sample = unsafe { output.copyNextSampleBuffer() }.unwrap();
        let image = unsafe { sample.image_buffer() }.unwrap();
        let lock = CVPixelBufferLockFlags::ReadOnly;
        assert_eq!(unsafe { CVPixelBufferLockBaseAddress(&image, lock) }, 0);
        let size = (
            CVPixelBufferGetWidth(&image),
            CVPixelBufferGetHeight(&image),
        );
        let stride = CVPixelBufferGetBytesPerRowOfPlane(&image, 0);
        assert_eq!(stride, CVPixelBufferGetBytesPerRowOfPlane(&image, 1));
        let mut bytes = Vec::new();
        for plane in 0..2 {
            let start = CVPixelBufferGetBaseAddressOfPlane(&image, plane).cast::<u8>();
            let rows = CVPixelBufferGetHeightOfPlane(&image, plane);
            bytes.extend(unsafe { std::slice::from_raw_parts(start, stride * rows) });
        }
        unsafe { CVPixelBufferUnlockBaseAddress(&image, lock) };
        let layout = Layout {
            deep,
            stride,
            rows: size.1,
            start: (0, 0),
            size,
        };
        (bytes, layout)
    }

    /// The mean and the largest difference between our colors and those of macOS.
    fn compare(path: &Path, deep: bool, colors: Colors) -> (f64, u8) {
        let (bytes, layout) = raw(path, deep);
        let header = quicktime::read(path);
        assert_eq!(header.colors, Some(colors));
        let turn = Turn::new(header.transform.unwrap()).unwrap();
        let ours = (Converter::new(colors).convert(&bytes, &layout, turn)).unwrap();
        let video = Video::open(path).unwrap();
        let theirs = video.frames(0).unwrap().next().unwrap().unwrap();
        assert_eq!((ours.width, ours.height), (theirs.width, theirs.height));
        let differences: Vec<u8> = (ours.pixels.iter().flatten())
            .zip(theirs.pixels.iter().flatten())
            .map(|(a, b)| a.abs_diff(*b))
            .collect();
        let sum: f64 = differences.iter().copied().map(f64::from).sum();
        (
            sum / differences.len() as f64,
            differences.into_iter().max().unwrap(),
        )
    }

    #[test]
    fn our_colors_are_those_of_macos() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
        let ordinary = Colors {
            matrix: Matrix::Bt709,
            full_range: false,
            transfer: Transfer::Ordinary,
            primaries: Primaries::Bt709,
        };
        let (mean, most) = compare(&path, false, ordinary);
        assert!(mean < 0.6 && most <= 3, "{mean}, {most}");
    }

    /// `AV_VIDEO_SAMPLE=film.mov cargo test -p av-video -- --ignored --nocapture`, with a film
    /// of an iPhone in HDR.
    #[test]
    #[ignore = "needs a film"]
    fn our_hdr_is_that_of_macos() {
        let path = std::env::var("AV_VIDEO_SAMPLE").unwrap();
        let path = Path::new(&path);
        let hdr = Colors {
            matrix: Matrix::Bt2020,
            full_range: false,
            transfer: Transfer::Hlg,
            primaries: Primaries::Bt2020,
        };
        let (mean, most) = compare(path, true, hdr);
        println!("{mean:.2} off on average, {most} at most");
        assert!(mean < 3.0, "{mean}");
        let (info, header) = (
            Video::open(path).unwrap().info().clone(),
            quicktime::read(path),
        );
        assert_eq!((info.make, info.model), (header.make(), header.model()));
        assert_eq!(info.focal_length, header.focal_length());
        assert_eq!(info.focal_length_in_35mm, header.focal_length_in_35mm());
        println!(
            "{:?} {:?}",
            header.focal_length(),
            header.focal_length_in_35mm()
        );
    }
}
