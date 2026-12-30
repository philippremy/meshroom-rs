use super::*;

#[test]
fn colors_are_known_by_name_or_number() {
    let hlg = Colors {
        matrix: Matrix::Bt2020,
        full_range: false,
        transfer: Transfer::Hlg,
        primaries: Primaries::Bt2020,
    };
    assert_eq!(colors("bt2100-hlg", 1080), hlg);
    assert_eq!(colors("2:6:15:7", 1080), hlg);
    let phone = colors("1:4:5:11", 1080);
    assert!(phone.full_range);
    assert_eq!(phone.matrix, Matrix::Bt601);
    assert_eq!(phone.primaries, Primaries::P3);
    assert_eq!(colors("", 480).matrix, Matrix::Bt601);
    assert_eq!(colors("", 1080).matrix, Matrix::Bt709);
}

/// Needs GStreamer's official package. `AV_VIDEO_SAMPLE` may name another video.
#[cfg(target_os = "macos")]
#[test]
#[ignore = "needs GStreamer"]
fn frames_are_those_of_macos() {
    let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/turned.mov");
    let path = std::env::var_os("AV_VIDEO_SAMPLE").map_or(ours, Into::into);
    let (source, info) = Source::open(&path).unwrap();
    let video = crate::Video::open(&path).unwrap();
    println!("{info:?} {} deep: {}", source.codec, source.deep);
    assert_eq!(info.frames, video.info().frames);
    assert_eq!(info.model, video.info().model);
    for first in [0, 1, 9, 13, 25, 72, 400, info.frames - 1] {
        if first >= info.frames {
            continue;
        }
        let mut decoder = source.decode(&path, first).unwrap();
        let mut frames = video.frames(first).unwrap();
        for frame in first..(first + 3).min(info.frames) {
            let image = decoder.read(&source, frame, true).unwrap().unwrap();
            let wanted = frames.next().unwrap().unwrap();
            assert_eq!((image.width, image.height), (wanted.width, wanted.height));
            let off = (image.pixels.iter().flatten()).zip(wanted.pixels.iter().flatten());
            let off: Vec<u8> = off.map(|(a, b)| a.abs_diff(*b)).collect();
            let mean = off.iter().map(|&v| f64::from(v)).sum::<f64>() / off.len() as f64;
            let most = off.iter().max().unwrap();
            println!("{frame}: {mean:.2} off on average, {most} at most");
            assert!(mean < 2.0);
        }
    }
    assert!(source.decode(&path, info.frames).is_err());
}
