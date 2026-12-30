use super::*;

#[test]
fn metadata_becomes_attributes_as_openimageio_names_them() {
    let metadata = [
        ("DateTime", "2017:07:18 15:31:37"),
        ("Exif:FocalLength", "3.99"),
        ("XResolution", "72"),
        ("jpeg:subsampling", "4:2:0"),
        ("version", "7"),
        ("Software", ""),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .into();
    let got = exr_attributes(&metadata);
    let text = |s: &str| Attribute::Text(s.to_owned());
    assert_eq!(
        got.into_iter().collect::<Vec<_>>(),
        [
            ("Exif:FocalLength".to_owned(), text("3.99")),
            ("capDate".to_owned(), text("2017:07:18 15:31:37")),
            ("version".to_owned(), Attribute::Int(7)),
        ]
    );
}

#[test]
fn linear_colors_are_stored_as_each_format_has_them() {
    let dir = std::env::current_dir().unwrap().join("../../tmp/test-rgba");
    fs::create_dir_all(&dir).unwrap();
    // Half gray, the same at half the alpha, the same without any, and more than white.
    let gray = 0.214_041f32;
    let pixels = [(gray, 1.0), (gray / 2.0, 0.5), (gray, 0.0), (2.0, 1.0)]
        .map(|(color, alpha)| [color, color, color, alpha]);
    let open = |extension: &str, repeat: usize| {
        let path = dir.join(format!("colors.{extension}"));
        // Blocks of a color, which JPEG keeps.
        let row: Vec<_> = pixels.iter().flat_map(|&p| vec![p; repeat]).collect();
        write_rgba(&path, (4 * repeat, repeat), &row.repeat(repeat)).unwrap();
        image::open(&path).unwrap()
    };
    let png = open("png", 1).into_rgba16();
    let png: Vec<[u16; 4]> = png.pixels().map(|p| p.0).collect();
    assert!(png[..3].iter().all(|p| p[0].abs_diff(32768) < 3), "{png:?}");
    assert_eq!([png[0][3], png[1][3], png[2][3]], [65535, 32768, 0]);
    assert_eq!(png[3], [65535; 4]);
    let jpg = open("jpg", 16).into_rgb8();
    let jpg = [8, 24, 40, 56].map(|x| jpg.get_pixel(x, 8).0[0]);
    for (found, meant) in jpg.into_iter().zip([128u8, 64, 128, 255]) {
        assert!(found.abs_diff(meant) <= 1, "{jpg:?}");
    }
    let tif = open("tif", 1).into_rgba32f();
    assert_eq!(tif.as_raw().as_slice(), pixels.as_flattened());
}

#[test]
fn rgba_with_windows_reads_back_as_written() {
    let dir = std::env::current_dir().unwrap().join("../../tmp/test-rgba");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("windows.exr");
    let pixels: Vec<[f32; 4]> = (0..12)
        .map(|i| [i as f32, 0.5, 2.0, if i % 2 == 0 { 1.0 } else { 0.0 }])
        .collect();
    let windows = Windows {
        data_origin: (0, 0),
        display_origin: (-2, -1),
        display_size: (3, 2),
    };
    write_exr_rgba(
        &path,
        (4, 3),
        &pixels,
        Storage::Half,
        &BTreeMap::new(),
        Some(windows),
    )
    .unwrap();
    let image = crate::read_linear_rgba(&path, &crate::ColorConfig::empty()).unwrap();
    assert_eq!((image.width, image.height), (4, 3));
    assert_eq!(image.pixels, pixels);
    std::fs::remove_file(&path).unwrap();
}
