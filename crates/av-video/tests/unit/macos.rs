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
