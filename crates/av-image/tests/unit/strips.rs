use super::*;
use crate::{read_exr_labels, read_linear, read_spec, write_exr_labels};

fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tmp")
        .join(name);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn rows_are_written_and_read_in_strips() {
    let folder = folder("test-strips");
    let (width, height) = (37, 70);
    let pixels: Rows = (0..width * height)
        .map(|k| [k as f32, 0.5, -(k as f32), (k % 2) as f32])
        .collect();
    let attributes = BTreeMap::from([("AliceVision:offsetX".to_owned(), Attribute::Int(-3))]);
    for packing in [Packing::None, Packing::Zip, Packing::Zips, Packing::Piz] {
        let path = folder.join("strips.exr");
        let size = (width, height);
        let mut writer = StripWriter::create(&path, size, Storage::Float, packing, &attributes);
        for strip in pixels.chunks(9 * width) {
            writer.write(strip.to_vec()).unwrap();
        }
        // Past the end.
        writer.write(vec![[7.0; 4]; width]).unwrap();
        writer.finish().unwrap();

        let whole = read_linear(&path).unwrap();
        assert_eq!(whole.pixels, pixels.as_flattened(), "{packing:?}");
        assert_eq!(
            read_spec(&path).unwrap().metadata["AliceVision:offsetX"],
            "-3"
        );
        let reader = StripReader::open(&path).unwrap();
        assert_eq!((reader.width, reader.height), size);
        assert!(reader.read(10..45).unwrap() == pixels[10 * width..45 * width]);
    }
    // One that lacks rows leaves no file behind.
    let path = folder.join("short.exr");
    let size = (width, height);
    let writer = StripWriter::create(&path, size, Storage::Half, Packing::Zip, &attributes);
    assert!(writer.finish().is_err());
    assert!(!path.exists() && !temporary(&path).exists());
    fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn labels_keep_every_number() {
    let folder = folder("test-labels");
    let path = folder.join("labels.exr");
    let labels = vec![0, 1, u32::MAX, 16_777_217, 5, 6];
    write_exr_labels(&path, (3, 2), labels.clone()).unwrap();
    assert_eq!(read_exr_labels(&path).unwrap(), (3, 2, labels));
    fs::remove_dir_all(&folder).unwrap();
}
